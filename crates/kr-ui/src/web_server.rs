//! Built-in HTTP static asset & KartRider `/data/*` server for `kartrider --web`.
//!
//! Serves the compiled WebAssembly frontend (`web/`) and native `.pk`/`.rho` assets (`data/`)
//! from a single `kartrider` binary without external Python or Node servers.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use p256::elliptic_curve::rand_core::OsRng;
use p256::elliptic_curve::sec1::ToEncodedPoint;
use sha2::{Digest, Sha256};

use kr_net::packets::{NetPacket, UdpTimeSyncResp, UdpTimeSyncUsResp};
use kr_net::room::{
    MAX_ROOM_SLOTS, RoomCmd, RoomListing, RoomMember, RoomPhase, RoomServerMsg, RoomSettings,
    RoomSnapshot, SERVER_SENDER_SLOT, SPEED_CHANNEL_L2, SPEED_CHANNEL_ROOKIE,
    can_enter_speed_channel, canonical_speed_type, default_speed_channel_for_license,
    normalize_room_code, pack_relay_frame, required_license_for_speed_channel,
};
use kr_net::ws::{WsConn, WsMessage, take_reader_buffer, websocket_accept_key};
use kr_store::{
    PlayerStore, SqliteStore, SubmitRunReq, base64_decode, escape_json, json_i64, json_str,
    json_u32_array,
};

const MAX_HEADER_LINES: usize = 64;
const MAX_LINE_BYTES: usize = 8192;
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
const IO_CHUNK_BYTES: usize = 64 * 1024;
const SOCKET_TIMEOUT: Duration = Duration::from_secs(15);

/// Configuration for running `kartrider --web`.
#[derive(Debug, Clone)]
pub struct WebServerConfig {
    pub host: String,
    pub port: u16,
    pub web_dir: Option<PathBuf>,
    pub data_dir: PathBuf,
    /// SQLite WAL database path for persistent accounts, Lucci, owned garage, records, and ghosts.
    pub db_path: Option<PathBuf>,
    /// When true, all karts and characters are selectable immediately (casual friend-night mode).
    pub unlock_all: bool,
    /// Additional ports to listen on simultaneously (same server) for Wi-Fi networks that block
    /// port ranges. Ports that fail to bind are skipped.
    pub extra_ports: Vec<u16>,
}

/// Commonly allowed outbound/inbound web ports on restrictive Wi-Fi (guest, campus, hotel).
pub const DEFAULT_EXTRA_PORTS: &[u16] = &[80, 8000, 8888, 3000];

struct BootTicket {
    username: String,
    sn: String,
    created_at: Instant,
}

#[derive(Debug)]
struct BootVault {
    engine_z: Arc<Vec<u8>>,
    tickets: Mutex<HashMap<String, BootTicket>>,
}

impl std::fmt::Debug for BootTicket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BootTicket")
            .field("username", &self.username)
            .finish()
    }
}

impl BootVault {
    fn new(engine_z: Vec<u8>) -> Self {
        Self {
            engine_z: Arc::new(engine_z),
            tickets: Mutex::new(HashMap::new()),
        }
    }

    fn issue_ticket(&self, username: &str) -> Result<(String, String), String> {
        let mut raw = [0u8; 32];
        getrandom::getrandom(&mut raw).map_err(|e| format!("rng: {e}"))?;
        let tid = hex_encode(&raw[..16]);
        let sn = hex_encode(&raw[16..]);
        let now = Instant::now();
        let mut map = self.tickets.lock().map_err(|_| "vault lock".to_string())?;
        map.retain(|_, t| now.duration_since(t.created_at) < Duration::from_secs(20));
        if map.len() >= 512 {
            if let Some(oldest) = map
                .iter()
                .min_by_key(|(_, t)| t.created_at)
                .map(|(k, _)| k.clone())
            {
                map.remove(&oldest);
            }
        }
        map.insert(
            tid.clone(),
            BootTicket {
                username: username.to_string(),
                sn: sn.clone(),
                created_at: now,
            },
        );
        Ok((tid, sn))
    }

    fn consume_ticket(&self, tid: &str, username: &str) -> Option<String> {
        let mut map = self.tickets.lock().ok()?;
        let t = map.remove(tid)?;
        if t.username == username && t.created_at.elapsed() < Duration::from_secs(20) {
            Some(t.sn)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone)]
struct ResolvedRoots {
    web_root: PathBuf,
    data_root: PathBuf,
    vfs: Option<Arc<kr_rho::Vfs>>,
    vault: Option<Arc<BootVault>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    Get,
    Head,
    Post,
    Options,
}

struct ParsedRequest {
    method: Method,
    target: String,
    range: Option<String>,
    authorization: Option<String>,
    sec_fetch_site: Option<String>,
    kr_mask: Option<String>,
    keep_alive: bool,
    upgrade: Option<String>,
    ws_key: Option<String>,
    body: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ByteRange {
    Span { start: u64, end: u64 },
    Unsatisfiable,
}

/// Resolves and validates the directory holding `web/index.html` and `web/pkg/kr_web.js`.
pub fn resolve_web_dir(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(dir) = explicit {
        return validate_web_dir(dir);
    }

    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent().map(Path::to_path_buf);
        for _ in 0..4 {
            if let Some(dir) = cur {
                candidates.push(dir.join("web"));
                cur = dir.parent().map(Path::to_path_buf);
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("web"));
    }
    candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web"));

    for candidate in &candidates {
        if let Ok(resolved) = validate_web_dir(candidate) {
            return Ok(resolved);
        }
    }

    let tried = candidates
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    Err(format!(
        "could not locate web assets (tried: {tried}); pass --web-dir <PATH> or run scripts/build_web.sh"
    ))
}

fn validate_web_dir(dir: &Path) -> Result<PathBuf, String> {
    let canon = fs::canonicalize(dir)
        .map_err(|e| format!("web directory `{}` unavailable: {e}", dir.display()))?;
    if !canon.join("index.html").is_file() {
        return Err(format!(
            "web directory `{}` is missing index.html",
            canon.display()
        ));
    }
    let has_hardened = canon.join("dist").join("app.min.js").is_file();
    let has_legacy = canon.join("pkg").join("kr_web.js").is_file();
    if !has_hardened && !has_legacy {
        return Err(format!(
            "web directory `{}` is missing dist/app.min.js or pkg/kr_web.js (run scripts/build_web.sh first)",
            canon.display()
        ));
    }
    Ok(canon)
}

/// Binds a TCP listener for tests or blocking `serve_forever` after validating `web_dir` and `data_dir`.
pub fn bind_server(cfg: &WebServerConfig) -> Result<(TcpListener, SocketAddr, PathBuf, PathBuf), String> {
    let web_root = resolve_web_dir(cfg.web_dir.as_deref())?;
    let data_root = fs::canonicalize(&cfg.data_dir)
        .map_err(|e| format!("data directory `{}` unavailable: {e}", cfg.data_dir.display()))?;
    if !data_root.is_dir() {
        return Err(format!("data path `{}` is not a directory", data_root.display()));
    }

    let listener = TcpListener::bind((cfg.host.as_str(), cfg.port))
        .map_err(|e| format!("bind {}:{}: {e}", cfg.host, cfg.port))?;
    let local_addr = listener
        .local_addr()
        .map_err(|e| format!("query local_addr: {e}"))?;
    Ok((listener, local_addr, web_root, data_root))
}

/// Detects this host's primary non-loopback LAN IPv4 address via OS routing table lookup
/// (using an unconnected UDP `connect`, which sends no network packets).
pub fn detect_lan_ipv4() -> Option<IpAddr> {
    for probe in ["192.0.2.1:80", "10.255.255.254:80", "172.16.0.1:80", "8.8.8.8:80"] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(probe).is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    let ip = addr.ip();
                    if ip.is_ipv4() && !ip.is_loopback() && !ip.is_unspecified() {
                        return Some(ip);
                    }
                }
            }
        }
    }
    None
}

/// Runs the built-in multi-threaded HTTP server until process termination.
pub fn serve_forever(cfg: WebServerConfig) -> Result<(), String> {
    let (listener, addr, web_root, data_root) = bind_server(&cfg)?;
    if !data_root.join("aaa.pk").is_file() {
        eprintln!(
            "warning: `{}` does not contain aaa.pk; web client track loading may fail",
            data_root.display()
        );
    }

    let port = addr.port();
    if addr.ip().is_unspecified() {
        println!("KartRider Web Server listening at http://0.0.0.0:{port}/");
        println!("  local browser : http://127.0.0.1:{port}/");
        if let Some(lan_ip) = detect_lan_ipv4() {
            println!("  LAN / network : http://{lan_ip}:{port}/");
            println!("  WebSocket URL : ws://{lan_ip}:{port}/ws");
        }
    } else {
        println!("KartRider Web Server listening at http://{}:{port}/", addr.ip());
        println!("  WebSocket URL : ws://{}:{port}/ws", addr.ip());
    }
    let db_path = cfg
        .db_path
        .clone()
        .unwrap_or_else(|| PathBuf::from("kartrider.db"));
    let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open(&db_path, cfg.unlock_all)?);

    println!("  web root    : {}", web_root.display());
    println!("  data root   : {}", data_root.display());
    println!(
        "  database    : {} (SQLite WAL, unlock_all={})",
        db_path.display(),
        cfg.unlock_all
    );
    println!("  press Ctrl+C to stop.");

    let vfs = kr_rho::Vfs::open_data_dir(&data_root).ok().map(Arc::new);
    let vault_path = web_root.join(".vault").join("engine.z");
    let vault = fs::read(&vault_path).ok().map(|bytes| {
        println!(
            "  wasm vault  : encrypted ECDH+AES-256-GCM ({:.1} KB deflate payload)",
            bytes.len() as f64 / 1024.0
        );
        Arc::new(BootVault::new(bytes))
    });
    let roots = Arc::new(ResolvedRoots {
        web_root,
        data_root,
        vfs,
        vault,
    });

    // Bind extra fallback listeners (e.g. 80, 8000, 8888, 3000) so friends on Wi-Fi networks that
    // block port ranges (hotel / campus / guest SSIDs often only allow 80/443/8000-8888) can still
    // reach the same server through whichever port their network lets through.
    let mut listeners = vec![listener];
    let mut bound_ports = vec![port];
    for &extra in &cfg.extra_ports {
        if bound_ports.contains(&extra) {
            continue;
        }
        match TcpListener::bind((cfg.host.as_str(), extra)) {
            Ok(l) => {
                bound_ports.push(extra);
                listeners.push(l);
            }
            Err(e) => println!("  (extra port {extra} unavailable: {e})"),
        }
    }
    if listeners.len() > 1 && addr.ip().is_unspecified() {
        println!("  alternate ports (same server — try these if your Wi-Fi blocks {port}):");
        for p in bound_ports.iter().skip(1) {
            if let Some(lan_ip) = detect_lan_ipv4() {
                println!("    http://{lan_ip}:{p}/");
            } else {
                println!("    http://127.0.0.1:{p}/");
            }
        }
    }
    spawn_lan_self_test(addr.ip().is_unspecified(), bound_ports);

    serve_listeners(listeners, roots, store);
    Ok(())
}

/// Connects to each advertised URL from this host itself and reports whether it really answers,
/// catching bind-address mistakes and the macOS Application Firewall immediately at startup.
fn spawn_lan_self_test(wildcard_bind: bool, ports: Vec<u16>) {
    let Some(lan_ip) = detect_lan_ipv4().filter(|_| wildcard_bind) else {
        return;
    };
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        let mut ok_ports = Vec::new();
        let mut bad_ports = Vec::new();
        for p in ports {
            let target = SocketAddr::new(lan_ip, p);
            let ok = TcpStream::connect_timeout(&target, Duration::from_secs(2))
                .and_then(|mut s| {
                    s.set_read_timeout(Some(Duration::from_secs(2)))?;
                    s.write_all(
                        b"HEAD / HTTP/1.1\r\nHost: self-test\r\nConnection: close\r\n\r\n",
                    )?;
                    let mut buf = [0u8; 32];
                    let n = s.read(&mut buf)?;
                    Ok(buf[..n].starts_with(b"HTTP/1.1 200"))
                })
                .unwrap_or(false);
            if ok {
                ok_ports.push(p);
            } else {
                bad_ports.push(p);
            }
        }
        for p in &ok_ports {
            println!("  [self-test OK ] http://{lan_ip}:{p}/ answers on the LAN interface");
        }
        for p in &bad_ports {
            println!(
                "  [self-test FAIL] http://{lan_ip}:{p}/ did not answer — check macOS firewall (System Settings > Network > Firewall)"
            );
        }
        println!(
            "  note: other devices can still be blocked by Wi-Fi client isolation or port filtering; \
             open one of the URLs above from your phone — if it hangs, try the next port."
        );
    });
}

#[cfg(test)]
fn serve_listener(
    listener: TcpListener,
    roots: Arc<ResolvedRoots>,
    store: Arc<dyn PlayerStore>,
) {
    serve_listeners(vec![listener], roots, store);
}

fn serve_listeners(
    mut listeners: Vec<TcpListener>,
    roots: Arc<ResolvedRoots>,
    store: Arc<dyn PlayerStore>,
) {
    if listeners.is_empty() {
        return;
    }
    let primary = listeners.remove(0);
    let room_tx = spawn_room_hub();
    let campaign = Arc::new(crate::campaign_api::CampaignCache::from_vfs(
        roots.vfs.as_deref(),
    ));
    for l in listeners {
        let roots = Arc::clone(&roots);
        let store = Arc::clone(&store);
        let room_tx = room_tx.clone();
        let campaign = Arc::clone(&campaign);
        std::thread::spawn(move || accept_loop(l, roots, store, room_tx, campaign));
    }
    accept_loop(primary, roots, store, room_tx, campaign);
}

fn accept_loop(
    listener: TcpListener,
    roots: Arc<ResolvedRoots>,
    store: Arc<dyn PlayerStore>,
    room_tx: Sender<HubEvent>,
    campaign: Arc<crate::campaign_api::CampaignCache>,
) {
    for conn in listener.incoming() {
        match conn {
            Ok(stream) => {
                let roots = Arc::clone(&roots);
                let store = Arc::clone(&store);
                let room_tx = room_tx.clone();
                let campaign = Arc::clone(&campaign);
                std::thread::spawn(move || {
                    handle_connection(stream, &roots, &store, &room_tx, &campaign)
                });
            }
            Err(e) if is_transient_accept_error(&e) => continue,
            Err(e) => {
                eprintln!("accept error: {e}");
                break;
            }
        }
    }
}

fn handle_connection(
    stream: TcpStream,
    roots: &ResolvedRoots,
    store: &Arc<dyn PlayerStore>,
    room_tx: &Sender<HubEvent>,
    campaign: &crate::campaign_api::CampaignCache,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(SOCKET_TIMEOUT));
    let _ = stream.set_write_timeout(Some(SOCKET_TIMEOUT));

    let Ok(writer_clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::with_capacity(MAX_LINE_BYTES, stream);
    let mut writer = writer_clone;

    loop {
        let req = match read_request(&mut reader) {
            Ok(Some(req)) => req,
            Ok(None) => break,
            Err((status, reason)) => {
                let _ = write_text_error(&mut writer, status, reason, false);
                break;
            }
        };

        let without_frag = req.target.split('#').next().unwrap_or("");
        let (clean_target, query_str) = match without_frag.split_once('?') {
            Some((p, q)) => (p, q),
            None => (without_frag, ""),
        };
        if clean_target == "/ws" {
            if let (Some(upg), Some(ws_key)) = (req.upgrade.as_deref(), req.ws_key.as_deref()) {
                if req.method == Method::Get && upg.to_ascii_lowercase().contains("websocket") {
                    let raw_tok = bearer_token(&req)
                        .map(str::to_string)
                        .or_else(|| {
                            query_param(query_str, "token")
                                .and_then(percent_decode)
                                .map(|s| s.trim().to_string())
                        })
                        .filter(|s| !s.is_empty());
                    let (auth_username, auth_rp, auth_license_level, auth_unlock_all) =
                        if let Some(ref tok) = raw_tok {
                            match store.resolve_session(tok) {
                                Ok(Some(profile)) => (
                                    Some(profile.username),
                                    profile.rp,
                                    profile.license_level,
                                    profile.unlock_all,
                                ),
                                Ok(None) => {
                                    let _ =
                                        write_text_error(&mut writer, 401, "Unauthorized", false);
                                    return;
                                }
                                Err(_) => {
                                    let _ = write_text_error(
                                        &mut writer,
                                        500,
                                        "Internal Server Error",
                                        false,
                                    );
                                    return;
                                }
                            }
                        } else {
                            (None, 0, 0, false)
                        };
                    let claim_id = query_param(query_str, "claim")
                        .and_then(percent_decode)
                        .map(|s| s.trim().chars().take(64).collect::<String>())
                        .filter(|s| !s.is_empty());
                    let accept = websocket_accept_key(ws_key);
                    let resp = format!(
                        "HTTP/1.1 101 Switching Protocols\r\n\
                         Upgrade: websocket\r\n\
                         Connection: Upgrade\r\n\
                         Sec-WebSocket-Accept: {accept}\r\n\r\n"
                    );
                    if writer.write_all(resp.as_bytes()).is_ok() && writer.flush().is_ok() {
                        drop(writer);
                        let (raw_stream, preloaded) = take_reader_buffer(reader);
                        if let Ok(ws_conn) = WsConn::from_accepted_stream(raw_stream, preloaded) {
                            let _ = room_tx.send(HubEvent::Incoming(IncomingWs {
                                conn: ws_conn,
                                auth_username,
                                auth_rp,
                                auth_license_level,
                                auth_unlock_all,
                                claim_id,
                            }));
                        }
                    }
                    return;
                }
            }
            let _ = write_text_error(&mut writer, 400, "WebSocket Upgrade Required", false);
            return;
        }

        let keep_alive = req.keep_alive;
        if let Err(err) = dispatch_request(&mut writer, &req, roots, store, room_tx, campaign) {
            if !is_benign_disconnect(&err) {
                eprintln!("http write error: {err}");
            }
            break;
        }
        if !keep_alive {
            break;
        }
    }
}

fn read_request(reader: &mut BufReader<TcpStream>) -> Result<Option<ParsedRequest>, (u16, &'static str)> {
    let mut req_line = String::new();
    match read_bounded_line(reader, &mut req_line) {
        Ok(0) => return Ok(None),
        Ok(_) => {}
        Err(e) if is_benign_disconnect(&e) => return Ok(None),
        Err(_) => return Err((400, "Bad Request")),
    }
    let trimmed = req_line.trim_end_matches(['\r', '\n']);
    if trimmed.is_empty() {
        return Ok(None);
    }

    let mut parts = trimmed.split_whitespace();
    let method_str = parts.next().ok_or((400, "Bad Request"))?;
    let target = parts.next().ok_or((400, "Bad Request"))?.to_string();
    let version = parts.next().ok_or((400, "Bad Request"))?;
    if parts.next().is_some() || !version.starts_with("HTTP/1.") {
        return Err((400, "Bad Request"));
    }

    let mut range = None;
    let mut authorization = None;
    let mut sec_fetch_site = None;
    let mut kr_mask = None;
    let mut conn_hdr: Option<String> = None;
    let mut upgrade: Option<String> = None;
    let mut ws_key: Option<String> = None;
    let mut content_len: u64 = 0;

    for _ in 0..MAX_HEADER_LINES {
        let mut line = String::new();
        let n = read_bounded_line(reader, &mut line).map_err(|_| (400, "Bad Request"))?;
        if n == 0 {
            break;
        }
        let hdr = line.trim_end_matches(['\r', '\n']);
        if hdr.is_empty() {
            let method = match method_str {
                "GET" => Method::Get,
                "HEAD" => Method::Head,
                "POST" => Method::Post,
                "OPTIONS" => Method::Options,
                _ => return Err((405, "Method Not Allowed")),
            };
            if matches!(method, Method::Get | Method::Head) && content_len > 0 {
                return Err((400, "Bad Request"));
            }
            if content_len as usize > MAX_BODY_BYTES {
                return Err((413, "Payload Too Large"));
            }
            let mut body = vec![0u8; content_len as usize];
            if !body.is_empty() {
                reader.read_exact(&mut body).map_err(|_| (400, "Bad Request"))?;
            }
            let default_keep_alive = version == "HTTP/1.1";
            let keep_alive = match conn_hdr.as_deref().map(str::to_ascii_lowercase).as_deref() {
                Some(v) if v.contains("close") => false,
                Some(v) if v.contains("keep-alive") => true,
                _ => default_keep_alive,
            };
            return Ok(Some(ParsedRequest {
                method,
                target,
                range,
                authorization,
                sec_fetch_site,
                kr_mask,
                keep_alive,
                upgrade,
                ws_key,
                body,
            }));
        }

        if let Some((name, val)) = hdr.split_once(':') {
            let name_lc = name.trim().to_ascii_lowercase();
            let val = val.trim();
            match name_lc.as_str() {
                "range" => range = Some(val.to_string()),
                "authorization" => authorization = Some(val.to_string()),
                "sec-fetch-site" => sec_fetch_site = Some(val.to_string()),
                "x-kr-mask" => kr_mask = Some(val.to_string()),
                "connection" => conn_hdr = Some(val.to_string()),
                "upgrade" => upgrade = Some(val.to_string()),
                "sec-websocket-key" => ws_key = Some(val.to_string()),
                "content-length" => {
                    content_len = val.parse::<u64>().map_err(|_| (400, "Bad Request"))?;
                }
                _ => {}
            }
        } else {
            return Err((400, "Bad Request"));
        }
    }

    Err((431, "Request Header Fields Too Large"))
}

fn read_bounded_line(reader: &mut BufReader<TcpStream>, out: &mut String) -> io::Result<usize> {
    let mut total = 0usize;
    loop {
        let avail = reader.fill_buf()?;
        if avail.is_empty() {
            return Ok(total);
        }
        let (consume, done) = match avail.iter().position(|&b| b == b'\n') {
            Some(pos) => (pos + 1, true),
            None => (avail.len(), false),
        };
        if total + consume > MAX_LINE_BYTES {
            return Err(io::Error::new(ErrorKind::InvalidData, "header line too long"));
        }
        let s = std::str::from_utf8(&avail[..consume])
            .map_err(|_| io::Error::new(ErrorKind::InvalidData, "non-utf8 header"))?;
        out.push_str(s);
        reader.consume(consume);
        total += consume;
        if done {
            return Ok(total);
        }
    }
}

fn dispatch_request(
    writer: &mut TcpStream,
    req: &ParsedRequest,
    roots: &ResolvedRoots,
    store: &Arc<dyn PlayerStore>,
    room_tx: &Sender<HubEvent>,
    campaign: &crate::campaign_api::CampaignCache,
) -> io::Result<()> {
    let without_frag = req.target.split('#').next().unwrap_or("");
    let (clean_target, query_str) = match without_frag.split_once('?') {
        Some((p, q)) => (p, q),
        None => (without_frag, ""),
    };
    if req.method == Method::Options {
        return write_options_ok(writer, req.keep_alive);
    }
    if clean_target.starts_with("/api/") {
        return dispatch_api(writer, req, clean_target, query_str, roots, store, room_tx, campaign);
    }

    if !matches!(req.method, Method::Get | Method::Head) {
        return write_text_error(writer, 405, "Method Not Allowed", req.keep_alive);
    }

    let is_data_req = clean_target.starts_with("/data/");
    let mut data_mask_key_nonce: Option<([u8; 32], [u8; 12])> = None;
    if is_data_req && roots.vault.is_some() {
        let Some(tok) = bearer_token(req) else {
            return write_text_error(writer, 401, "Unauthorized", req.keep_alive);
        };
        let authed = matches!(store.resolve_session(tok), Ok(Some(_)));
        if !authed {
            return write_text_error(writer, 401, "Unauthorized", req.keep_alive);
        }
        if req.range.is_none() {
            if let Some(mask_hex) = req.kr_mask.as_deref() {
                if let Some(nonce) = hex_decode_12(mask_hex) {
                    let decoded_path = percent_decode(clean_target)
                        .unwrap_or_else(|| clean_target.to_string());
                    let key = derive_pack_mask_key(tok, &decoded_path, mask_hex);
                    data_mask_key_nonce = Some((key, nonce));
                }
            }
        }
    }

    let Some(path) = resolve_request_path(&req.target, roots) else {
        return write_text_error(writer, 404, "Not Found", req.keep_alive);
    };

    let mut file = match File::open(&path) {
        Ok(f) => f,
        Err(_) => return write_text_error(writer, 404, "Not Found", req.keep_alive),
    };
    let meta = file.metadata()?;
    if !meta.is_file() {
        return write_text_error(writer, 404, "Not Found", req.keep_alive);
    }

    let total_len = meta.len();
    let mime = if data_mask_key_nonce.is_some() {
        "application/octet-stream"
    } else {
        content_type_for(&path)
    };
    let conn_val = if req.keep_alive { "keep-alive" } else { "close" };
    let cache_hdr = if data_mask_key_nonce.is_some() {
        "no-store"
    } else if is_data_req && roots.vault.is_some() {
        "private, max-age=86400"
    } else if is_data_req {
        "public, max-age=31536000, immutable"
    } else {
        "no-store"
    };

    if let Some((key, nonce)) = data_mask_key_nonce {
        let head = format!(
            "HTTP/1.1 200 OK\r\n\
             Content-Type: {mime}\r\n\
             Content-Length: {total_len}\r\n\
             X-KR-Masked: 1\r\n\
             Cross-Origin-Opener-Policy: same-origin\r\n\
             Cross-Origin-Embedder-Policy: credentialless\r\n\
             Cross-Origin-Resource-Policy: same-origin\r\n\
             Cache-Control: no-store\r\n\
             Connection: {conn_val}\r\n\r\n"
        );
        writer.write_all(head.as_bytes())?;
        if req.method == Method::Get {
            stream_exact_bytes_chacha20(&mut file, writer, total_len, &key, &nonce)?;
        }
        return writer.flush();
    }

    if let Some(range_hdr) = req.range.as_deref() {
        match parse_byte_range(range_hdr, total_len) {
            Some(ByteRange::Span { start, end }) => {
                let len = end - start + 1;
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\n\
                     Content-Type: {mime}\r\n\
                     Content-Length: {len}\r\n\
                     Content-Range: bytes {start}-{end}/{total_len}\r\n\
                     Accept-Ranges: bytes\r\n\
                     Cross-Origin-Opener-Policy: same-origin\r\n\
                     Cross-Origin-Embedder-Policy: credentialless\r\n\
                     Cross-Origin-Resource-Policy: same-origin\r\n\
                     Cache-Control: {cache_hdr}\r\n\
                     Connection: {conn_val}\r\n\r\n"
                );
                writer.write_all(head.as_bytes())?;
                if req.method == Method::Get {
                    file.seek(SeekFrom::Start(start))?;
                    stream_exact_bytes(&mut file, writer, len)?;
                }
                return writer.flush();
            }
            Some(ByteRange::Unsatisfiable) => {
                let body = "Range Not Satisfiable\n";
                let head = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\n\
                     Content-Type: text/plain; charset=utf-8\r\n\
                     Content-Length: {}\r\n\
                     Content-Range: bytes */{total_len}\r\n\
                     Cross-Origin-Opener-Policy: same-origin\r\n\
                     Cross-Origin-Embedder-Policy: credentialless\r\n\
                     Cache-Control: no-store\r\n\
                     Connection: {conn_val}\r\n\r\n{body}",
                    body.len()
                );
                writer.write_all(head.as_bytes())?;
                return writer.flush();
            }
            None => {}
        }
    }

    let head = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: {mime}\r\n\
         Content-Length: {total_len}\r\n\
         Accept-Ranges: bytes\r\n\
         Cross-Origin-Opener-Policy: same-origin\r\n\
         Cross-Origin-Embedder-Policy: credentialless\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Cache-Control: {cache_hdr}\r\n\
         Connection: {conn_val}\r\n\r\n"
    );
    writer.write_all(head.as_bytes())?;
    if req.method == Method::Get {
        stream_exact_bytes(&mut file, writer, total_len)?;
    }
    writer.flush()
}

fn bearer_token(req: &ParsedRequest) -> Option<&str> {
    let hdr = req.authorization.as_deref()?;
    hdr.strip_prefix("Bearer ")
        .or_else(|| hdr.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k.eq_ignore_ascii_case(key) {
                return Some(v);
            }
        }
    }
    None
}

fn write_json(
    writer: &mut TcpStream,
    status: u16,
    reason: &str,
    body: &str,
    keep_alive: bool,
    head_only: bool,
) -> io::Result<()> {
    let conn_val = if keep_alive { "keep-alive" } else { "close" };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: application/json; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Cross-Origin-Opener-Policy: same-origin\r\n\
         Cross-Origin-Embedder-Policy: credentialless\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Cache-Control: no-store\r\n\
         Connection: {conn_val}\r\n\r\n",
        body.len()
    );
    writer.write_all(head.as_bytes())?;
    if !head_only {
        writer.write_all(body.as_bytes())?;
    }
    writer.flush()
}

fn write_json_err(writer: &mut TcpStream, status: u16, reason: &str, msg: &str, keep_alive: bool) -> io::Result<()> {
    let body = format!("{{\"error\":\"{}\"}}", escape_json(msg));
    write_json(writer, status, reason, &body, keep_alive, false)
}

fn write_options_ok(writer: &mut TcpStream, keep_alive: bool) -> io::Result<()> {
    let conn_val = if keep_alive { "keep-alive" } else { "close" };
    let head = format!(
        "HTTP/1.1 204 No Content\r\n\
         Allow: GET, HEAD, POST, OPTIONS\r\n\
         Content-Length: 0\r\n\
         Cross-Origin-Opener-Policy: same-origin\r\n\
         Cross-Origin-Embedder-Policy: credentialless\r\n\
         Connection: {conn_val}\r\n\r\n"
    );
    writer.write_all(head.as_bytes())?;
    writer.flush()
}

fn write_binary_ghost(
    writer: &mut TcpStream,
    bytes: &[u8],
    run_id: Option<i64>,
    keep_alive: bool,
    head_only: bool,
) -> io::Result<()> {
    let conn_val = if keep_alive { "keep-alive" } else { "close" };
    let run_hdr = run_id
        .map(|id| format!("X-Run-Id: {id}\r\n"))
        .unwrap_or_default();
    let head = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: application/octet-stream\r\n\
         Content-Length: {}\r\n\
         {run_hdr}\
         Cross-Origin-Opener-Policy: same-origin\r\n\
         Cross-Origin-Embedder-Policy: credentialless\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Cache-Control: no-store\r\n\
         Connection: {conn_val}\r\n\r\n",
        bytes.len()
    );
    writer.write_all(head.as_bytes())?;
    if !head_only {
        writer.write_all(bytes)?;
    }
    writer.flush()
}

fn write_png(
    writer: &mut TcpStream,
    bytes: &[u8],
    keep_alive: bool,
    head_only: bool,
) -> io::Result<()> {
    let conn_val = if keep_alive { "keep-alive" } else { "close" };
    let head = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: image/png\r\n\
         Content-Length: {}\r\n\
         Cross-Origin-Opener-Policy: same-origin\r\n\
         Cross-Origin-Embedder-Policy: credentialless\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Cache-Control: public, max-age=86400\r\n\
         Connection: {conn_val}\r\n\r\n",
        bytes.len()
    );
    writer.write_all(head.as_bytes())?;
    if !head_only {
        writer.write_all(bytes)?;
    }
    writer.flush()
}

fn dispatch_api(
    writer: &mut TcpStream,
    req: &ParsedRequest,
    path: &str,
    query: &str,
    roots: &ResolvedRoots,
    store: &Arc<dyn PlayerStore>,
    room_tx: &Sender<HubEvent>,
    campaign: &crate::campaign_api::CampaignCache,
) -> io::Result<()> {
    let head_only = req.method == Method::Head;

    if crate::campaign_api::try_handle_campaign_route(
        writer,
        req.method == Method::Post,
        matches!(req.method, Method::Get | Method::Head),
        head_only,
        req.keep_alive,
        path,
        query,
        &req.body,
        bearer_token(req),
        roots.vfs.as_ref(),
        store,
        campaign,
        |username, rp, license_level, unlock_all| {
            if let Some(key) = RoomHub::normalize_user_key(username) {
                let _ = room_tx.send(HubEvent::UpdateUserProgress {
                    user_key: key,
                    rp,
                    license_level: Some(license_level),
                    unlock_all: Some(unlock_all),
                });
            }
        },
    )? {
        return Ok(());
    }

    if path == "/api/diag" && req.method == Method::Post {
        let len = req.body.len().min(4096);
        let msg = String::from_utf8_lossy(&req.body[..len]);
        println!("[client-diag] {msg}");
        return write_json(writer, 200, "OK", "{\"ok\":true}", req.keep_alive, head_only);
    }

    if path == "/api/auth/login" && req.method == Method::Post {
        let body_str = String::from_utf8_lossy(&req.body);
        let Some(username) = json_str(&body_str, "username") else {
            return write_json_err(writer, 400, "Bad Request", "username is required", req.keep_alive);
        };
        let password = json_str(&body_str, "password");
        let claim_id = json_str(&body_str, "claimId")
            .map(|s| s.trim().chars().take(64).collect::<String>())
            .filter(|s| !s.is_empty());
        return match store.login_or_register(&username, password.as_deref()) {
            Ok(out) => {
                if let Err(reason) =
                    acquire_user_session(room_tx, &out.profile.username, claim_id)
                {
                    // Revoke only this newly minted token (never touches the active session's token).
                    let _ = store.logout_session(&out.token);
                    return write_session_conflict(
                        writer,
                        &reason,
                        &out.profile.username,
                        req.keep_alive,
                    );
                }
                let json = format!(
                    "{{\"token\":\"{}\",\"isNewAccount\":{},\"profile\":{}}}",
                    escape_json(&out.token),
                    out.is_new_account,
                    out.profile.to_json()
                );
                write_json(writer, 200, "OK", &json, req.keep_alive, false)
            }
            Err(msg) => {
                let status = if msg.contains("password") || msg.contains("Password") {
                    (401, "Unauthorized")
                } else {
                    (400, "Bad Request")
                };
                write_json_err(writer, status.0, status.1, &msg, req.keep_alive)
            }
        };
    }

    if path == "/api/auth/logout" && req.method == Method::Post {
        let tok_opt = bearer_token(req)
            .or_else(|| query_param(query, "token"));
        if let Some(tok) = tok_opt {
            if let Ok(Some(uname)) = store.logout_session(tok) {
                if let Some(key) = RoomHub::normalize_user_key(&uname) {
                    let _ = room_tx.send(HubEvent::ReleaseSession {
                        user_key: key,
                        claim_id: None,
                    });
                }
            }
        }
        return write_json(writer, 200, "OK", "{\"ok\":true}", req.keep_alive, false);
    }

    if path == "/api/ws/bye" && req.method == Method::Post {
        // Fired via `navigator.sendBeacon` on tab close / reload: drops any loading lease or
        // live WS owned by THIS specific tab `claim` IMMEDIATELY (without revoking the persistent
        // login token and WITHOUT disturbing another active tab when a blocked tab closes!).
        let tok_opt = bearer_token(req)
            .or_else(|| query_param(query, "token"));
        let body_str = String::from_utf8_lossy(&req.body);
        let claim_id = query_param(query, "claim")
            .and_then(percent_decode)
            .or_else(|| json_str(&body_str, "claimId"))
            .map(|s| s.trim().chars().take(64).collect::<String>())
            .filter(|s| !s.is_empty());
        if let Some(tok) = tok_opt {
            if let Ok(Some(profile)) = store.resolve_session(tok) {
                if let Some(key) = RoomHub::normalize_user_key(&profile.username) {
                    let _ = room_tx.send(HubEvent::ReleaseSession {
                        user_key: key,
                        claim_id,
                    });
                }
            }
        }
        return write_json(writer, 200, "OK", "{\"ok\":true}", req.keep_alive, false);
    }

    if path == "/api/session/claim" && req.method == Method::Post {
        // Acquires or refreshes the per-account loading lease while the client downloads WASM &
        // `.rho` packs on the login loading page, immediately blocking simultaneous 2nd tabs/devices!
        let Some(tok) = bearer_token(req) else {
            return write_json_err(writer, 401, "Unauthorized", "missing bearer token", req.keep_alive);
        };
        let body_str = String::from_utf8_lossy(&req.body);
        let Some(claim_id) = json_str(&body_str, "claimId")
            .map(|s| s.trim().chars().take(64).collect::<String>())
            .filter(|s| !s.is_empty())
        else {
            return write_json_err(writer, 400, "Bad Request", "claimId is required", req.keep_alive);
        };
        return match store.resolve_session(tok) {
            Ok(Some(profile)) => {
                match acquire_user_session(room_tx, &profile.username, Some(claim_id)) {
                    Ok(()) => write_json(writer, 200, "OK", "{\"ok\":true}", req.keep_alive, false),
                    Err(reason) => write_session_conflict(
                        writer,
                        &reason,
                        &profile.username,
                        req.keep_alive,
                    ),
                }
            }
            Ok(None) => write_json_err(writer, 401, "Unauthorized", "session expired", req.keep_alive),
            Err(e) => write_json_err(writer, 500, "Internal Server Error", &e, req.keep_alive),
        };
    }

    if path == "/api/profile" && matches!(req.method, Method::Get | Method::Head) {
        let Some(tok) = bearer_token(req) else {
            return write_json_err(writer, 401, "Unauthorized", "missing bearer token", req.keep_alive);
        };
        let claim_id = query_param(query, "claim")
            .and_then(percent_decode)
            .map(|s| s.trim().chars().take(64).collect::<String>())
            .filter(|s| !s.is_empty());
        return match store.resolve_session(tok) {
            Ok(Some(profile)) => {
                if !head_only {
                    if let Some(cid) = claim_id {
                        if let Err(reason) =
                            acquire_user_session(room_tx, &profile.username, Some(cid))
                        {
                            return write_session_conflict(
                                writer,
                                &reason,
                                &profile.username,
                                req.keep_alive,
                            );
                        }
                    }
                }
                write_json(writer, 200, "OK", &profile.to_json(), req.keep_alive, head_only)
            }
            Ok(None) => write_json_err(writer, 401, "Unauthorized", "session expired", req.keep_alive),
            Err(e) => write_json_err(writer, 500, "Internal Server Error", &e, req.keep_alive),
        };
    }

    if path == "/api/profile/equip" && req.method == Method::Post {
        let Some(tok) = bearer_token(req) else {
            return write_json_err(writer, 401, "Unauthorized", "missing bearer token", req.keep_alive);
        };
        let body_str = String::from_utf8_lossy(&req.body);
        let kart_id = json_i64(&body_str, "kartId").map(|v| v as i16);
        let kart_folder = json_str(&body_str, "kartFolder");
        let char_name = json_str(&body_str, "charName");
        return match store.equip_loadout(tok, kart_id, kart_folder.as_deref(), char_name.as_deref()) {
            Ok(profile) => write_json(writer, 200, "OK", &profile.to_json(), req.keep_alive, false),
            Err(msg) => {
                let st = if msg == "unauthorized" { (401, "Unauthorized") } else { (400, "Bad Request") };
                write_json_err(writer, st.0, st.1, &msg, req.keep_alive)
            }
        };
    }

    if path == "/api/shop/buy" && req.method == Method::Post {
        let Some(tok) = bearer_token(req) else {
            return write_json_err(writer, 401, "Unauthorized", "missing bearer token", req.keep_alive);
        };
        let body_str = String::from_utf8_lossy(&req.body);
        let Some(item_kind) = json_str(&body_str, "itemKind") else {
            return write_json_err(writer, 400, "Bad Request", "itemKind is required", req.keep_alive);
        };
        let Some(item_key) = json_str(&body_str, "itemKey")
            .or_else(|| json_i64(&body_str, "itemKey").map(|v| v.to_string()))
        else {
            return write_json_err(writer, 400, "Bad Request", "itemKey is required", req.keep_alive);
        };
        let kart_folder = json_str(&body_str, "kartFolder");
        return match store.buy_item(tok, &item_kind, &item_key, kart_folder.as_deref()) {
            Ok(profile) => write_json(writer, 200, "OK", &profile.to_json(), req.keep_alive, false),
            Err(msg) => {
                let st = if msg == "unauthorized" { (401, "Unauthorized") } else { (400, "Bad Request") };
                write_json_err(writer, st.0, st.1, &msg, req.keep_alive)
            }
        };
    }

    if path == "/api/runs" && req.method == Method::Post {
        let Some(tok) = bearer_token(req) else {
            return write_json_err(writer, 401, "Unauthorized", "missing bearer token", req.keep_alive);
        };
        let profile = match store.resolve_session(tok) {
            Ok(Some(p)) => p,
            Ok(None) => {
                return write_json_err(writer, 401, "Unauthorized", "unauthorized", req.keep_alive);
            }
            Err(e) => {
                return write_json_err(writer, 500, "Internal Server Error", &e, req.keep_alive);
            }
        };
        let body_str = String::from_utf8_lossy(&req.body);
        let Some(track_id) = json_str(&body_str, "trackId") else {
            return write_json_err(writer, 400, "Bad Request", "trackId is required", req.keep_alive);
        };
        let Some(finish_time_ms) = json_i64(&body_str, "finishTimeMs").map(|v| v.max(0) as u32) else {
            return write_json_err(writer, 400, "Bad Request", "finishTimeMs is required", req.keep_alive);
        };
        let mode = json_str(&body_str, "mode").unwrap_or_else(|| "speed".to_string());
        let speed_type = canonical_speed_type(
            json_i64(&body_str, "speedType")
                .unwrap_or(SPEED_CHANNEL_ROOKIE as i64)
                .clamp(0, 5) as u8,
        );
        if !can_enter_speed_channel(profile.license_level, profile.unlock_all, speed_type) {
            return write_json_err(
                writer,
                403,
                "Forbidden",
                &speed_channel_license_error(speed_type),
                req.keep_alive,
            );
        }
        let kart_id = json_i64(&body_str, "kartId").unwrap_or(114) as i16;
        let kart_folder = json_str(&body_str, "kartFolder").unwrap_or_else(|| "cotton7".to_string());
        let char_name = json_str(&body_str, "charName").unwrap_or_else(|| "dao".to_string());
        let rank = json_i64(&body_str, "rank").unwrap_or(1).clamp(1, 8) as u8;
        let lap_splits_ms = json_u32_array(&body_str, "lapSplitsMs");
        let ghost_bytes = match json_str(&body_str, "ghostB64") {
            Some(b64) if !b64.is_empty() => match base64_decode(&b64) {
                Ok(b) => Some(b),
                Err(e) => return write_json_err(writer, 400, "Bad Request", &e, req.keep_alive),
            },
            _ => None,
        };
        let run_req = SubmitRunReq {
            track_id,
            mode,
            speed_type,
            kart_id,
            kart_folder,
            char_name,
            finish_time_ms,
            lap_splits_ms,
            rank,
            ghost_bytes,
        };
        return match store.submit_run(tok, run_req) {
            Ok(resp) => {
                if let Some(key) = RoomHub::normalize_user_key(&resp.profile.username) {
                    let _ = room_tx.send(HubEvent::UpdateUserProgress {
                        user_key: key,
                        rp: resp.profile.rp,
                        license_level: Some(resp.profile.license_level),
                        unlock_all: Some(resp.profile.unlock_all),
                    });
                }
                write_json(writer, 200, "OK", &resp.to_json(), req.keep_alive, false)
            }
            Err(msg) => {
                let st = if msg == "unauthorized" { (401, "Unauthorized") } else { (400, "Bad Request") };
                write_json_err(writer, st.0, st.1, &msg, req.keep_alive)
            }
        };
    }

    if let Some(asset_name) = path.strip_prefix("/api/podium_asset/") {
        if matches!(req.method, Method::Get | Method::Head) {
            let entry: Option<(&str, bool)> = match asset_name {
                "award_indi.1s" => Some(("stuff/award/board/award_indi.1s", false)),
                "award_team.1s" => Some(("stuff/award/board/award_team.1s", false)),
                "award_indi.png" => Some(("zeta/cn/ppl/result/default/award_indi.png", true)),
                "award_team.png" => Some(("zeta/cn/ppl/result/default/award_team.png", true)),
                "star_alpha.png" => Some(("stuff/award/effect/별알파.png", true)),
                "tri_alpha.png" => Some(("stuff/award/effect/세모알파.png", true)),
                _ => None,
            };
            let Some((vfs_path, is_png)) = entry else {
                return write_json_err(writer, 404, "Not Found", "unknown podium asset", req.keep_alive);
            };
            if let Some(ref vfs) = roots.vfs {
                if let Ok(bytes) = vfs.read(vfs_path) {
                    if is_png {
                        return write_png(writer, &bytes, req.keep_alive, head_only);
                    }
                    let conn_val = if req.keep_alive { "keep-alive" } else { "close" };
                    let head = format!(
                        "HTTP/1.1 200 OK\r\n\
                         Content-Type: application/octet-stream\r\n\
                         Content-Length: {}\r\n\
                         Cross-Origin-Opener-Policy: same-origin\r\n\
                         Cross-Origin-Embedder-Policy: credentialless\r\n\
                         Cross-Origin-Resource-Policy: same-origin\r\n\
                         Cache-Control: public, max-age=86400\r\n\
                         Connection: {conn_val}\r\n\r\n",
                        bytes.len()
                    );
                    writer.write_all(head.as_bytes())?;
                    if !head_only {
                        writer.write_all(&bytes)?;
                    }
                    return writer.flush();
                }
            }
            return write_json_err(writer, 404, "Not Found", "podium asset unavailable", req.keep_alive);
        }
    }

    if let Some(rest) = path.strip_prefix("/api/tracks/") {
        if let Some(folder) = rest.strip_suffix("/preview.png") {
            if matches!(req.method, Method::Get | Method::Head) {
                let valid = !folder.is_empty()
                    && folder.len() <= 64
                    && folder
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
                if !valid {
                    return write_json_err(writer, 400, "Bad Request", "invalid track folder", req.keep_alive);
                }
                if let Some(ref vfs) = roots.vfs {
                    for name in [
                        "xt_trackCard.png",
                        "xt_trackThumb.png",
                        "xt_minimap.png",
                        "xt_bigmap.png",
                    ] {
                        if let Ok(bytes) = vfs.read(&format!("KartRider/track/{folder}/{name}")) {
                            return write_png(writer, &bytes, req.keep_alive, head_only);
                        }
                    }
                }
                return write_json_err(writer, 404, "Not Found", "track preview not found", req.keep_alive);
            }
        }
        if let Some(track_id) = rest.strip_suffix("/leaderboard") {
            if matches!(req.method, Method::Get | Method::Head) {
                let speed = query_param(query, "speed")
                    .and_then(|s| s.parse::<u8>().ok())
                    .unwrap_or(3);
                let tok = bearer_token(req);
                return match store.track_leaderboard(tok, track_id, speed, 10) {
                    Ok(lb) => write_json(writer, 200, "OK", &lb.to_json(), req.keep_alive, head_only),
                    Err(e) => write_json_err(writer, 500, "Internal Server Error", &e, req.keep_alive),
                };
            }
        }
        if let Some(track_id) = rest.strip_suffix("/ghost") {
            if matches!(req.method, Method::Get | Method::Head) {
                let speed = query_param(query, "speed")
                    .and_then(|s| s.parse::<u8>().ok())
                    .unwrap_or(3);
                let target = query_param(query, "target").unwrap_or("pb");
                let tok = bearer_token(req);
                return match store.load_track_ghost(tok, track_id, speed, target) {
                    Ok(Some((run_id, bytes))) => {
                        write_binary_ghost(writer, &bytes, Some(run_id), req.keep_alive, head_only)
                    }
                    Ok(None) => write_json_err(writer, 404, "Not Found", "no ghost available", req.keep_alive),
                    Err(e) => write_json_err(writer, 500, "Internal Server Error", &e, req.keep_alive),
                };
            }
        }
    }

    if path == "/api/boot/ticket" && req.method == Method::Post {
        if let Some(site) = req.sec_fetch_site.as_deref() {
            if !site.eq_ignore_ascii_case("same-origin") && !site.eq_ignore_ascii_case("none") {
                return write_json_err(writer, 403, "Forbidden", "cross-site denied", req.keep_alive);
            }
        }
        let Some(tok) = bearer_token(req) else {
            return write_json_err(writer, 401, "Unauthorized", "missing bearer token", req.keep_alive);
        };
        let profile = match store.resolve_session(tok) {
            Ok(Some(p)) => p,
            Ok(None) => return write_json_err(writer, 401, "Unauthorized", "session expired", req.keep_alive),
            Err(e) => return write_json_err(writer, 500, "Internal Server Error", &e, req.keep_alive),
        };
        let Some(ref vault) = roots.vault else {
            return write_json_err(writer, 404, "Not Found", "vault unavailable", req.keep_alive);
        };
        return match vault.issue_ticket(&profile.username) {
            Ok((tid, sn)) => {
                let body = format!("{{\"tid\":\"{tid}\",\"sn\":\"{sn}\"}}");
                write_json(writer, 200, "OK", &body, req.keep_alive, false)
            }
            Err(e) => write_json_err(writer, 500, "Internal Server Error", &e, req.keep_alive),
        };
    }

    if path == "/api/boot/engine" && req.method == Method::Post {
        if let Some(site) = req.sec_fetch_site.as_deref() {
            if !site.eq_ignore_ascii_case("same-origin") && !site.eq_ignore_ascii_case("none") {
                return write_json_err(writer, 403, "Forbidden", "cross-site denied", req.keep_alive);
            }
        }
        let Some(tok) = bearer_token(req) else {
            return write_json_err(writer, 401, "Unauthorized", "missing bearer token", req.keep_alive);
        };
        let profile = match store.resolve_session(tok) {
            Ok(Some(p)) => p,
            Ok(None) => return write_json_err(writer, 401, "Unauthorized", "session expired", req.keep_alive),
            Err(e) => return write_json_err(writer, 500, "Internal Server Error", &e, req.keep_alive),
        };
        let Some(ref vault) = roots.vault else {
            return write_json_err(writer, 404, "Not Found", "vault unavailable", req.keep_alive);
        };
        let body_str = String::from_utf8_lossy(&req.body);
        let Some(tid) = json_str(&body_str, "tid") else {
            return write_json_err(writer, 400, "Bad Request", "tid required", req.keep_alive);
        };
        let Some(cn) = json_str(&body_str, "cn").filter(|s| !s.is_empty() && s.len() <= 64) else {
            return write_json_err(writer, 400, "Bad Request", "cn required", req.keep_alive);
        };
        let Some(sn) = vault.consume_ticket(&tid, &profile.username) else {
            return write_json_err(writer, 403, "Forbidden", "invalid or expired ticket", req.keep_alive);
        };

        if let Some(cpk_b64) = json_str(&body_str, "cpk").filter(|s| !s.is_empty()) {
            let Ok(cpk_bytes) = base64_decode(&cpk_b64) else {
                return write_json_err(writer, 400, "Bad Request", "invalid cpk", req.keep_alive);
            };
            let Ok(client_pk) = p256::PublicKey::from_sec1_bytes(&cpk_bytes) else {
                return write_json_err(writer, 400, "Bad Request", "invalid p256 key", req.keep_alive);
            };
            let server_sk = p256::ecdh::EphemeralSecret::random(&mut OsRng);
            let server_pk_point = server_sk.public_key().to_encoded_point(false);
            let qs = server_pk_point.as_bytes();
            if qs.len() != 65 {
                return write_json_err(writer, 500, "Internal Server Error", "pubkey length", req.keep_alive);
            }
            let shared = server_sk.diffie_hellman(&client_pk);
            let aad = format!("{tid}|{cn}|{sn}");
            let mut hasher = Sha256::new();
            hasher.update(shared.raw_secret_bytes());
            hasher.update(b"kr-ecdh-v1|");
            hasher.update(aad.as_bytes());
            let key_bytes: [u8; 32] = hasher.finalize().into();

            let mut iv = [0u8; 12];
            if getrandom::getrandom(&mut iv).is_err() {
                return write_json_err(writer, 500, "Internal Server Error", "rng error", req.keep_alive);
            }
            let Ok(cipher) = Aes256Gcm::new_from_slice(&key_bytes) else {
                return write_json_err(writer, 500, "Internal Server Error", "cipher init", req.keep_alive);
            };
            let Ok(ct) = cipher.encrypt(
                &Nonce::from(iv),
                Payload {
                    msg: &vault.engine_z,
                    aad: aad.as_bytes(),
                },
            ) else {
                return write_json_err(writer, 500, "Internal Server Error", "encrypt failed", req.keep_alive);
            };
            let mut out = Vec::with_capacity(4 + 65 + 12 + ct.len());
            out.extend_from_slice(b"KRW1");
            out.extend_from_slice(qs);
            out.extend_from_slice(&iv);
            out.extend_from_slice(&ct);
            return write_binary_opaque(writer, &out, req.keep_alive, head_only);
        }

        // Plain-HTTP LAN fallback (`KRW2`) when browser disables `crypto.subtle` on non-localhost HTTP.
        let mut seed = [0u8; 32];
        let mut iv = [0u8; 12];
        if getrandom::getrandom(&mut seed).is_err() || getrandom::getrandom(&mut iv).is_err() {
            return write_json_err(writer, 500, "Internal Server Error", "rng error", req.keep_alive);
        }
        let mut hasher = Sha256::new();
        hasher.update(seed);
        hasher.update(b"kr-lan-v1|");
        hasher.update(tok.as_bytes());
        hasher.update(b"|");
        hasher.update(tid.as_bytes());
        hasher.update(b"|");
        hasher.update(cn.as_bytes());
        hasher.update(b"|");
        hasher.update(sn.as_bytes());
        let key_bytes: [u8; 32] = hasher.finalize().into();
        let mut ct = (*vault.engine_z).clone();
        chacha20_xor(&key_bytes, &iv, 1, &mut ct);
        let mut out = Vec::with_capacity(4 + 32 + 12 + ct.len());
        out.extend_from_slice(b"KRW2");
        out.extend_from_slice(&seed);
        out.extend_from_slice(&iv);
        out.extend_from_slice(&ct);
        return write_binary_opaque(writer, &out, req.keep_alive, head_only);
    }

    if let Some(run_id_str) = path.strip_prefix("/api/ghost/") {
        if matches!(req.method, Method::Get | Method::Head) {
            if let Ok(run_id) = run_id_str.parse::<i64>() {
                return match store.load_ghost_by_run_id(run_id) {
                    Ok(Some(bytes)) => {
                        write_binary_ghost(writer, &bytes, Some(run_id), req.keep_alive, head_only)
                    }
                    Ok(None) => write_json_err(writer, 404, "Not Found", "ghost not found", req.keep_alive),
                    Err(e) => write_json_err(writer, 500, "Internal Server Error", &e, req.keep_alive),
                };
            }
        }
    }

    write_json_err(writer, 404, "Not Found", "unknown api route", req.keep_alive)
}

fn write_binary_opaque(
    writer: &mut TcpStream,
    bytes: &[u8],
    keep_alive: bool,
    head_only: bool,
) -> io::Result<()> {
    let conn_val = if keep_alive { "keep-alive" } else { "close" };
    let head = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: application/octet-stream\r\n\
         Content-Length: {}\r\n\
         Cross-Origin-Opener-Policy: same-origin\r\n\
         Cross-Origin-Embedder-Policy: credentialless\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Cache-Control: no-store\r\n\
         Connection: {conn_val}\r\n\r\n",
        bytes.len()
    );
    writer.write_all(head.as_bytes())?;
    if !head_only {
        writer.write_all(bytes)?;
    }
    writer.flush()
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0xf) as usize] as char);
    }
    out
}

fn hex_decode_12(hex: &str) -> Option<[u8; 12]> {
    let b = hex.as_bytes();
    if b.len() != 24 {
        return None;
    }
    let mut out = [0u8; 12];
    for i in 0..12 {
        let hi = hex_val(b[i * 2])?;
        let lo = hex_val(b[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Some(out)
}

fn derive_pack_mask_key(tok: &str, decoded_path: &str, nonce_hex: &str) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"kr-pack-v1|");
    h.update(tok.as_bytes());
    h.update(b"|");
    h.update(decoded_path.as_bytes());
    h.update(b"|");
    h.update(nonce_hex.as_bytes());
    h.finalize().into()
}

#[inline]
fn chacha_qr(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(7);
}

fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    let mut st = [0u32; 16];
    st[0] = 0x6170_7865;
    st[1] = 0x3320_646e;
    st[2] = 0x7962_2d32;
    st[3] = 0x6b20_6574;
    for i in 0..8 {
        st[4 + i] = u32::from_le_bytes(key[i * 4..i * 4 + 4].try_into().unwrap());
    }
    st[12] = counter;
    for i in 0..3 {
        st[13 + i] = u32::from_le_bytes(nonce[i * 4..i * 4 + 4].try_into().unwrap());
    }
    let mut w = st;
    for _ in 0..10 {
        chacha_qr(&mut w, 0, 4, 8, 12);
        chacha_qr(&mut w, 1, 5, 9, 13);
        chacha_qr(&mut w, 2, 6, 10, 14);
        chacha_qr(&mut w, 3, 7, 11, 15);
        chacha_qr(&mut w, 0, 5, 10, 15);
        chacha_qr(&mut w, 1, 6, 11, 12);
        chacha_qr(&mut w, 2, 7, 8, 13);
        chacha_qr(&mut w, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for i in 0..16 {
        let v = w[i].wrapping_add(st[i]).to_le_bytes();
        out[i * 4..i * 4 + 4].copy_from_slice(&v);
    }
    out
}

fn chacha20_xor(key: &[u8; 32], nonce: &[u8; 12], mut counter: u32, data: &mut [u8]) {
    for chunk in data.chunks_mut(64) {
        let ks = chacha20_block(key, counter, nonce);
        counter = counter.wrapping_add(1);
        for (b, k) in chunk.iter_mut().zip(ks.iter()) {
            *b ^= *k;
        }
    }
}

fn stream_exact_bytes_chacha20(
    file: &mut File,
    writer: &mut TcpStream,
    mut remaining: u64,
    key: &[u8; 32],
    nonce: &[u8; 12],
) -> io::Result<()> {
    let mut buf = [0u8; IO_CHUNK_BYTES];
    let mut block_counter: u32 = 1;
    let mut ks = [0u8; 64];
    let mut ks_pos: usize = 64;
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        let n = file.read(&mut buf[..to_read])?;
        if n == 0 {
            break;
        }
        for b in &mut buf[..n] {
            if ks_pos >= 64 {
                ks = chacha20_block(key, block_counter, nonce);
                block_counter = block_counter.wrapping_add(1);
                ks_pos = 0;
            }
            *b ^= ks[ks_pos];
            ks_pos += 1;
        }
        writer.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    Ok(())
}

fn stream_exact_bytes(file: &mut File, writer: &mut TcpStream, mut remaining: u64) -> io::Result<()> {
    let mut buf = [0u8; IO_CHUNK_BYTES];
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        let n = file.read(&mut buf[..to_read])?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    Ok(())
}

fn write_text_error(
    writer: &mut TcpStream,
    status: u16,
    reason: &str,
    keep_alive: bool,
) -> io::Result<()> {
    let body = format!("{status} {reason}\n");
    let conn = if keep_alive { "keep-alive" } else { "close" };
    let extra = if status == 405 { "Allow: GET, HEAD\r\n" } else { "" };
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         {extra}\
         Cross-Origin-Opener-Policy: same-origin\r\n\
         Cross-Origin-Embedder-Policy: credentialless\r\n\
         Cache-Control: no-store\r\n\
         Connection: {conn}\r\n\r\n\
         {body}",
        body.len()
    );
    writer.write_all(resp.as_bytes())?;
    writer.flush()
}

fn resolve_request_path(raw_target: &str, roots: &ResolvedRoots) -> Option<PathBuf> {
    let without_frag = raw_target.split('#').next()?;
    let without_query = without_frag.split('?').next()?;
    let decoded = percent_decode(without_query)?;
    if decoded.contains('\0') || decoded.contains('\\') {
        return None;
    }

    let trimmed = decoded.trim_start_matches('/');
    let (base_root, rel) = if trimmed == "data" {
        return None;
    } else if let Some(rest) = trimmed.strip_prefix("data/") {
        (&roots.data_root, rest)
    } else if trimmed.is_empty() {
        (&roots.web_root, "index.html")
    } else {
        (&roots.web_root, trimmed)
    };

    if base_root == &roots.web_root && roots.vault.is_some() {
        let lower = rel.to_ascii_lowercase();
        if lower == "app.js"
            || lower == "campaign.js"
            || lower == "audio-worklet.js"
            || lower.starts_with("pkg/")
            || lower.ends_with(".wasm")
            || lower.ends_with(".map")
        {
            return None;
        }
    }

    let mut joined = base_root.clone();
    let mut pushed_any = false;
    for seg in rel.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || (base_root == &roots.web_root && seg.starts_with('.')) {
            return None;
        }
        joined.push(seg);
        pushed_any = true;
    }
    if !pushed_any && base_root == &roots.data_root {
        return None;
    }
    if joined.is_dir() {
        joined.push("index.html");
    }

    if let Ok(canon) = fs::canonicalize(&joined) {
        if canon.starts_with(base_root) && canon.is_file() {
            return Some(canon);
        }
    }
    // Fallback for `/data/*` expansion packs (`extra.pk`, `*.krp`) stored in sibling `data_p3587/`.
    if base_root == &roots.data_root {
        if let Some(extra_dir) = kr_rho::vfs::extra_data_dir_for(&roots.data_root) {
            if let Ok(extra_root) = fs::canonicalize(&extra_dir) {
                let mut extra_joined = extra_root.clone();
                for seg in rel.split('/') {
                    if seg.is_empty() || seg == "." {
                        continue;
                    }
                    if seg == ".." {
                        return None;
                    }
                    extra_joined.push(seg);
                }
                if let Ok(canon) = fs::canonicalize(&extra_joined) {
                    if canon.starts_with(&extra_root) && canon.is_file() {
                        return Some(canon);
                    }
                }
            }
        }
    }
    None
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_val(bytes[i + 1])?;
            let lo = hex_val(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_byte_range(header: &str, total_len: u64) -> Option<ByteRange> {
    let spec = header.strip_prefix("bytes=")?.trim();
    if spec.contains(',') {
        return None; // Multi-part ranges fall back to 200 OK full representation.
    }
    if total_len == 0 {
        return Some(ByteRange::Unsatisfiable);
    }
    let (start_s, end_s) = spec.split_once('-')?;
    if start_s.is_empty() {
        let suffix: u64 = end_s.parse().ok()?;
        if suffix == 0 {
            return Some(ByteRange::Unsatisfiable);
        }
        let start = total_len.saturating_sub(suffix);
        return Some(ByteRange::Span {
            start,
            end: total_len - 1,
        });
    }
    let start: u64 = start_s.parse().ok()?;
    if start >= total_len {
        return Some(ByteRange::Unsatisfiable);
    }
    let end = if end_s.is_empty() {
        total_len - 1
    } else {
        end_s.parse::<u64>().ok()?.min(total_len - 1)
    };
    if end < start {
        return Some(ByteRange::Unsatisfiable);
    }
    Some(ByteRange::Span { start, end })
}

fn content_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("ico") => "image/x-icon",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn is_transient_accept_error(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        ErrorKind::Interrupted | ErrorKind::ConnectionAborted | ErrorKind::ConnectionReset
    )
}

fn is_benign_disconnect(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        ErrorKind::BrokenPipe
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::UnexpectedEof
            | ErrorKind::WouldBlock
            | ErrorKind::TimedOut
    )
}

fn speed_channel_name_en(speed_type: u8) -> &'static str {
    match canonical_speed_type(speed_type) {
        SPEED_CHANNEL_ROOKIE => "S1 Rookie",
        SPEED_CHANNEL_L2 => "L2 Fast",
        _ => "L1 Pro",
    }
}

fn required_license_name_en(speed_type: u8) -> &'static str {
    match required_license_for_speed_channel(speed_type) {
        4 => "L2",
        5 => "L1",
        _ => "Rookie",
    }
}

fn speed_channel_license_error(speed_type: u8) -> String {
    let req = required_license_name_en(speed_type);
    let ch = speed_channel_name_en(speed_type);
    format!("{req} license required for {ch} channel — pass Driver License exams first")
}

struct IncomingWs {
    conn: WsConn,
    auth_username: Option<String>,
    auth_rp: u32,
    auth_license_level: u8,
    auth_unlock_all: bool,
    claim_id: Option<String>,
}

struct LoadingLease {
    claim_id: String,
    expires_at: Instant,
}

enum HubEvent {
    Incoming(IncomingWs),
    AcquireSession {
        user_key: String,
        display_name: String,
        claim_id: Option<String>,
        reply: Sender<Result<(), String>>,
    },
    ReleaseSession {
        user_key: String,
        claim_id: Option<String>,
    },
    UpdateUserProgress {
        user_key: String,
        rp: u32,
        license_level: Option<u8>,
        unlock_all: Option<bool>,
    },
}

fn write_session_conflict(
    writer: &mut TcpStream,
    reason: &str,
    username: &str,
    keep_alive: bool,
) -> io::Result<()> {
    let json = format!(
        "{{\"error\":\"{}\",\"code\":\"SESSION_ACTIVE\",\"username\":\"{}\"}}",
        escape_json(reason),
        escape_json(username)
    );
    write_json(writer, 409, "Conflict", &json, keep_alive, false)
}

fn acquire_user_session(
    room_tx: &Sender<HubEvent>,
    display_name: &str,
    claim_id: Option<String>,
) -> Result<(), String> {
    let Some(user_key) = RoomHub::normalize_user_key(display_name) else {
        return Ok(());
    };
    let (reply_tx, reply_rx) = mpsc::channel();
    if room_tx
        .send(HubEvent::AcquireSession {
            user_key,
            display_name: display_name.trim().to_string(),
            claim_id,
            reply: reply_tx,
        })
        .is_err()
    {
        return Ok(());
    }
    match reply_rx.recv_timeout(Duration::from_secs(2)) {
        Ok(res) => res,
        Err(_) => Ok(()),
    }
}

struct HubClient {
    conn: WsConn,
    auth_username: Option<String>,
    auth_rp: u32,
    auth_license_level: u8,
    auth_unlock_all: bool,
    claim_id: Option<String>,
    user_key: Option<String>,
    room_code: Option<String>,
    slot: u8,
    last_activity: Instant,
    last_ping_sent: Instant,
}

const WS_IDLE_PING_SECS: u64 = 5;
const WS_DEAD_TIMEOUT_SECS: u64 = 20;
const LOADING_LEASE_TTL_SECS: u64 = 15;

const LOAD_BARRIER_TIMEOUT_MS: u32 = 25_000;
/// 600 ms settle buffer + exact 3.000000 s `3-2-1-GO!` countdown so all clients receive the
/// `Racing` epoch well before `3` triggers and schedule exact sample-locked audio tones.
const SYNC_COUNTDOWN_LEAD_US: u64 = 3_600_000;
/// Once the first racer crosses the finish line, give remaining players 10 seconds to finish
/// before returning the room to the Waiting Lobby with the race winner promoted to Room Owner.
const FINISH_RETURN_WAIT_US: u64 = 10_000_000;
/// Celebration camera settle window once every human racer has already crossed the finish line.
const FINISH_ALL_SETTLE_US: u64 = 3_200_000;

struct RoomState {
    code: String,
    owner_slot: u8,
    phase: RoomPhase,
    race_id: u32,
    loading_started_ms: u32,
    race_start_server_us: u64,
    finish_countdown_end_us: u64,
    all_finished_return_us: Option<u64>,
    winner_slot: Option<u8>,
    settings: RoomSettings,
    members: Vec<(u64, RoomMember)>,
    notice: Option<String>,
}

impl RoomState {
    fn loaded_count(&self) -> usize {
        self.members.iter().filter(|(_, m)| m.loaded).count()
    }

    fn all_members_loaded(&self) -> bool {
        !self.members.is_empty() && self.members.iter().all(|(_, m)| m.loaded)
    }

    fn all_members_finished(&self) -> bool {
        !self.members.is_empty() && self.members.iter().all(|(_, m)| m.finished)
    }

    fn finalize_race_to_lobby(&mut self) {
        let winner = self
            .members
            .iter()
            .filter(|(_, m)| m.finished && m.finish_time_ms.is_some_and(|t| t < u32::MAX))
            .min_by_key(|(_, m)| (m.finish_time_ms.unwrap_or(u32::MAX), m.slot))
            .map(|(_, m)| (m.slot, m.name.clone()));
        let (winner_slot, winner_name) = winner.unwrap_or_else(|| {
            self.members
                .iter()
                .find(|(_, m)| m.slot == self.owner_slot)
                .or_else(|| self.members.first())
                .map(|(_, m)| (m.slot, m.name.clone()))
                .unwrap_or((self.owner_slot, "Racer".into()))
        });

        self.owner_slot = winner_slot;
        self.phase = RoomPhase::Lobby;
        self.loading_started_ms = 0;
        self.race_start_server_us = 0;
        self.finish_countdown_end_us = 0;
        self.all_finished_return_us = None;
        self.winner_slot = Some(winner_slot);
        for (_, m) in &mut self.members {
            m.is_owner = m.slot == winner_slot;
            m.ready = m.is_owner;
            m.loaded = false;
            m.finished = false;
            m.finish_time_ms = None;
        }
        self.notice = Some(format!(
            "{winner_name} won! {winner_name} is now room owner"
        ));
    }

    fn snapshot_for(&self, you_slot: u8, server_now_us: u64) -> RoomSnapshot {
        RoomSnapshot {
            room_code: self.code.clone(),
            you_slot,
            owner_slot: self.owner_slot,
            phase: self.phase,
            race_id: self.race_id,
            server_now_ms: (server_now_us / 1000).min(u32::MAX as u64) as u32,
            server_race_start_ms: (self.race_start_server_us / 1000).min(u32::MAX as u64) as u32,
            server_now_us,
            server_race_start_us: self.race_start_server_us,
            finish_countdown_end_us: self.finish_countdown_end_us,
            winner_slot: self.winner_slot,
            settings: self.settings.clone(),
            members: self.members.iter().map(|(_, m)| m.clone()).collect(),
            notice: self.notice.clone(),
        }
    }

    fn first_free_slot(&self) -> Option<u8> {
        (0..MAX_ROOM_SLOTS as u8)
            .find(|&s| !self.members.iter().any(|(_, m)| m.slot == s))
    }

    fn find_member_mut(&mut self, slot: u8) -> Option<&mut RoomMember> {
        self.members.iter_mut().map(|(_, m)| m).find(|m| m.slot == slot)
    }
}

struct RoomHub {
    clients: HashMap<u64, HubClient>,
    loading_leases: HashMap<String, LoadingLease>,
    rooms: HashMap<String, RoomState>,
    start: Instant,
    next_client_id: u64,
    next_room_seq: u32,
}

impl RoomHub {
    fn new() -> Self {
        Self {
            clients: HashMap::new(),
            loading_leases: HashMap::new(),
            rooms: HashMap::new(),
            start: Instant::now(),
            next_client_id: 1,
            next_room_seq: 1,
        }
    }

    fn active_conflict_reason(display_name: &str) -> String {
        format!(
            "Account '{display_name}' is already active in another tab or device. Close the other session first."
        )
    }

    /// Checks whether an existing WS client is genuinely dead (exceeded `WS_DEAD_TIMEOUT_SECS` or
    /// failed a live TCP ping probe after `WS_IDLE_PING_SECS`). Live background tabs answer browser
    /// WebSocket Pings automatically every 5s and are NEVER falsely evicted by a second tab!
    fn probe_existing_ws_dead(&mut self, existing_cid: u64, now: Instant) -> bool {
        let Some(ec) = self.clients.get_mut(&existing_cid) else {
            return true;
        };
        let idle = now.duration_since(ec.last_activity);
        if idle >= Duration::from_secs(WS_DEAD_TIMEOUT_SECS) {
            true
        } else if idle >= Duration::from_secs(WS_IDLE_PING_SECS) {
            ec.conn.send_ping(b"kr").is_err() || ec.conn.flush_tx().is_err()
        } else {
            false
        }
    }

    fn evict_ws_client(&mut self, cid: u64) {
        self.remove_client_from_room(cid);
        if let Some(mut old) = self.clients.remove(&cid) {
            let _ = old.conn.send_close();
            let _ = old.conn.flush_tx();
        }
    }

    fn build_room_list_msg(&self) -> RoomServerMsg {
        let mut rooms: Vec<RoomListing> = self
            .rooms
            .values()
            .map(|r| {
                let owner_name = r
                    .members
                    .iter()
                    .find(|(_, m)| m.is_owner)
                    .or_else(|| r.members.first())
                    .map(|(_, m)| m.name.clone())
                    .unwrap_or_else(|| "Host".into());
                RoomListing {
                    room_code: r.code.clone(),
                    owner_name,
                    track_id: r.settings.track_id.clone(),
                    mode: r.settings.mode.clone(),
                    speed_type: r.settings.speed_type,
                    player_count: r.members.len(),
                    max_players: MAX_ROOM_SLOTS,
                    phase: r.phase,
                }
            })
            .collect();
        rooms.sort_by(|a, b| a.room_code.cmp(&b.room_code));
        RoomServerMsg::RoomList { rooms }
    }

    fn broadcast_room_list_to_lobby(&mut self) {
        let json = self.build_room_list_msg().to_json();
        let targets: Vec<u64> = self
            .clients
            .iter()
            .filter_map(|(&cid, c)| c.room_code.is_none().then_some(cid))
            .collect();
        for cid in targets {
            if let Some(c) = self.clients.get_mut(&cid) {
                let _ = c.conn.send_text(&json);
            }
        }
    }

    fn now_us(&self) -> u64 {
        self.start.elapsed().as_micros().min(i64::MAX as u128) as u64
    }

    fn now_ms(&self) -> u32 {
        (self.now_us() / 1000).min(u32::MAX as u64) as u32
    }

    fn send_server_msg(&mut self, cid: u64, msg: &RoomServerMsg) {
        if let Some(c) = self.clients.get_mut(&cid) {
            let _ = c.conn.send_text(&msg.to_json());
        }
    }

    fn normalize_user_key(name: &str) -> Option<String> {
        let trimmed: String = name.trim().chars().take(16).collect();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_ascii_lowercase())
        }
    }

    fn find_live_user_conflict(&self, exclude_cid: Option<u64>, user_key: &str) -> Option<u64> {
        if user_key.is_empty() {
            return None;
        }
        if let Some((&cid, _)) = self.clients.iter().find(|(cid, c)| {
            Some(**cid) != exclude_cid && c.user_key.as_deref() == Some(user_key)
        }) {
            return Some(cid);
        }
        for room in self.rooms.values() {
            for &(mcid, ref m) in &room.members {
                if Some(mcid) != exclude_cid && m.name.trim().eq_ignore_ascii_case(user_key) {
                    return Some(mcid);
                }
            }
        }
        None
    }

    fn reject_duplicate_ws(conn: &mut WsConn, display_name: &str) {
        let msg = RoomServerMsg::Kicked {
            reason: format!(
                "Account '{display_name}' is already active in another tab or device. Close the other session first."
            ),
        };
        let _ = conn.send_text(&msg.to_json());
        let _ = conn.send_close();
        let _ = conn.flush_tx();
    }

    fn broadcast_room(&mut self, code: &str) {
        let now_us = self.now_us();
        let Some(room) = self.rooms.get(code) else {
            return;
        };
        let targets: Vec<(u64, String)> = room
            .members
            .iter()
            .map(|&(cid, ref m)| {
                let snap = room.snapshot_for(m.slot, now_us);
                (cid, RoomServerMsg::Snapshot(snap).to_json())
            })
            .collect();
        for (cid, json) in targets {
            if let Some(c) = self.clients.get_mut(&cid) {
                let _ = c.conn.send_text(&json);
            }
        }
        self.broadcast_room_list_to_lobby();
    }

    fn remove_client_from_room(&mut self, cid: u64) {
        let Some(old_code) = self.clients.get_mut(&cid).and_then(|c| c.room_code.take()) else {
            return;
        };
        let Some(room) = self.rooms.get_mut(&old_code) else {
            return;
        };
        let mut removed_name = None;
        let mut was_owner = false;
        if let Some(idx) = room.members.iter().position(|(id, _)| *id == cid) {
            let (_, member) = room.members.remove(idx);
            was_owner = member.is_owner;
            removed_name = Some(member.name);
        }
        if room.members.is_empty() {
            self.rooms.remove(&old_code);
            self.broadcast_room_list_to_lobby();
            return;
        }
        if was_owner {
            if let Some((_, next_owner)) = room.members.get_mut(0) {
                next_owner.is_owner = true;
                room.owner_slot = next_owner.slot;
                room.notice = Some(format!("Host migrated to {}", next_owner.name));
            }
        } else if let Some(name) = removed_name {
            room.notice = Some(format!("{name} left the room"));
        }
        let now_us = self.now_us();
        if let Some(room) = self.rooms.get_mut(&old_code) {
            if room.phase == RoomPhase::Loading && room.all_members_loaded() {
                room.phase = RoomPhase::Racing;
                room.race_start_server_us = now_us.saturating_add(SYNC_COUNTDOWN_LEAD_US);
                room.notice = Some(format!(
                    "All {} remaining racer(s) loaded — 3-2-1 GO!",
                    room.members.len()
                ));
            } else if room.phase == RoomPhase::Racing && room.all_members_finished() {
                if room.finish_countdown_end_us == 0 {
                    room.finish_countdown_end_us = now_us.saturating_add(FINISH_ALL_SETTLE_US);
                }
                room.all_finished_return_us = Some(
                    now_us
                        .saturating_add(FINISH_ALL_SETTLE_US)
                        .min(room.finish_countdown_end_us),
                );
                let all_crossed = room
                    .members
                    .iter()
                    .all(|(_, m)| m.finish_time_ms.is_some_and(|t| t < u32::MAX));
                room.notice = Some(if all_crossed {
                    "All remaining racer(s) finished! Returning to room...".into()
                } else {
                    "Race over! Returning to room...".into()
                });
            }
        }
        self.broadcast_room(&old_code);
    }

    fn require_owner<'a>(&'a mut self, cid: u64) -> Option<String> {
        let (code, slot) = match self.clients.get(&cid) {
            Some(c) => (c.room_code.clone()?, c.slot),
            None => return None,
        };
        let is_owner = self
            .rooms
            .get(&code)
            .is_some_and(|r| r.owner_slot == slot);
        if !is_owner {
            self.send_server_msg(
                cid,
                &RoomServerMsg::Error {
                    message: "Only the room owner can modify settings or start the race".into(),
                },
            );
            return None;
        }
        Some(code)
    }

    fn handle_cmd(&mut self, cid: u64, cmd: RoomCmd) {
        match cmd {
            RoomCmd::ListRooms => {
                let msg = self.build_room_list_msg();
                self.send_server_msg(cid, &msg);
            }
            RoomCmd::LeaveRoom => {
                self.remove_client_from_room(cid);
                let msg = self.build_room_list_msg();
                self.send_server_msg(cid, &msg);
            }
            RoomCmd::CreateOrJoin {
                room_code,
                name,
                kart_id,
                kart_folder,
                char_name,
            } => {
                let auth_name = self
                    .clients
                    .get(&cid)
                    .and_then(|c| c.auth_username.clone());
                let clean_name: String = if let Some(uname) = auth_name {
                    uname.trim().chars().take(16).collect()
                } else if name.trim().is_empty() {
                    format!("Racer{}", cid % 100)
                } else {
                    name.trim().chars().take(16).collect()
                };
                if let Some(user_key) = Self::normalize_user_key(&clean_name) {
                    if self.find_live_user_conflict(Some(cid), &user_key).is_some() {
                        self.remove_client_from_room(cid);
                        if let Some(mut dup) = self.clients.remove(&cid) {
                            Self::reject_duplicate_ws(&mut dup.conn, &clean_name);
                        }
                        return;
                    }
                    if let Some(c) = self.clients.get_mut(&cid) {
                        c.user_key = Some(user_key);
                    }
                }
                self.remove_client_from_room(cid);
                let mut code = room_code
                    .as_deref()
                    .map(normalize_room_code)
                    .unwrap_or_default();
                if code.is_empty() {
                    loop {
                        let cand = format!("KR{:04}", 1000 + (self.next_room_seq % 9000));
                        self.next_room_seq += 1;
                        if !self.rooms.contains_key(&cand) {
                            code = cand;
                            break;
                        }
                    }
                }
                let clean_folder = if kart_folder.trim().is_empty() {
                    "cotton7".to_string()
                } else {
                    kart_folder.trim().to_string()
                };
                let clean_char = if char_name.trim().is_empty() {
                    "dao".to_string()
                } else {
                    char_name.trim().to_string()
                };

                let (member_rp, member_license_level, member_unlock_all) = self
                    .clients
                    .get(&cid)
                    .map(|c| (c.auth_rp, c.auth_license_level, c.auth_unlock_all))
                    .unwrap_or((0, 0, false));

                if let Some(room) = self.rooms.get_mut(&code) {
                    if room.phase != RoomPhase::Lobby {
                        self.send_server_msg(
                            cid,
                            &RoomServerMsg::Error {
                                message: format!("Room {code} race already in progress"),
                            },
                        );
                        return;
                    }
                    if !can_enter_speed_channel(
                        member_license_level,
                        member_unlock_all,
                        room.settings.speed_type,
                    ) {
                        let msg = speed_channel_license_error(room.settings.speed_type);
                        self.send_server_msg(cid, &RoomServerMsg::Error { message: msg });
                        return;
                    }
                    let Some(slot) = room.first_free_slot() else {
                        self.send_server_msg(
                            cid,
                            &RoomServerMsg::Error {
                                message: format!("Room {code} is full ({MAX_ROOM_SLOTS}/{MAX_ROOM_SLOTS})"),
                            },
                        );
                        return;
                    };
                    let red_cnt = room.members.iter().filter(|(_, m)| m.team == 0).count();
                    let blue_cnt = room.members.iter().filter(|(_, m)| m.team == 1).count();
                    let balanced_team = if red_cnt <= blue_cnt { 0 } else { 1 };
                    room.members.push((
                        cid,
                        RoomMember {
                            slot,
                            name: clean_name.clone(),
                            rp: member_rp,
                            license_level: member_license_level,
                            team: balanced_team,
                            kart_id,
                            kart_folder: clean_folder,
                            char_name: clean_char,
                            ready: false,
                            loaded: false,
                            is_owner: false,
                            finished: false,
                            finish_time_ms: None,
                        },
                    ));
                    room.notice = Some(format!("{clean_name} joined room {code}"));
                    if let Some(c) = self.clients.get_mut(&cid) {
                        c.room_code = Some(code.clone());
                        c.slot = slot;
                    }
                } else {
                    let member = RoomMember {
                        slot: 0,
                        name: clean_name.clone(),
                        rp: member_rp,
                        license_level: member_license_level,
                        team: 0,
                        kart_id,
                        kart_folder: clean_folder,
                        char_name: clean_char,
                        ready: true,
                        loaded: false,
                        is_owner: true,
                        finished: false,
                        finish_time_ms: None,
                    };
                    let mut initial_settings = RoomSettings::default();
                    initial_settings.speed_type =
                        default_speed_channel_for_license(member_license_level, member_unlock_all);
                    self.rooms.insert(
                        code.clone(),
                        RoomState {
                            code: code.clone(),
                            owner_slot: 0,
                            phase: RoomPhase::Lobby,
                            race_id: 0,
                            loading_started_ms: 0,
                            race_start_server_us: 0,
                            finish_countdown_end_us: 0,
                            all_finished_return_us: None,
                            winner_slot: None,
                            settings: initial_settings,
                            members: vec![(cid, member)],
                            notice: Some(format!("{clean_name} opened room {code}")),
                        },
                    );
                    if let Some(c) = self.clients.get_mut(&cid) {
                        c.room_code = Some(code.clone());
                        c.slot = 0;
                    }
                }
                self.broadcast_room(&code);
            }
            RoomCmd::UpdateMember {
                name,
                kart_id,
                kart_folder,
                char_name,
                ready,
                team,
            } => {
                let Some((code, slot, auth_locked)) = self
                    .clients
                    .get(&cid)
                    .and_then(|c| {
                        c.room_code
                            .clone()
                            .map(|r| (r, c.slot, c.auth_username.is_some()))
                    })
                else {
                    return;
                };
                let mut rename_to: Option<(String, String)> = None;
                if !auth_locked {
                    if let Some(n) = name.as_deref() {
                        let candidate: String = n.trim().chars().take(16).collect();
                        if let Some(key) = Self::normalize_user_key(&candidate) {
                            if self.find_live_user_conflict(Some(cid), &key).is_some() {
                                self.send_server_msg(
                                    cid,
                                    &RoomServerMsg::Error {
                                        message: format!(
                                            "Account '{candidate}' is already active in another session"
                                        ),
                                    },
                                );
                            } else {
                                rename_to = Some((candidate, key));
                            }
                        }
                    }
                }
                if let Some((ref _new_name, ref new_key)) = rename_to {
                    if let Some(c) = self.clients.get_mut(&cid) {
                        c.user_key = Some(new_key.clone());
                    }
                }
                if let Some(room) = self.rooms.get_mut(&code) {
                    if let Some(m) = room.find_member_mut(slot) {
                        if let Some((new_name, _)) = rename_to {
                            m.name = new_name;
                        }
                        if let Some(kid) = kart_id {
                            m.kart_id = kid;
                        }
                        if let Some(kf) = kart_folder.as_deref() {
                            if !kf.trim().is_empty() {
                                m.kart_folder = kf.trim().to_string();
                            }
                        }
                        if let Some(ch) = char_name.as_deref() {
                            if !ch.trim().is_empty() {
                                m.char_name = ch.trim().to_string();
                            }
                        }
                        if let Some(r) = ready {
                            m.ready = if m.is_owner { true } else { r };
                        }
                        if let Some(t) = team {
                            m.team = t.min(1);
                        }
                    }
                    room.notice = None;
                }
                self.broadcast_room(&code);
            }
            RoomCmd::UpdateSettings(mut settings) => {
                let Some(code) = self.require_owner(cid) else {
                    return;
                };
                settings.speed_type = canonical_speed_type(settings.speed_type.min(5));
                settings.ai_count = settings.ai_count.min(7);
                if settings.track_id.trim().is_empty() {
                    settings.track_id = "village_R01".into();
                }
                if settings.mode.trim().is_empty() {
                    settings.mode = "speedindi".into();
                }
                // Enforce Driver License gating for BOTH the room owner and all current guests.
                let (owner_lic, owner_unlock_all) = self
                    .clients
                    .get(&cid)
                    .map(|c| (c.auth_license_level, c.auth_unlock_all))
                    .unwrap_or((0, false));
                if !can_enter_speed_channel(owner_lic, owner_unlock_all, settings.speed_type) {
                    let msg = speed_channel_license_error(settings.speed_type);
                    self.send_server_msg(cid, &RoomServerMsg::Error { message: msg });
                    return;
                }
                let blocked_members: Vec<String> = self
                    .rooms
                    .get(&code)
                    .map(|room| {
                        room.members
                            .iter()
                            .filter_map(|(mcid, m)| {
                                let (mlic, munlock) = self
                                    .clients
                                    .get(mcid)
                                    .map(|c| (c.auth_license_level, c.auth_unlock_all))
                                    .unwrap_or((m.license_level, false));
                                (!can_enter_speed_channel(mlic, munlock, settings.speed_type))
                                    .then(|| m.name.clone())
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if !blocked_members.is_empty() {
                    let req = required_license_name_en(settings.speed_type);
                    let ch = speed_channel_name_en(settings.speed_type);
                    self.send_server_msg(
                        cid,
                        &RoomServerMsg::Error {
                            message: format!(
                                "Cannot switch to {ch} channel: {} require {req} license",
                                blocked_members.join(", ")
                            ),
                        },
                    );
                    return;
                }
                if let Some(room) = self.rooms.get_mut(&code) {
                    let map_or_mode_changed = !room
                        .settings
                        .track_id
                        .eq_ignore_ascii_case(&settings.track_id)
                        || !room.settings.mode.eq_ignore_ascii_case(&settings.mode)
                        || room.settings.speed_type != settings.speed_type;
                    room.settings = settings;
                    if map_or_mode_changed && room.phase == RoomPhase::Lobby {
                        let mut cleared_any = false;
                        for (_, m) in &mut room.members {
                            if !m.is_owner && m.ready {
                                m.ready = false;
                                cleared_any = true;
                            }
                        }
                        room.notice = Some(if cleared_any {
                            "Room owner changed track/mode/channel — press READY to confirm".into()
                        } else {
                            "Room owner updated race settings".into()
                        });
                    } else {
                        room.notice = Some("Room owner updated race settings".into());
                    }
                }
                self.broadcast_room(&code);
            }
            RoomCmd::TransferOwner { target_slot } => {
                let Some(code) = self.require_owner(cid) else {
                    return;
                };
                if let Some(room) = self.rooms.get_mut(&code) {
                    if room.find_member_mut(target_slot).is_none() {
                        self.send_server_msg(
                            cid,
                            &RoomServerMsg::Error {
                                message: format!("Slot {target_slot} not in room"),
                            },
                        );
                        return;
                    }
                    let mut new_host_name = String::new();
                    for (_, m) in &mut room.members {
                        m.is_owner = m.slot == target_slot;
                        if m.is_owner {
                            m.ready = true;
                            new_host_name = m.name.clone();
                        }
                    }
                    room.owner_slot = target_slot;
                    room.notice = Some(format!("Room host transferred to {new_host_name}"));
                }
                self.broadcast_room(&code);
            }
            RoomCmd::KickMember { target_slot } => {
                let Some(code) = self.require_owner(cid) else {
                    return;
                };
                let mut kicked_cid = None;
                if let Some(room) = self.rooms.get_mut(&code) {
                    if target_slot == room.owner_slot {
                        self.send_server_msg(
                            cid,
                            &RoomServerMsg::Error {
                                message: "Room owner cannot kick themselves".into(),
                            },
                        );
                        return;
                    }
                    if let Some(pos) = room.members.iter().position(|(_, m)| m.slot == target_slot) {
                        let (tcid, tm) = room.members.remove(pos);
                        kicked_cid = Some(tcid);
                        room.notice = Some(format!("{} was removed by room owner", tm.name));
                    }
                    if room.phase == RoomPhase::Loading && room.all_members_loaded() {
                        let now_us = self.start.elapsed().as_micros().min(i64::MAX as u128) as u64;
                        room.phase = RoomPhase::Racing;
                        room.race_start_server_us = now_us.saturating_add(SYNC_COUNTDOWN_LEAD_US);
                        room.notice = Some(format!(
                            "All {} remaining racer(s) loaded — 3-2-1 GO!",
                            room.members.len()
                        ));
                    }
                }
                if let Some(tcid) = kicked_cid {
                    if let Some(tc) = self.clients.get_mut(&tcid) {
                        tc.room_code = None;
                    }
                    self.send_server_msg(
                        tcid,
                        &RoomServerMsg::Kicked {
                            reason: "Removed by room owner".into(),
                        },
                    );
                    self.broadcast_room(&code);
                }
            }
            RoomCmd::StartRace => {
                let Some(code) = self.require_owner(cid) else {
                    return;
                };
                if let Some(room) = self.rooms.get(&code) {
                    if room.phase == RoomPhase::Loading
                        || (room.phase == RoomPhase::Racing && room.members.len() > 1)
                    {
                        self.send_server_msg(
                            cid,
                            &RoomServerMsg::Error {
                                message: "A race is already in progress in this room".into(),
                            },
                        );
                        return;
                    }
                    let member_keys: Vec<String> = room
                        .members
                        .iter()
                        .filter_map(|(_, m)| Self::normalize_user_key(&m.name))
                        .collect();
                    let conflict = self.rooms.iter().any(|(other_code, other_room)| {
                        other_code != &code
                            && other_room.members.iter().any(|(_, m)| {
                                Self::normalize_user_key(&m.name)
                                    .is_some_and(|k| member_keys.iter().any(|mk| mk == &k))
                            })
                    });
                    if conflict {
                        self.send_server_msg(
                            cid,
                            &RoomServerMsg::Error {
                                message: "A rider in this room is already active in another room"
                                    .into(),
                            },
                        );
                        return;
                    }
                    let unlicensed: Vec<String> = room
                        .members
                        .iter()
                        .filter_map(|(mcid, m)| {
                            let (mlic, munlock) = self
                                .clients
                                .get(mcid)
                                .map(|c| (c.auth_license_level, c.auth_unlock_all))
                                .unwrap_or((m.license_level, false));
                            (!can_enter_speed_channel(mlic, munlock, room.settings.speed_type))
                                .then(|| m.name.clone())
                        })
                        .collect();
                    if !unlicensed.is_empty() {
                        let req = required_license_name_en(room.settings.speed_type);
                        let ch = speed_channel_name_en(room.settings.speed_type);
                        self.send_server_msg(
                            cid,
                            &RoomServerMsg::Error {
                                message: format!(
                                    "Cannot start {ch} race: {} require {req} license",
                                    unlicensed.join(", ")
                                ),
                            },
                        );
                        return;
                    }
                    let unready: Vec<String> = room
                        .members
                        .iter()
                        .filter(|(_, m)| m.slot != room.owner_slot && !m.ready)
                        .map(|(_, m)| m.name.clone())
                        .collect();
                    if !unready.is_empty() {
                        let total_guests = room.members.len().saturating_sub(1);
                        let ready_guests = total_guests.saturating_sub(unready.len());
                        self.send_server_msg(
                            cid,
                            &RoomServerMsg::Error {
                                message: format!(
                                    "All players must press READY before starting ({ready_guests}/{total_guests} ready; waiting on {})",
                                    unready.join(", ")
                                ),
                            },
                        );
                        return;
                    }
                }
                let now_ms = self.now_ms();
                if let Some(room) = self.rooms.get_mut(&code) {
                    room.phase = RoomPhase::Loading;
                    room.race_id = room.race_id.saturating_add(1);
                    room.loading_started_ms = now_ms;
                    room.race_start_server_us = 0;
                    room.finish_countdown_end_us = 0;
                    room.all_finished_return_us = None;
                    room.winner_slot = None;
                    for (_, m) in &mut room.members {
                        m.loaded = false;
                        m.finished = false;
                        m.finish_time_ms = None;
                    }
                    let total = room.members.len();
                    room.notice = Some(if total <= 1 {
                        "Loading track & audio...".into()
                    } else {
                        format!("Loading track & audio (0/{total} ready)...")
                    });
                }
                self.broadcast_room(&code);
            }
            RoomCmd::ReportLoaded { race_id } => {
                let Some((code, slot)) = self
                    .clients
                    .get(&cid)
                    .and_then(|c| c.room_code.clone().map(|r| (r, c.slot)))
                else {
                    return;
                };
                let now_us = self.now_us();
                let mut changed = false;
                if let Some(room) = self.rooms.get_mut(&code) {
                    if room.phase == RoomPhase::Loading && room.race_id == race_id {
                        if let Some(m) = room.find_member_mut(slot) {
                            if !m.loaded {
                                m.loaded = true;
                                changed = true;
                            }
                        }
                        if changed {
                            let loaded = room.loaded_count();
                            let total = room.members.len();
                            if room.all_members_loaded() {
                                room.phase = RoomPhase::Racing;
                                room.race_start_server_us =
                                    now_us.saturating_add(SYNC_COUNTDOWN_LEAD_US);
                                room.notice = Some(if total <= 1 {
                                    "Race starting!".into()
                                } else {
                                    format!("All {total} racers loaded — 3-2-1 GO!")
                                });
                            } else {
                                room.notice = Some(format!(
                                    "Waiting for all racers to finish loading ({loaded}/{total})..."
                                ));
                            }
                        }
                    }
                }
                if changed {
                    self.broadcast_room(&code);
                }
            }
            RoomCmd::ReportFinished {
                race_id,
                finish_time_ms,
            } => {
                let Some((code, slot)) = self
                    .clients
                    .get(&cid)
                    .and_then(|c| c.room_code.clone().map(|r| (r, c.slot)))
                else {
                    return;
                };
                let now_us = self.now_us();
                let mut changed = false;
                if let Some(room) = self.rooms.get_mut(&code) {
                    if room.phase == RoomPhase::Racing && room.race_id == race_id {
                        let mut finisher_name = String::new();
                        if let Some(m) = room.find_member_mut(slot) {
                            if !m.finished {
                                m.finished = true;
                                m.finish_time_ms = Some(finish_time_ms);
                                finisher_name = m.name.clone();
                                changed = true;
                            }
                        }
                        if changed {
                            if room.finish_countdown_end_us == 0 {
                                room.finish_countdown_end_us =
                                    now_us.saturating_add(FINISH_RETURN_WAIT_US);
                            }
                            let did_finish = finish_time_ms < u32::MAX;
                            if room.all_members_finished() {
                                room.all_finished_return_us = Some(
                                    now_us
                                        .saturating_add(FINISH_ALL_SETTLE_US)
                                        .min(room.finish_countdown_end_us),
                                );
                                let all_crossed = room
                                    .members
                                    .iter()
                                    .all(|(_, m)| m.finish_time_ms.is_some_and(|t| t < u32::MAX));
                                room.notice = Some(if all_crossed {
                                    format!(
                                        "All {} racer(s) finished! Returning to room...",
                                        room.members.len()
                                    )
                                } else {
                                    "Race over! Returning to room...".into()
                                });
                            } else if did_finish {
                                room.notice = Some(format!(
                                    "{finisher_name} finished! Waiting 10s for remaining racers..."
                                ));
                            } else {
                                room.notice = Some(format!(
                                    "{finisher_name} retired! Waiting for remaining racers..."
                                ));
                            }
                        }
                    }
                }
                if changed {
                    self.broadcast_room(&code);
                }
            }
            RoomCmd::ReturnToLobby => {
                let Some(code) = self.require_owner(cid) else {
                    return;
                };
                if let Some(room) = self.rooms.get_mut(&code) {
                    room.phase = RoomPhase::Lobby;
                    room.loading_started_ms = 0;
                    room.race_start_server_us = 0;
                    room.finish_countdown_end_us = 0;
                    room.all_finished_return_us = None;
                    for (_, m) in &mut room.members {
                        m.ready = m.is_owner;
                        m.loaded = false;
                        m.finished = false;
                        m.finish_time_ms = None;
                    }
                    room.notice = Some("Returned to room lobby".into());
                }
                self.broadcast_room(&code);
            }
            RoomCmd::Chat { text } => {
                let clean: String = text
                    .trim()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(64)
                    .collect();
                if clean.is_empty() {
                    return;
                }
                let Some((code, slot)) = self
                    .clients
                    .get(&cid)
                    .and_then(|c| c.room_code.clone().map(|r| (r, c.slot)))
                else {
                    return;
                };
                let (targets, sender_name) = if let Some(room) = self.rooms.get(&code) {
                    let name = room
                        .members
                        .iter()
                        .find(|(mcid, _)| *mcid == cid)
                        .map(|(_, m)| m.name.clone())
                        .unwrap_or_else(|| "Racer".to_string());
                    let cids: Vec<u64> = room.members.iter().map(|(mcid, _)| *mcid).collect();
                    (cids, name)
                } else {
                    return;
                };
                let msg = RoomServerMsg::Chat {
                    slot,
                    name: sender_name,
                    text: clean,
                };
                let json = msg.to_json();
                for tcid in targets {
                    if let Some(tc) = self.clients.get_mut(&tcid) {
                        let _ = tc.conn.send_text(&json);
                        let _ = tc.conn.flush_tx();
                    }
                }
            }
        }
    }

    fn handle_binary(&mut self, cid: u64, data: &[u8]) {
        if let Some(pkt) = NetPacket::decode_datagram(data) {
            match pkt {
                NetPacket::TimeSyncUsReq(req) => {
                    let resp = UdpTimeSyncUsResp {
                        client_send_us: req.client_send_us,
                        server_time_us: self.now_us(),
                    }
                    .encode();
                    let frame = pack_relay_frame(SERVER_SENDER_SLOT, &resp);
                    if let Some(c) = self.clients.get_mut(&cid) {
                        let _ = c.conn.send_binary(&frame);
                    }
                    return;
                }
                NetPacket::TimeSyncReq(req) => {
                    let resp = UdpTimeSyncResp {
                        client_send_ms: req.client_send_ms,
                        server_time_ms: self.now_ms(),
                    }
                    .encode();
                    let frame = pack_relay_frame(SERVER_SENDER_SLOT, &resp);
                    if let Some(c) = self.clients.get_mut(&cid) {
                        let _ = c.conn.send_binary(&frame);
                    }
                    return;
                }
                _ => {}
            }
        }

        let Some((code, sender_slot)) = self
            .clients
            .get(&cid)
            .and_then(|c| c.room_code.clone().map(|r| (r, c.slot)))
        else {
            return;
        };
        let Some(room) = self.rooms.get(&code) else {
            return;
        };
        let peer_cids: Vec<u64> = room
            .members
            .iter()
            .filter_map(|&(mcid, _)| (mcid != cid).then_some(mcid))
            .collect();
        let frame = pack_relay_frame(sender_slot, data);
        for peer_cid in peer_cids {
            if let Some(peer) = self.clients.get_mut(&peer_cid) {
                let _ = peer.conn.send_binary(&frame);
            }
        }
    }

    fn step(&mut self, new_rx: &Receiver<HubEvent>) -> bool {
        let mut active = false;
        let now = Instant::now();

        // 1) Poll all existing WebSocket clients FIRST and reap any closed/timed-out sockets so
        //    a fast browser page reload immediately frees the user's single active session slot!
        let client_ids: Vec<u64> = self.clients.keys().copied().collect();
        let mut inbox = Vec::new();
        let mut cmds: Vec<(u64, RoomCmd)> = Vec::new();
        let mut bins: Vec<(u64, Vec<u8>)> = Vec::new();
        let mut dead: Vec<u64> = Vec::new();

        for &cid in &client_ids {
            let Some(c) = self.clients.get_mut(&cid) else {
                continue;
            };
            inbox.clear();
            match c.conn.try_read_messages(&mut inbox) {
                Ok(closed) => {
                    if !inbox.is_empty() {
                        c.last_activity = now;
                        active = true;
                    }
                    for msg in inbox.drain(..) {
                        match msg {
                            WsMessage::Text(txt) => match RoomCmd::from_json(&txt) {
                                Some(cmd) => cmds.push((cid, cmd)),
                                None => {
                                    let _ = c.conn.send_text(
                                        &RoomServerMsg::Error {
                                            message: "Invalid room command JSON".into(),
                                        }
                                        .to_json(),
                                    );
                                }
                            },
                            WsMessage::Binary(bin) => bins.push((cid, bin)),
                            WsMessage::Ping(p) => {
                                let _ = c.conn.send_pong(&p);
                            }
                            WsMessage::Pong(_) => {}
                            WsMessage::Close => {
                                dead.push(cid);
                                break;
                            }
                        }
                    }
                    if closed && !dead.contains(&cid) {
                        dead.push(cid);
                    }
                    if !dead.contains(&cid) {
                        if let Err(err) = c.conn.flush_tx() {
                            if !is_benign_disconnect(&err) {
                                dead.push(cid);
                            }
                        }
                    }
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => {
                    if let Err(werr) = c.conn.flush_tx() {
                        if !is_benign_disconnect(&werr) {
                            dead.push(cid);
                        }
                    }
                }
                Err(_) => dead.push(cid),
            }
            if !dead.contains(&cid) {
                let idle = now.duration_since(c.last_activity);
                if idle >= Duration::from_secs(WS_DEAD_TIMEOUT_SECS) {
                    dead.push(cid);
                } else if idle >= Duration::from_secs(WS_IDLE_PING_SECS)
                    && now.duration_since(c.last_ping_sent) >= Duration::from_secs(WS_IDLE_PING_SECS)
                {
                    c.last_ping_sent = now;
                    if let Err(perr) = c.conn.send_ping(b"kr") {
                        if !is_benign_disconnect(&perr) {
                            dead.push(cid);
                        }
                    }
                }
            }
        }

        for (cid, cmd) in cmds {
            if !dead.contains(&cid) && self.clients.contains_key(&cid) {
                self.handle_cmd(cid, cmd);
            }
        }
        for (cid, bin) in bins {
            if !dead.contains(&cid) && self.clients.contains_key(&cid) {
                self.handle_binary(cid, &bin);
            }
        }
        for cid in dead {
            self.remove_client_from_room(cid);
            self.clients.remove(&cid);
            active = true;
        }
        // Reap expired loading-page leases so a crashed/killed loading tab never leaves a ghost lock.
        let before_leases = self.loading_leases.len();
        self.loading_leases.retain(|_, lease| now < lease.expires_at);
        if self.loading_leases.len() != before_leases {
            active = true;
        }

        // 2) Drain hub control events (`ReleaseSession`, `UpdateUserRp`), login/loading session
        //    claims (`AcquireSession`), and newly upgraded WS sessions (`Incoming`).
        //    Process `ReleaseSession` & `UpdateUserRp` first so a rapid tab reload (`sendBeacon`
        //    `/api/ws/bye?claim=...`) frees the old tab's lease/WS cleanly before the reloaded tab
        //    acquires its fresh claim!
        enum PendingSessionOp {
            Acquire {
                user_key: String,
                display_name: String,
                claim_id: Option<String>,
                reply: Sender<Result<(), String>>,
            },
            Incoming(IncomingWs),
        }
        let mut pending_ops: Vec<PendingSessionOp> = Vec::new();
        while let Ok(ev) = new_rx.try_recv() {
            match ev {
                HubEvent::Incoming(inc) => pending_ops.push(PendingSessionOp::Incoming(inc)),
                HubEvent::AcquireSession {
                    user_key,
                    display_name,
                    claim_id,
                    reply,
                } => pending_ops.push(PendingSessionOp::Acquire {
                    user_key,
                    display_name,
                    claim_id,
                    reply,
                }),
                HubEvent::ReleaseSession { user_key, claim_id } => {
                    // Release matching loading lease (or all leases for user on explicit Sign Out).
                    let should_drop_lease = self.loading_leases.get(&user_key).is_some_and(|l| {
                        claim_id.is_none() || claim_id.as_deref() == Some(l.claim_id.as_str())
                    });
                    if should_drop_lease {
                        self.loading_leases.remove(&user_key);
                        active = true;
                    }
                    // Release matching live WebSocket (only matching `claim_id` when specified,
                    // so closing a blocked 2nd tab NEVER disconnects a live 1st tab!).
                    let matching: Vec<u64> = self
                        .clients
                        .iter()
                        .filter_map(|(&cid, c)| {
                            let same_user = c.user_key.as_deref() == Some(user_key.as_str());
                            let claim_ok = match claim_id.as_deref() {
                                None => true,
                                Some(req_cid) => c.claim_id.as_deref() == Some(req_cid),
                            };
                            (same_user && claim_ok).then_some(cid)
                        })
                        .collect();
                    for cid in matching {
                        self.evict_ws_client(cid);
                        active = true;
                    }
                }
                HubEvent::UpdateUserProgress {
                    user_key,
                    rp,
                    license_level,
                    unlock_all,
                } => {
                    let mut touched_rooms: Vec<String> = Vec::new();
                    for c in self.clients.values_mut() {
                        if c.user_key.as_deref() == Some(user_key.as_str()) {
                            c.auth_rp = rp;
                            if let Some(lvl) = license_level {
                                c.auth_license_level = lvl;
                            }
                            if let Some(ua) = unlock_all {
                                c.auth_unlock_all = ua;
                            }
                            if let Some(ref code) = c.room_code {
                                if let Some(room) = self.rooms.get_mut(code) {
                                    if let Some(m) = room.find_member_mut(c.slot) {
                                        let mut changed = false;
                                        if m.rp != rp {
                                            m.rp = rp;
                                            changed = true;
                                        }
                                        if let Some(lvl) = license_level {
                                            if m.license_level != lvl {
                                                m.license_level = lvl;
                                                changed = true;
                                            }
                                        }
                                        if changed && !touched_rooms.iter().any(|x| x == code) {
                                            touched_rooms.push(code.clone());
                                        }
                                    }
                                }
                            }
                        }
                    }
                    for code in touched_rooms {
                        self.broadcast_room(&code);
                        active = true;
                    }
                }
            }
        }

        // 3) Serialize all `AcquireSession` (login / loading-page claims) and `Incoming` WS
        //    upgrades atomically in exact FIFO arrival order!
        for op in pending_ops {
            match op {
                PendingSessionOp::Acquire {
                    user_key,
                    display_name,
                    claim_id,
                    reply,
                } => {
                    let mut blocked: Option<String> = None;
                    if let Some(existing_cid) = self.find_live_user_conflict(None, &user_key) {
                        let same_claim = claim_id.is_some()
                            && self
                                .clients
                                .get(&existing_cid)
                                .and_then(|c| c.claim_id.as_deref())
                                == claim_id.as_deref();
                        if !same_claim {
                            if self.probe_existing_ws_dead(existing_cid, now) {
                                self.evict_ws_client(existing_cid);
                            } else {
                                blocked = Some(Self::active_conflict_reason(&display_name));
                            }
                        }
                    }
                    if blocked.is_none() {
                        if let Some(lease) = self.loading_leases.get(&user_key) {
                            if now < lease.expires_at
                                && claim_id.as_deref() != Some(lease.claim_id.as_str())
                            {
                                blocked = Some(Self::active_conflict_reason(&display_name));
                            }
                        }
                    }
                    if let Some(reason) = blocked {
                        let _ = reply.send(Err(reason));
                    } else {
                        if let Some(cid) = claim_id {
                            self.loading_leases.insert(
                                user_key,
                                LoadingLease {
                                    claim_id: cid,
                                    expires_at: now + Duration::from_secs(LOADING_LEASE_TTL_SECS),
                                },
                            );
                        }
                        let _ = reply.send(Ok(()));
                    }
                    active = true;
                }
                PendingSessionOp::Incoming(mut incoming) => {
                    let user_key = incoming
                        .auth_username
                        .as_deref()
                        .and_then(Self::normalize_user_key);
                    if let (Some(uname), Some(key)) =
                        (incoming.auth_username.as_deref(), user_key.as_deref())
                    {
                        if let Some(existing_cid) = self.find_live_user_conflict(None, key) {
                            let same_claim = incoming.claim_id.is_some()
                                && self
                                    .clients
                                    .get(&existing_cid)
                                    .and_then(|c| c.claim_id.as_deref())
                                    == incoming.claim_id.as_deref();
                            if same_claim || self.probe_existing_ws_dead(existing_cid, now) {
                                self.evict_ws_client(existing_cid);
                            } else {
                                Self::reject_duplicate_ws(&mut incoming.conn, uname);
                                active = true;
                                continue;
                            }
                        }
                        if let Some(lease) = self.loading_leases.get(key) {
                            if now < lease.expires_at
                                && incoming.claim_id.as_deref() != Some(lease.claim_id.as_str())
                            {
                                Self::reject_duplicate_ws(&mut incoming.conn, uname);
                                active = true;
                                continue;
                            }
                        }
                        // Seamlessly promote any matching loading lease into this live WS session!
                        self.loading_leases.remove(key);
                    }
                    let id = self.next_client_id;
                    self.next_client_id += 1;
                    self.clients.insert(
                        id,
                        HubClient {
                            conn: incoming.conn,
                            auth_username: incoming.auth_username,
                            auth_rp: incoming.auth_rp,
                            auth_license_level: incoming.auth_license_level,
                            auth_unlock_all: incoming.auth_unlock_all,
                            claim_id: incoming.claim_id,
                            user_key,
                            room_code: None,
                            slot: 0,
                            last_activity: now,
                            last_ping_sent: now,
                        },
                    );
                    active = true;
                }
            }
        }

        // Enforce load-barrier timeout AND closed-loop 10-second post-finish return-to-room timer!
        let now_us = self.now_us();
        let now_ms = (now_us / 1000).min(u32::MAX as u64) as u32;
        let mut broadcast_rooms: Vec<String> = Vec::new();
        for (code, room) in &mut self.rooms {
            if room.phase == RoomPhase::Loading
                && now_ms.saturating_sub(room.loading_started_ms) >= LOAD_BARRIER_TIMEOUT_MS
            {
                room.phase = RoomPhase::Racing;
                room.race_start_server_us = now_us.saturating_add(SYNC_COUNTDOWN_LEAD_US);
                room.notice = Some("Load sync timeout — starting race!".into());
                broadcast_rooms.push(code.clone());
            } else if room.phase == RoomPhase::Racing
                && room.finish_countdown_end_us > 0
                && (now_us >= room.finish_countdown_end_us
                    || room.all_finished_return_us.is_some_and(|t| now_us >= t))
            {
                room.finalize_race_to_lobby();
                broadcast_rooms.push(code.clone());
            }
        }
        for code in broadcast_rooms {
            self.broadcast_room(&code);
            active = true;
        }

        active
    }

    fn needs_high_precision_poll(&self) -> bool {
        let now_us = self.now_us();
        self.rooms.values().any(|r| {
            r.phase == RoomPhase::Loading
                || (r.phase == RoomPhase::Racing
                    && r.race_start_server_us > 0
                    && now_us <= r.race_start_server_us.saturating_add(2_000_000))
        })
    }
}

/// Starts the dedicated single-threaded WebSocket room & packet relay coordinator.
fn spawn_room_hub() -> Sender<HubEvent> {
    let (tx, rx) = mpsc::channel::<HubEvent>();
    std::thread::Builder::new()
        .name("kr-room-hub".into())
        .spawn(move || {
            let mut hub = RoomHub::new();
            loop {
                if !hub.step(&rx) {
                    let sleep_us = if hub.needs_high_precision_poll() {
                        80
                    } else {
                        250
                    };
                    std::thread::sleep(Duration::from_micros(sleep_us));
                }
            }
        })
        .expect("spawn kr-room-hub");
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_roots() -> (PathBuf, PathBuf, PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("kr_web_srv_test_{nanos}"));
        let web = base.join("web");
        let pkg = web.join("pkg");
        let data = base.join("data");
        fs::create_dir_all(&pkg).unwrap();
        fs::create_dir_all(&data).unwrap();
        fs::write(web.join("index.html"), "<html>ok</html>").unwrap();
        fs::write(pkg.join("kr_web.js"), "export default {};").unwrap();
        fs::write(pkg.join("kr_web_bg.wasm"), b"\0asm\x01\0\0\0").unwrap();
        fs::write(data.join("aaa.pk"), b"0123456789ABCDEF").unwrap();
        (base, web, data)
    }

    fn raw_http_request(addr: SocketAddr, req: &str) -> Vec<u8> {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        s.flush().unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        out
    }

    #[test]
    fn serves_web_wasm_data_ranges_and_blocks_traversal() {
        let (base, web, data) = make_temp_roots();
        let cfg = WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            web_dir: Some(web.clone()),
            data_dir: data.clone(),
            db_path: None,
            unlock_all: false,
            extra_ports: Vec::new(),
        };
        let (listener, addr, web_root, data_root) = bind_server(&cfg).unwrap();
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: None,
            vault: None,
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        std::thread::spawn(move || serve_listener(listener, roots, store));

        // 1) Root `/` -> index.html + COOP/COEP
        let root_resp = String::from_utf8(raw_http_request(
            addr,
            "GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        ))
        .unwrap();
        assert!(root_resp.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(root_resp.contains("Content-Type: text/html; charset=utf-8\r\n"));
        assert!(root_resp.contains("Cross-Origin-Opener-Policy: same-origin\r\n"));
        assert!(root_resp.contains("Cross-Origin-Embedder-Policy: credentialless\r\n"));
        assert!(root_resp.ends_with("<html>ok</html>"));

        // 2) `.wasm` MIME type
        let wasm_resp = raw_http_request(
            addr,
            "GET /pkg/kr_web_bg.wasm?v=123 HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        );
        let wasm_text = String::from_utf8_lossy(&wasm_resp);
        assert!(wasm_text.contains("Content-Type: application/wasm\r\n"));
        assert!(wasm_resp.ends_with(b"\0asm\x01\0\0\0"));

        // 3) `/data/*` byte-range request
        let range_resp = String::from_utf8(raw_http_request(
            addr,
            "GET /data/aaa.pk HTTP/1.1\r\nHost: localhost\r\nRange: bytes=4-9\r\nConnection: close\r\n\r\n",
        ))
        .unwrap();
        assert!(range_resp.starts_with("HTTP/1.1 206 Partial Content\r\n"));
        assert!(range_resp.contains("Content-Range: bytes 4-9/16\r\n"));
        assert!(range_resp.ends_with("456789"));

        // 4) Traversal blocked
        let trav_resp = String::from_utf8(raw_http_request(
            addr,
            "GET /data/%2e%2e/web/index.html HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        ))
        .unwrap();
        assert!(trav_resp.starts_with("HTTP/1.1 404 Not Found\r\n"));

        // 5) HEAD returns empty body
        let head_resp = String::from_utf8(raw_http_request(
            addr,
            "HEAD /pkg/kr_web.js HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        ))
        .unwrap();
        assert!(head_resp.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(head_resp.ends_with("\r\n\r\n"));

        let _ = fs::remove_dir_all(base);
    }

    fn recv_next_ws(conn: &mut WsConn, timeout: Duration) -> WsMessage {
        let start = Instant::now();
        let mut out = Vec::new();
        loop {
            out.clear();
            let closed = conn.try_read_messages(&mut out).unwrap();
            if !out.is_empty() {
                return out.remove(0);
            }
            assert!(!closed, "WS closed before expected message arrived");
            assert!(
                start.elapsed() < timeout,
                "timed out waiting for WS message"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn recv_snapshot(conn: &mut WsConn) -> RoomSnapshot {
        loop {
            if let WsMessage::Text(txt) = recv_next_ws(conn, Duration::from_secs(3)) {
                if let Some(RoomServerMsg::Snapshot(snap)) = RoomServerMsg::from_json(&txt) {
                    return snap;
                }
            }
        }
    }

    #[test]
    fn websocket_room_owner_authority_host_migration_and_packet_relay() {
        let (base, web, data) = make_temp_roots();
        let cfg = WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            web_dir: Some(web),
            data_dir: data,
            db_path: None,
            unlock_all: false,
            extra_ports: Vec::new(),
        };
        let (listener, addr, web_root, data_root) = bind_server(&cfg).unwrap();
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: None,
            vault: None,
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        std::thread::spawn(move || serve_listener(listener, roots, store));

        let ws_url = format!("ws://{addr}/ws");
        let mut host = WsConn::connect(&ws_url).unwrap();
        let mut guest = WsConn::connect(&ws_url).unwrap();

        host.send_text(
            &RoomCmd::CreateOrJoin {
                room_code: Some("ROOM99".into()),
                name: "HostPlayer".into(),
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
            }
            .to_json(),
        )
        .unwrap();
        let h_snap0 = recv_snapshot(&mut host);
        assert_eq!(h_snap0.room_code, "ROOM99");
        assert_eq!(h_snap0.you_slot, 0);
        assert_eq!(h_snap0.owner_slot, 0);
        assert_eq!(h_snap0.members.len(), 1);

        guest
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("room99".into()),
                    name: "GuestPeer".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                }
                .to_json(),
            )
            .unwrap();
        let g_snap1 = recv_snapshot(&mut guest);
        assert_eq!(g_snap1.you_slot, 1);
        assert_eq!(g_snap1.owner_slot, 0);
        assert_eq!(g_snap1.members.len(), 2);
        let h_snap1 = recv_snapshot(&mut host);
        assert_eq!(h_snap1.members.len(), 2);

        // Non-owner guest cannot change settings!
        guest
            .send_text(
                &RoomCmd::UpdateSettings(RoomSettings {
                    track_id: "ice_R01".into(),
                    mode: "itemindi".into(),
                    speed_type: 5,
                    ai_count: 5,
                })
                .to_json(),
            )
            .unwrap();
        match recv_next_ws(&mut guest, Duration::from_secs(2)) {
            WsMessage::Text(txt) => match RoomServerMsg::from_json(&txt).unwrap() {
                RoomServerMsg::Error { .. } => {}
                other => panic!("expected owner error, got {other:?}"),
            },
            other => panic!("expected text error, got {other:?}"),
        }

        // Owner updates settings & starts race -> both receive updated track + Racing phase.
        host.send_text(
            &RoomCmd::UpdateSettings(RoomSettings {
                track_id: "castle_I01".into(),
                mode: "speedindi".into(),
                speed_type: SPEED_CHANNEL_ROOKIE,
                ai_count: 2,
            })
            .to_json(),
        )
        .unwrap();
        let _ = recv_snapshot(&mut host);
        let g_snap2 = recv_snapshot(&mut guest);
        assert_eq!(g_snap2.settings.track_id, "castle_I01");
        assert_eq!(g_snap2.settings.ai_count, 2);

        // Starting BEFORE guest presses READY MUST be rejected by server!
        host.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        match recv_next_ws(&mut host, Duration::from_secs(2)) {
            WsMessage::Text(txt) => match RoomServerMsg::from_json(&txt).unwrap() {
                RoomServerMsg::Error { message } => {
                    assert!(
                        message.to_ascii_uppercase().contains("READY"),
                        "expected ready-gate error, got {message}"
                    );
                }
                other => panic!("expected ready-gate error, got {other:?}"),
            },
            other => panic!("expected text error, got {other:?}"),
        }

        // Guest presses READY -> now owner can start race!
        guest
            .send_text(
                &RoomCmd::UpdateMember {
                    name: None,
                    kart_id: None,
                    kart_folder: None,
                    char_name: None,
                    ready: Some(true),
                    team: None,
                }
                .to_json(),
            )
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let g_rdy = recv_snapshot(&mut guest);
        assert!(g_rdy.members.iter().all(|m| m.ready));

        host.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        let h_load = recv_snapshot(&mut host);
        let g_load = recv_snapshot(&mut guest);
        assert_eq!(h_load.phase, RoomPhase::Loading);
        assert_eq!(g_load.phase, RoomPhase::Loading);
        assert_eq!(h_load.server_race_start_ms, 0);
        assert!(h_load.members.iter().all(|m| !m.loaded));

        // Fast host reports loaded first -> room MUST stay in Loading barrier waiting for guest!
        host.send_text(&RoomCmd::ReportLoaded { race_id: h_load.race_id }.to_json())
            .unwrap();
        let h_wait = recv_snapshot(&mut host);
        let g_wait = recv_snapshot(&mut guest);
        assert_eq!(h_wait.phase, RoomPhase::Loading);
        assert_eq!(g_wait.phase, RoomPhase::Loading);
        assert_eq!(h_wait.server_race_start_ms, 0);
        assert!(h_wait.members.iter().find(|m| m.slot == 0).unwrap().loaded);
        assert!(!h_wait.members.iter().find(|m| m.slot == 1).unwrap().loaded);

        // Slow guest reports loaded -> server releases BOTH simultaneously into Racing with
        // an identical synchronized future `server_race_start_us`!
        guest
            .send_text(&RoomCmd::ReportLoaded { race_id: g_load.race_id }.to_json())
            .unwrap();
        let h_start = recv_snapshot(&mut host);
        let g_start = recv_snapshot(&mut guest);
        assert_eq!(h_start.phase, RoomPhase::Racing);
        assert_eq!(g_start.phase, RoomPhase::Racing);
        assert_eq!(h_start.server_race_start_ms, g_start.server_race_start_ms);
        assert_eq!(h_start.server_race_start_us, g_start.server_race_start_us);
        assert!(h_start.server_race_start_us >= h_start.server_now_us + 3_000_000);
        assert!(h_start.members.iter().all(|m| m.loaded));

        // Verify microsecond TimeSyncUsReq/Resp aligns two clients with independent clock origins
        // to sub-millisecond precision on the exact same `server_race_start_us` epoch!
        let epoch = Instant::now();
        let host_bias_us: u64 = 12_345_678;
        let guest_bias_us: u64 = 98_765_432;
        let mut host_clk = kr_net::sync::ClockSync::default();
        let mut guest_clk = kr_net::sync::ClockSync::default();
        for _ in 0..8 {
            let h_send = epoch.elapsed().as_micros() as u64 + host_bias_us;
            host.send_binary(&kr_net::packets::UdpTimeSyncUsReq { client_send_us: h_send }.encode())
                .unwrap();
            if let WsMessage::Binary(frame) = recv_next_ws(&mut host, Duration::from_secs(2)) {
                let (slot, payload) = kr_net::room::unpack_relay_frame(&frame).unwrap();
                assert_eq!(slot, SERVER_SENDER_SLOT);
                let h_recv = epoch.elapsed().as_micros() as u64 + host_bias_us;
                match NetPacket::decode_datagram(payload).unwrap() {
                    NetPacket::TimeSyncUsResp(r) => {
                        assert_eq!(r.client_send_us, h_send);
                        host_clk.record_reply_us(r.client_send_us, r.server_time_us, h_recv);
                    }
                    other => panic!("expected TimeSyncUsResp, got {other:?}"),
                }
            }
            let g_send = epoch.elapsed().as_micros() as u64 + guest_bias_us;
            guest
                .send_binary(&kr_net::packets::UdpTimeSyncUsReq { client_send_us: g_send }.encode())
                .unwrap();
            if let WsMessage::Binary(frame) = recv_next_ws(&mut guest, Duration::from_secs(2)) {
                let (slot, payload) = kr_net::room::unpack_relay_frame(&frame).unwrap();
                assert_eq!(slot, SERVER_SENDER_SLOT);
                let g_recv = epoch.elapsed().as_micros() as u64 + guest_bias_us;
                match NetPacket::decode_datagram(payload).unwrap() {
                    NetPacket::TimeSyncUsResp(r) => {
                        assert_eq!(r.client_send_us, g_send);
                        guest_clk.record_reply_us(r.client_send_us, r.server_time_us, g_recv);
                    }
                    other => panic!("expected TimeSyncUsResp, got {other:?}"),
                }
            }
        }
        assert!(host_clk.is_calibrated() && guest_clk.is_calibrated());
        let host_go_wall_us = host_clk.server_to_local_us(h_start.server_race_start_us) - host_bias_us as i64;
        let guest_go_wall_us = guest_clk.server_to_local_us(g_start.server_race_start_us) - guest_bias_us as i64;
        let wall_diff_us = (host_go_wall_us - guest_go_wall_us).abs();
        assert!(
            wall_diff_us < 1_000,
            "expected sub-1ms countdown epoch agreement between Host and Guest, got {wall_diff_us} us"
        );

        // Legacy millisecond TimeSyncReq -> SERVER_SENDER_SLOT TimeSyncResp.
        let ts_req = kr_net::packets::UdpTimeSyncReq {
            client_send_ms: 4242,
        }
        .encode();
        guest.send_binary(&ts_req).unwrap();
        if let WsMessage::Binary(frame) = recv_next_ws(&mut guest, Duration::from_secs(2)) {
            let (slot, payload) = kr_net::room::unpack_relay_frame(&frame).unwrap();
            assert_eq!(slot, SERVER_SENDER_SLOT);
            match NetPacket::decode_datagram(payload).unwrap() {
                NetPacket::TimeSyncResp(r) => assert_eq!(r.client_send_ms, 4242),
                other => panic!("expected TimeSyncResp, got {other:?}"),
            }
        } else {
            panic!("expected binary time sync frame");
        }

        // Host binary GameKartPacket relays cleanly to Guest tagged with host slot 0.
        let mut pkt = kr_net::GameKartPacket::default();
        pkt.pos = glam::Vec3::new(11.5, -22.25, 0.5);
        pkt.sim_time_ms = 777;
        host.send_binary(&pkt.encode()).unwrap();
        if let WsMessage::Binary(frame) = recv_next_ws(&mut guest, Duration::from_secs(2)) {
            let (slot, payload) = kr_net::room::unpack_relay_frame(&frame).unwrap();
            assert_eq!(slot, 0);
            match NetPacket::decode_datagram(payload).unwrap() {
                NetPacket::Kart(decoded) => {
                    assert_eq!(decoded.sim_time_ms, 777);
                    assert_eq!(decoded.pos, pkt.pos);
                }
                other => panic!("expected NetPacket::Kart, got {other:?}"),
            }
        } else {
            panic!("expected binary GameKart relay frame");
        }

        // Return to lobby, start race #2, Guest loads, then Host drops while still loading:
        // ownership migrates to Guest AND the load barrier unblocks immediately into Racing!
        host.send_text(&RoomCmd::ReturnToLobby.to_json()).unwrap();
        let _ = recv_snapshot(&mut host);
        let g_lobby = recv_snapshot(&mut guest);
        assert_eq!(g_lobby.phase, RoomPhase::Lobby);

        // Starting BEFORE guest presses READY MUST be rejected by server!
        host.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        match recv_next_ws(&mut host, Duration::from_secs(2)) {
            WsMessage::Text(txt) => match RoomServerMsg::from_json(&txt).unwrap() {
                RoomServerMsg::Error { message } => {
                    assert!(
                        message.to_ascii_uppercase().contains("READY"),
                        "expected ready-gate error, got {message}"
                    );
                }
                other => panic!("expected ready-gate error, got {other:?}"),
            },
            other => panic!("expected text error, got {other:?}"),
        }

        // Guest presses READY -> now owner can start race!
        guest
            .send_text(
                &RoomCmd::UpdateMember {
                    name: None,
                    kart_id: None,
                    kart_folder: None,
                    char_name: None,
                    ready: Some(true),
                    team: None,
                }
                .to_json(),
            )
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let g_rdy = recv_snapshot(&mut guest);
        assert!(g_rdy.members.iter().all(|m| m.ready));

        host.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        let h_load2 = recv_snapshot(&mut host);
        let g_load2 = recv_snapshot(&mut guest);
        assert_eq!(h_load2.phase, RoomPhase::Loading);
        assert_eq!(g_load2.phase, RoomPhase::Loading);

        guest
            .send_text(&RoomCmd::ReportLoaded { race_id: g_load2.race_id }.to_json())
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let g_wait2 = recv_snapshot(&mut guest);
        assert_eq!(g_wait2.phase, RoomPhase::Loading);

        // Disconnecting unloaded Host migrates ownership to Guest AND releases the load barrier!
        drop(host);
        let g_migrated = recv_snapshot(&mut guest);
        assert_eq!(g_migrated.owner_slot, 1);
        assert_eq!(g_migrated.members.len(), 1);
        assert!(g_migrated.members[0].is_owner);
        assert_eq!(g_migrated.phase, RoomPhase::Racing);
        assert!(g_migrated.server_race_start_ms > g_migrated.server_now_ms);

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn http_control_plane_auth_shop_runs_and_ghost_api() {
        let (base, web, data) = make_temp_roots();
        let cfg = WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            web_dir: Some(web),
            data_dir: data,
            db_path: None,
            unlock_all: false,
            extra_ports: Vec::new(),
        };
        let (listener, addr, web_root, data_root) = bind_server(&cfg).unwrap();
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: None,
            vault: None,
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        std::thread::spawn(move || serve_listener(listener, roots, store));

        // 1) POST /api/auth/login (frictionless passwordless username)
        let login_body = r#"{"username":"SpeedKing"}"#;
        let login_resp = String::from_utf8(raw_http_request(
            addr,
            &format!(
                "POST /api/auth/login HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{login_body}",
                login_body.len()
            ),
        ))
        .unwrap();
        assert!(login_resp.starts_with("HTTP/1.1 200 OK\r\n"), "{login_resp}");
        let login_json = login_resp.split("\r\n\r\n").nth(1).unwrap();
        let token = json_str(login_json, "token").expect("session token");
        assert!(login_json.contains("\"lucci\":0"));
        assert!(login_json.contains("\"rp\":0"));

        // 2) POST /api/runs: unlicensed player is REJECTED for L2 (speedType=3) with 403 Forbidden,
        //    and SUCCEEDS for S1 Rookie (speedType=0) to earn Lucci & RP!
        let ghost = kr_store::GhostTrack {
            track_id: "northeu_R01".into(),
            speed_type: 0,
            kart_id: 114,
            kart_folder: "cotton7".into(),
            char_name: "dao".into(),
            rider_name: "SpeedKing".into(),
            finish_time_ms: 88_120,
            samples: vec![kr_store::GhostSample {
                t_ms: 0,
                pos: [10.0, 20.0, 30.0],
                quat: [0.0, 0.0, 0.0, 1.0],
                speed_kmh: 120.0,
                steer: 0.0,
                flags: kr_store::GHOST_FLAG_GROUNDED,
                lap: 1,
            }],
        };
        let ghost_blob = ghost.encode_compressed().unwrap();
        let ghost_b64 = kr_store::base64_encode(&ghost_blob);
        let forbidden_l2_body = format!(
            "{{\"trackId\":\"northeu_R01\",\"mode\":\"time\",\"speedType\":3,\"kartId\":114,\"kartFolder\":\"cotton7\",\"charName\":\"dao\",\"finishTimeMs\":88120,\"lapSplitsMs\":[88120],\"rank\":1,\"ghostB64\":\"{ghost_b64}\"}}"
        );
        let forbidden_resp = String::from_utf8(raw_http_request(
            addr,
            &format!(
                "POST /api/runs HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{forbidden_l2_body}",
                forbidden_l2_body.len()
            ),
        ))
        .unwrap();
        assert!(
            forbidden_resp.starts_with("HTTP/1.1 403 Forbidden\r\n"),
            "unlicensed L2 run upload must be rejected: {forbidden_resp}"
        );

        let run_body = format!(
            "{{\"trackId\":\"northeu_R01\",\"mode\":\"time\",\"speedType\":0,\"kartId\":114,\"kartFolder\":\"cotton7\",\"charName\":\"dao\",\"finishTimeMs\":88120,\"lapSplitsMs\":[88120],\"rank\":1,\"ghostB64\":\"{ghost_b64}\"}}"
        );
        let run_resp = String::from_utf8(raw_http_request(
            addr,
            &format!(
                "POST /api/runs HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{run_body}",
                run_body.len()
            ),
        ))
        .unwrap();
        assert!(run_resp.starts_with("HTTP/1.1 200 OK\r\n"), "{run_resp}");
        assert!(run_resp.contains("\"isPb\":true"));
        assert!(run_resp.contains("\"isServerRecord\":true"));

        // 3) POST /api/shop/buy (buy character `marid` for 2000 Lucci using earned race rewards)
        let buy_body = r#"{"itemKind":"char","itemKey":"marid"}"#;
        let buy_resp = String::from_utf8(raw_http_request(
            addr,
            &format!(
                "POST /api/shop/buy HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{buy_body}",
                buy_body.len()
            ),
        ))
        .unwrap();
        assert!(buy_resp.starts_with("HTTP/1.1 200 OK\r\n"), "{buy_resp}");
        assert!(buy_resp.contains("\"lucci\":20"));
        assert!(buy_resp.contains("\"equippedChar\":\"marid\""));

        // 4) GET /api/tracks/northeu_R01/leaderboard?speed=0
        let lb_resp = String::from_utf8(raw_http_request(
            addr,
            &format!(
                "GET /api/tracks/northeu_R01/leaderboard?speed=0 HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
            ),
        ))
        .unwrap();
        assert!(lb_resp.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(lb_resp.contains("\"bestTimeMs\":88120"));
        assert!(lb_resp.contains("\"username\":\"SpeedKing\""));

        // 5) GET /api/tracks/northeu_R01/ghost?speed=0&target=pb -> raw compressed ghost bytes!
        let ghost_resp = raw_http_request(
            addr,
            &format!(
                "GET /api/tracks/northeu_R01/ghost?speed=0&target=pb HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
            ),
        );
        let hdr_end = ghost_resp
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .unwrap();
        let hdr_txt = String::from_utf8_lossy(&ghost_resp[..hdr_end]);
        assert!(hdr_txt.starts_with("HTTP/1.1 200 OK\r\n"));
        let decoded = kr_store::GhostTrack::decode_compressed(&ghost_resp[hdr_end + 4..]).unwrap();
        assert_eq!(decoded.finish_time_ms, 88_120);
        assert_eq!(decoded.char_name, "dao");

        // 6) POST /api/auth/logout revokes session token immediately
        let logout_resp = String::from_utf8(raw_http_request(
            addr,
            &format!(
                "POST /api/auth/logout HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            ),
        ))
        .unwrap();
        assert!(logout_resp.starts_with("HTTP/1.1 200 OK\r\n"), "{logout_resp}");
        let prof_after = String::from_utf8(raw_http_request(
            addr,
            &format!(
                "GET /api/profile HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
            ),
        ))
        .unwrap();
        assert!(prof_after.starts_with("HTTP/1.1 401 "), "{prof_after}");

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn closed_loop_finish_10s_window_and_winner_promoted_to_room_owner() {
        let (base, web, data) = make_temp_roots();
        let cfg = WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            web_dir: Some(web),
            data_dir: data,
            db_path: None,
            unlock_all: false,
            extra_ports: Vec::new(),
        };
        let (listener, addr, web_root, data_root) = bind_server(&cfg).unwrap();
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: None,
            vault: None,
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        std::thread::spawn(move || serve_listener(listener, roots, store));
        let ws_url = format!("ws://{addr}/ws");

        let mut host = WsConn::connect(&ws_url).unwrap();
        host.send_text(
            &RoomCmd::CreateOrJoin {
                room_code: Some("LOOP01".into()),
                name: "HostAlpha".into(),
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
            }
            .to_json(),
        )
        .unwrap();
        let s0 = recv_snapshot(&mut host);
        assert_eq!(s0.owner_slot, 0);

        let mut guest = WsConn::connect(&ws_url).unwrap();
        guest
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("LOOP01".into()),
                    name: "GuestWinner".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                }
                .to_json(),
            )
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let g0 = recv_snapshot(&mut guest);
        assert_eq!(g0.you_slot, 1);

        // Starting BEFORE guest presses READY MUST be rejected by server!
        host.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        match recv_next_ws(&mut host, Duration::from_secs(2)) {
            WsMessage::Text(txt) => match RoomServerMsg::from_json(&txt).unwrap() {
                RoomServerMsg::Error { message } => {
                    assert!(
                        message.to_ascii_uppercase().contains("READY"),
                        "expected ready-gate error, got {message}"
                    );
                }
                other => panic!("expected ready-gate error, got {other:?}"),
            },
            other => panic!("expected text error, got {other:?}"),
        }

        // Guest presses READY -> now owner can start race!
        guest
            .send_text(
                &RoomCmd::UpdateMember {
                    name: None,
                    kart_id: None,
                    kart_folder: None,
                    char_name: None,
                    ready: Some(true),
                    team: None,
                }
                .to_json(),
            )
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let g_rdy = recv_snapshot(&mut guest);
        assert!(g_rdy.members.iter().all(|m| m.ready));

        host.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        let h_load = recv_snapshot(&mut host);
        let g_load = recv_snapshot(&mut guest);
        let rid = h_load.race_id;
        assert_eq!(h_load.phase, RoomPhase::Loading);
        assert_eq!(g_load.phase, RoomPhase::Loading);

        host.send_text(&RoomCmd::ReportLoaded { race_id: rid }.to_json())
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);
        guest
            .send_text(&RoomCmd::ReportLoaded { race_id: rid }.to_json())
            .unwrap();
        let h_race = recv_snapshot(&mut host);
        let g_race = recv_snapshot(&mut guest);
        assert_eq!(h_race.phase, RoomPhase::Racing);
        assert_eq!(g_race.phase, RoomPhase::Racing);

        // Guest finishes first -> arms exact 10s finish countdown window!
        guest
            .send_text(
                &RoomCmd::ReportFinished {
                    race_id: rid,
                    finish_time_ms: 41_250,
                }
                .to_json(),
            )
            .unwrap();
        let h_fin1 = recv_snapshot(&mut host);
        let g_fin1 = recv_snapshot(&mut guest);
        assert_eq!(h_fin1.phase, RoomPhase::Racing);
        assert!(h_fin1.finish_countdown_end_us >= h_fin1.server_now_us + 9_500_000);
        assert!(g_fin1.finish_countdown_end_us >= g_fin1.server_now_us + 9_500_000);

        // Host finishes slower -> after brief settle window (< 10s total), room returns to Lobby
        // with Guest promoted to Room Owner!
        host.send_text(
            &RoomCmd::ReportFinished {
                race_id: rid,
                finish_time_ms: 44_900,
            }
            .to_json(),
        )
        .unwrap();
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);

        let h_lobby = recv_snapshot_with_timeout(&mut host, Duration::from_secs(5));
        let g_lobby = recv_snapshot_with_timeout(&mut guest, Duration::from_secs(5));
        assert_eq!(h_lobby.phase, RoomPhase::Lobby);
        assert_eq!(g_lobby.phase, RoomPhase::Lobby);
        assert_eq!(h_lobby.owner_slot, 1);
        assert_eq!(g_lobby.owner_slot, 1);
        assert_eq!(h_lobby.winner_slot, Some(1));
        assert!(!h_lobby.members.iter().find(|m| m.slot == 0).unwrap().is_owner);
        assert!(g_lobby.members.iter().find(|m| m.slot == 1).unwrap().is_owner);

        let _ = fs::remove_dir_all(base);
    }

    fn recv_snapshot_with_timeout(conn: &mut WsConn, timeout: Duration) -> RoomSnapshot {
        match recv_next_ws(conn, timeout) {
            WsMessage::Text(txt) => match RoomServerMsg::from_json(&txt) {
                Some(RoomServerMsg::Snapshot(snap)) => snap,
                other => panic!("expected Snapshot, got {other:?} ({txt})"),
            },
            other => panic!("expected Text Snapshot, got {other:?}"),
        }
    }

    #[test]
    fn single_active_ws_session_blocks_duplicate_account_and_allows_reconnect_after_close() {
        let (base, web, data) = make_temp_roots();
        let cfg = WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            web_dir: Some(web),
            data_dir: data,
            db_path: None,
            unlock_all: false,
            extra_ports: Vec::new(),
        };
        let (listener, addr, web_root, data_root) = bind_server(&cfg).unwrap();
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: None,
            vault: None,
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        let login = store.login_or_register("SoloRacer", None).unwrap();
        let tok = login.token;
        std::thread::spawn(move || serve_listener(listener, roots, store));

        // 1) First authenticated WebSocket connects and opens room SOLO1.
        let authed_url = format!("ws://{addr}/ws?token={tok}");
        let mut ws1 = WsConn::connect(&authed_url).unwrap();
        ws1.send_text(
            &RoomCmd::CreateOrJoin {
                room_code: Some("SOLO1".into()),
                name: "SpoofedName".into(),
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
            }
            .to_json(),
        )
        .unwrap();
        let snap1 = recv_snapshot(&mut ws1);
        assert_eq!(snap1.room_code, "SOLO1");
        // Authoritative account username overrides spoofed client display name!
        assert_eq!(snap1.members[0].name, "SoloRacer");

        // 2) Second WebSocket with the SAME account token is immediately kicked & closed!
        let mut ws2 = WsConn::connect(&authed_url).unwrap();
        match recv_next_ws(&mut ws2, Duration::from_secs(2)) {
            WsMessage::Text(txt) => match RoomServerMsg::from_json(&txt).unwrap() {
                RoomServerMsg::Kicked { reason } => {
                    assert!(
                        reason.to_ascii_lowercase().contains("already active"),
                        "unexpected kick reason: {reason}"
                    );
                }
                other => panic!("expected Kicked for duplicate token, got {other:?}"),
            },
            other => panic!("expected Text Kicked for duplicate token, got {other:?}"),
        }

        // 3) Unauthenticated second WebSocket trying to impersonate "SoloRacer" in another room
        //    is also kicked & closed while ws1 stays undisturbed in SOLO1!
        let mut ws_impostor = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        ws_impostor
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("OTHER2".into()),
                    name: "soloracer".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                }
                .to_json(),
            )
            .unwrap();
        match recv_next_ws(&mut ws_impostor, Duration::from_secs(2)) {
            WsMessage::Text(txt) => match RoomServerMsg::from_json(&txt).unwrap() {
                RoomServerMsg::Kicked { reason } => {
                    assert!(reason.to_ascii_lowercase().contains("already active"));
                }
                other => panic!("expected Kicked for duplicate rider name, got {other:?}"),
            },
            other => panic!("expected Text Kicked for duplicate rider name, got {other:?}"),
        }

        // 4) ws1 is still alive and can list/use its room cleanly; once ws1 closes, a fresh
        //    session for the same account connects and creates a room immediately!
        ws1.send_text(&RoomCmd::ListRooms.to_json()).unwrap();
        match recv_next_ws(&mut ws1, Duration::from_secs(2)) {
            WsMessage::Text(txt) => match RoomServerMsg::from_json(&txt).unwrap() {
                RoomServerMsg::RoomList { rooms, .. } => {
                    assert_eq!(rooms.len(), 1);
                    assert_eq!(rooms[0].room_code, "SOLO1");
                }
                other => panic!("expected RoomList, got {other:?}"),
            },
            other => panic!("expected RoomList text, got {other:?}"),
        }
        let _ = ws1.send_close();
        drop(ws1);
        std::thread::sleep(Duration::from_millis(30));

        let mut ws3 = WsConn::connect(&authed_url).unwrap();
        ws3.send_text(
            &RoomCmd::CreateOrJoin {
                room_code: Some("RECONN".into()),
                name: "SoloRacer".into(),
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
            }
            .to_json(),
        )
        .unwrap();
        let snap3 = recv_snapshot(&mut ws3);
        assert_eq!(snap3.room_code, "RECONN");
        assert_eq!(snap3.members[0].name, "SoloRacer");

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn login_loading_page_blocks_simultaneous_same_account_and_allows_other_accounts() {
        let (base, web, data) = make_temp_roots();
        let cfg = WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            web_dir: Some(web),
            data_dir: data,
            db_path: None,
            unlock_all: false,
            extra_ports: Vec::new(),
        };
        let (listener, addr, web_root, data_root) = bind_server(&cfg).unwrap();
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: None,
            vault: None,
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        std::thread::spawn(move || serve_listener(listener, roots, store));

        let post_json = |path: &str, token: Option<&str>, body: &str| -> String {
            let auth = token
                .map(|t| format!("Authorization: Bearer {t}\r\n"))
                .unwrap_or_default();
            String::from_utf8(raw_http_request(
                addr,
                &format!(
                    "POST {path} HTTP/1.1\r\nHost: localhost\r\n{auth}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ),
            ))
            .unwrap()
        };
        let get_authed = |path: &str, token: &str| -> String {
            String::from_utf8(raw_http_request(
                addr,
                &format!(
                    "GET {path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
                ),
            ))
            .unwrap()
        };

        // 1) Tab 1 logs in at the login page -> acquires a loading lease BEFORE connecting WS!
        let r1 = post_json(
            "/api/auth/login",
            None,
            r#"{"username":"SimultaneousRacer","claimId":"tab1_claim"}"#,
        );
        assert!(r1.starts_with("HTTP/1.1 200 OK\r\n"), "{r1}");
        let tok1 = json_str(r1.split("\r\n\r\n").nth(1).unwrap(), "token").unwrap();

        // 2) Simultaneously while Tab 1 is still loading (no WS yet!), Tab 2 tries manual login
        //    with the SAME account (case-insensitive) -> IMMEDIATELY blocked with 409 Conflict!
        let r2_login = post_json(
            "/api/auth/login",
            None,
            r#"{"username":"simultaneousracer","claimId":"tab2_claim"}"#,
        );
        assert!(r2_login.starts_with("HTTP/1.1 409 Conflict\r\n"), "{r2_login}");
        assert!(r2_login.contains("SESSION_ACTIVE"), "{r2_login}");

        // 3) Simultaneously, Tab 2 tries auto-resuming via saved localStorage token (`GET /api/profile?claim=tab2_claim`)
        //    -> IMMEDIATELY blocked with 409 Conflict right on the login page!
        let r2_prof = get_authed("/api/profile?claim=tab2_claim", &tok1);
        assert!(r2_prof.starts_with("HTTP/1.1 409 Conflict\r\n"), "{r2_prof}");
        assert!(r2_prof.contains("SESSION_ACTIVE"), "{r2_prof}");

        // 4) Simultaneously, Tab 2 tries `/api/session/claim` -> 409 Conflict!
        let r2_claim = post_json("/api/session/claim", Some(&tok1), r#"{"claimId":"tab2_claim"}"#);
        assert!(r2_claim.starts_with("HTTP/1.1 409 Conflict\r\n"), "{r2_claim}");

        // 5) Simultaneously, Tab 2 tries connecting directly to `/ws?token=...&claim=tab2_claim`
        //    while Tab 1 holds the loading lease -> immediately kicked!
        let mut ws_tab2 =
            WsConn::connect(&format!("ws://{addr}/ws?token={tok1}&claim=tab2_claim")).unwrap();
        match recv_next_ws(&mut ws_tab2, Duration::from_secs(2)) {
            WsMessage::Text(txt) => match RoomServerMsg::from_json(&txt).unwrap() {
                RoomServerMsg::Kicked { reason } => {
                    assert!(reason.to_ascii_lowercase().contains("already active"), "{reason}");
                }
                other => panic!("expected Kicked while Tab 1 holds loading lease, got {other:?}"),
            },
            other => panic!("expected Text Kicked while Tab 1 holds loading lease, got {other:?}"),
        }

        // 6) Meanwhile, a DIFFERENT player account logging in simultaneously succeeds cleanly!
        let r_other = post_json(
            "/api/auth/login",
            None,
            r#"{"username":"OtherMultiplayerFriend","claimId":"friend_tab1"}"#,
        );
        assert!(r_other.starts_with("HTTP/1.1 200 OK\r\n"), "{r_other}");

        // 7) Closing blocked Tab 2 (`/api/ws/bye?token=...&claim=tab2_claim`) MUST NOT release
        //    Tab 1's loading lease; Tab 1 refreshes its lease & promotes cleanly to live WS!
        let r2_bye = post_json(
            &format!("/api/ws/bye?token={tok1}&claim=tab2_claim"),
            None,
            "",
        );
        assert!(r2_bye.starts_with("HTTP/1.1 200 OK\r\n"), "{r2_bye}");
        let r1_refresh = post_json("/api/session/claim", Some(&tok1), r#"{"claimId":"tab1_claim"}"#);
        assert!(r1_refresh.starts_with("HTTP/1.1 200 OK\r\n"), "{r1_refresh}");

        let mut ws_tab1 =
            WsConn::connect(&format!("ws://{addr}/ws?token={tok1}&claim=tab1_claim")).unwrap();
        ws_tab1
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("LOAD1".into()),
                    name: "SimultaneousRacer".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                }
                .to_json(),
            )
            .unwrap();
        let snap1 = recv_snapshot(&mut ws_tab1);
        assert_eq!(snap1.room_code, "LOAD1");

        // 8) While Tab 1 is live on WS, Tab 3 trying `/api/auth/login` is blocked with 409 Conflict!
        let r3_login = post_json(
            "/api/auth/login",
            None,
            r#"{"username":"SimultaneousRacer","claimId":"tab3_claim"}"#,
        );
        assert!(r3_login.starts_with("HTTP/1.1 409 Conflict\r\n"), "{r3_login}");

        // 9) Tab 1 reloads (`POST /api/ws/bye?token=...&claim=tab1_claim`) -> releases immediately
        //    so Tab 1's fresh reloaded claim resumes cleanly with zero ghost lockout!
        let r1_bye = post_json(
            &format!("/api/ws/bye?token={tok1}&claim=tab1_claim"),
            None,
            "",
        );
        assert!(r1_bye.starts_with("HTTP/1.1 200 OK\r\n"), "{r1_bye}");
        std::thread::sleep(Duration::from_millis(20));

        let r1_reload = get_authed("/api/profile?claim=tab1_reloaded", &tok1);
        assert!(r1_reload.starts_with("HTTP/1.1 200 OK\r\n"), "{r1_reload}");

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn dnf_and_disconnect_during_finish_return_room_to_lobby() {
        let (base, web, data) = make_temp_roots();
        let cfg = WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            web_dir: Some(web),
            data_dir: data,
            db_path: None,
            unlock_all: false,
            extra_ports: Vec::new(),
        };
        let (listener, addr, web_root, data_root) = bind_server(&cfg).unwrap();
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: None,
            vault: None,
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        std::thread::spawn(move || serve_listener(listener, roots, store));
        let ws_url = format!("ws://{addr}/ws");

        let mut host = WsConn::connect(&ws_url).unwrap();
        host.send_text(
            &RoomCmd::CreateOrJoin {
                room_code: Some("DNF01".into()),
                name: "FastHost".into(),
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
            }
            .to_json(),
        )
        .unwrap();
        let _ = recv_snapshot(&mut host);

        let mut guest = WsConn::connect(&ws_url).unwrap();
        guest
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("DNF01".into()),
                    name: "DnfGuest".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                }
                .to_json(),
            )
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);

        // Starting BEFORE guest presses READY MUST be rejected by server!
        host.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        match recv_next_ws(&mut host, Duration::from_secs(2)) {
            WsMessage::Text(txt) => match RoomServerMsg::from_json(&txt).unwrap() {
                RoomServerMsg::Error { message } => {
                    assert!(
                        message.to_ascii_uppercase().contains("READY"),
                        "expected ready-gate error, got {message}"
                    );
                }
                other => panic!("expected ready-gate error, got {other:?}"),
            },
            other => panic!("expected text error, got {other:?}"),
        }

        // Guest presses READY -> now owner can start race!
        guest
            .send_text(
                &RoomCmd::UpdateMember {
                    name: None,
                    kart_id: None,
                    kart_folder: None,
                    char_name: None,
                    ready: Some(true),
                    team: None,
                }
                .to_json(),
            )
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let g_rdy = recv_snapshot(&mut guest);
        assert!(g_rdy.members.iter().all(|m| m.ready));

        host.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        let h_load = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);
        let rid = h_load.race_id;
        host.send_text(&RoomCmd::ReportLoaded { race_id: rid }.to_json())
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);
        guest
            .send_text(&RoomCmd::ReportLoaded { race_id: rid }.to_json())
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);

        // Host finishes, Guest DNF (`u32::MAX`): Host MUST win and BOTH return to Lobby!
        host.send_text(
            &RoomCmd::ReportFinished {
                race_id: rid,
                finish_time_ms: 52_000,
            }
            .to_json(),
        )
        .unwrap();
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);
        guest
            .send_text(
                &RoomCmd::ReportFinished {
                    race_id: rid,
                    finish_time_ms: u32::MAX,
                }
                .to_json(),
            )
            .unwrap();
        let h_dnf_snap = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);
        let dnf_notice = h_dnf_snap.notice.as_deref().unwrap_or("");
        assert!(
            !dnf_notice.to_ascii_lowercase().contains("finished"),
            "DNF room notice must not falsely say all racers finished, got: {dnf_notice:?}"
        );

        let h_back = recv_snapshot_with_timeout(&mut host, Duration::from_secs(5));
        let g_back = recv_snapshot_with_timeout(&mut guest, Duration::from_secs(5));
        assert_eq!(h_back.phase, RoomPhase::Lobby);
        assert_eq!(g_back.phase, RoomPhase::Lobby);
        assert_eq!(h_back.winner_slot, Some(0));

        // Race 2: Host finishes, then unfinished Guest disconnects -> Host returns to Lobby
        // without waiting the full 10s!
        // Starting BEFORE guest presses READY MUST be rejected by server!
        host.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        match recv_next_ws(&mut host, Duration::from_secs(2)) {
            WsMessage::Text(txt) => match RoomServerMsg::from_json(&txt).unwrap() {
                RoomServerMsg::Error { message } => {
                    assert!(
                        message.to_ascii_uppercase().contains("READY"),
                        "expected ready-gate error, got {message}"
                    );
                }
                other => panic!("expected ready-gate error, got {other:?}"),
            },
            other => panic!("expected text error, got {other:?}"),
        }

        // Guest presses READY -> now owner can start race!
        guest
            .send_text(
                &RoomCmd::UpdateMember {
                    name: None,
                    kart_id: None,
                    kart_folder: None,
                    char_name: None,
                    ready: Some(true),
                    team: None,
                }
                .to_json(),
            )
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let g_rdy = recv_snapshot(&mut guest);
        assert!(g_rdy.members.iter().all(|m| m.ready));

        host.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        let h_load2 = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);
        let rid2 = h_load2.race_id;
        host.send_text(&RoomCmd::ReportLoaded { race_id: rid2 }.to_json())
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);
        guest
            .send_text(&RoomCmd::ReportLoaded { race_id: rid2 }.to_json())
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);

        host.send_text(
            &RoomCmd::ReportFinished {
                race_id: rid2,
                finish_time_ms: 48_000,
            }
            .to_json(),
        )
        .unwrap();
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);
        drop(guest);
        let h_left = recv_snapshot(&mut host);
        assert_eq!(h_left.members.len(), 1);
        let h_back2 = recv_snapshot_with_timeout(&mut host, Duration::from_secs(5));
        assert_eq!(h_back2.phase, RoomPhase::Lobby);

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn track_preview_api_blocks_invalid_folders() {
        let (base, web, data) = make_temp_roots();
        let cfg = WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            web_dir: Some(web),
            data_dir: data,
            db_path: None,
            unlock_all: false,
            extra_ports: Vec::new(),
        };
        let (listener, addr, web_root, data_root) = bind_server(&cfg).unwrap();
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: None,
            vault: None,
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        std::thread::spawn(move || serve_listener(listener, roots, store));

        let bad_resp = String::from_utf8(raw_http_request(
            addr,
            "GET /api/tracks/..%2fetc/preview.png HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        ))
        .unwrap();
        assert!(bad_resp.starts_with("HTTP/1.1 400 Bad Request\r\n"), "{bad_resp}");

        let miss_resp = String::from_utf8(raw_http_request(
            addr,
            "GET /api/tracks/village_R01/preview.png HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        ))
        .unwrap();
        assert!(miss_resp.starts_with("HTTP/1.1 404 Not Found\r\n"), "{miss_resp}");

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn encrypted_ecdh_engine_vault_and_masked_data_packs_work_and_block_scraping() {
        let (base, web, data) = make_temp_roots();
        let vault_dir = web.join(".vault");
        fs::create_dir_all(&vault_dir).unwrap();
        let fake_engine_z = b"DEFLATE_COMPRESSED_OBFUSCATED_WASM_PAYLOAD_TEST_BYTES_1234567890".to_vec();
        fs::write(vault_dir.join("engine.z"), &fake_engine_z).unwrap();
        fs::write(web.join("app.js"), "console.log('raw');").unwrap();

        let cfg = WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            web_dir: Some(web),
            data_dir: data,
            db_path: None,
            unlock_all: false,
            extra_ports: Vec::new(),
        };
        let (listener, addr, web_root, data_root) = bind_server(&cfg).unwrap();
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: None,
            vault: Some(Arc::new(BootVault::new(fake_engine_z.clone()))),
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        let login = store.login_or_register("CryptoRacer", None).unwrap();
        let tok = login.token;
        std::thread::spawn(move || serve_listener(listener, roots, store));

        // 1) Raw `.vault/engine.z`, `/pkg/kr_web_bg.wasm`, `/app.js`, and unauthenticated `/data/aaa.pk` are blocked!
        for blocked_path in ["/.vault/engine.z", "/pkg/kr_web_bg.wasm", "/app.js"] {
            let r = String::from_utf8(raw_http_request(
                addr,
                &format!("GET {blocked_path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"),
            ))
            .unwrap();
            assert!(r.starts_with("HTTP/1.1 404 Not Found\r\n"), "{blocked_path}: {r}");
        }
        let unauth_data = String::from_utf8(raw_http_request(
            addr,
            "GET /data/aaa.pk HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        ))
        .unwrap();
        assert!(unauth_data.starts_with("HTTP/1.1 401 Unauthorized\r\n"), "{unauth_data}");

        // 2) Full ECDH P-256 + AES-256-GCM boot ticket & engine delivery roundtrip!
        let fetch_engine = |cn: &str| -> (String, Vec<u8>, Vec<u8>) {
            let t_resp = String::from_utf8(raw_http_request(
                addr,
                &format!(
                    "POST /api/boot/ticket HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {tok}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                ),
            ))
            .unwrap();
            assert!(t_resp.starts_with("HTTP/1.1 200 OK\r\n"), "{t_resp}");
            let t_json = t_resp.split("\r\n\r\n").nth(1).unwrap();
            let tid = json_str(t_json, "tid").unwrap();
            let sn = json_str(t_json, "sn").unwrap();

            let client_sk = p256::ecdh::EphemeralSecret::random(&mut OsRng);
            let cpk_bytes = client_sk.public_key().to_encoded_point(false);
            let cpk_b64 = kr_store::base64_encode(cpk_bytes.as_bytes());
            let body = format!("{{\"tid\":\"{tid}\",\"cn\":\"{cn}\",\"cpk\":\"{cpk_b64}\"}}");
            let e_raw = raw_http_request(
                addr,
                &format!(
                    "POST /api/boot/engine HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {tok}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ),
            );
            let hend = e_raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            let hdr = String::from_utf8_lossy(&e_raw[..hend]);
            assert!(hdr.starts_with("HTTP/1.1 200 OK\r\n"), "{hdr}");
            let blob = &e_raw[hend + 4..];
            assert_eq!(&blob[..4], b"KRW1");
            let server_pk = p256::PublicKey::from_sec1_bytes(&blob[4..69]).unwrap();
            let iv = &blob[69..81];
            let ct = &blob[81..];
            let shared = client_sk.diffie_hellman(&server_pk);
            let aad = format!("{tid}|{cn}|{sn}");
            let mut h = Sha256::new();
            h.update(shared.raw_secret_bytes());
            h.update(b"kr-ecdh-v1|");
            h.update(aad.as_bytes());
            let key: [u8; 32] = h.finalize().into();
            let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
            let iv_arr: [u8; 12] = iv.try_into().unwrap();
            let plain = cipher
                .decrypt(
                    &Nonce::from(iv_arr),
                    Payload {
                        msg: ct,
                        aad: aad.as_bytes(),
                    },
                )
                .unwrap();
            (tid, blob.to_vec(), plain)
        };

        let (tid1, blob1, plain1) = fetch_engine("00112233445566778899aabbccddeeff");
        assert_eq!(plain1, fake_engine_z);
        let (_tid2, blob2, plain2) = fetch_engine("ffeeddccbbaa99887766554433221100");
        assert_eq!(plain2, fake_engine_z);
        // Every download must yield distinct ephemeral public key, IV, and ciphertext!
        assert_ne!(blob1, blob2);

        // 3) Replaying single-use ticket `tid1` MUST fail with 403 Forbidden!
        let replay_body = format!("{{\"tid\":\"{tid1}\",\"cn\":\"00112233445566778899aabbccddeeff\"}}");
        let replay_resp = String::from_utf8(raw_http_request(
            addr,
            &format!(
                "POST /api/boot/engine HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {tok}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{replay_body}",
                replay_body.len()
            ),
        ))
        .unwrap();
        assert!(replay_resp.starts_with("HTTP/1.1 403 Forbidden\r\n"), "{replay_resp}");

        // 4) Authenticated masked `/data/aaa.pk` streams ChaCha20 ciphertext and unmasks cleanly!
        let nonce_hex = "0102030405060708090a0b0c";
        let masked_raw = raw_http_request(
            addr,
            &format!(
                "GET /data/aaa.pk HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {tok}\r\nX-KR-Mask: {nonce_hex}\r\nConnection: close\r\n\r\n"
            ),
        );
        let hend = masked_raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let hdr = String::from_utf8_lossy(&masked_raw[..hend]);
        assert!(hdr.starts_with("HTTP/1.1 200 OK\r\n"), "{hdr}");
        assert!(hdr.contains("X-KR-Masked: 1\r\n"), "{hdr}");
        let mut body = masked_raw[hend + 4..].to_vec();
        assert_ne!(body.as_slice(), b"0123456789ABCDEF");
        let key = derive_pack_mask_key(&tok, "/data/aaa.pk", nonce_hex);
        let nonce = hex_decode_12(nonce_hex).unwrap();
        chacha20_xor(&key, &nonce, 1, &mut body);
        assert_eq!(body.as_slice(), b"0123456789ABCDEF");

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn campaign_license_story_apis_and_stitched_assets() {
        let data_dir = PathBuf::from("/Users/t/.gemini/antigravity/scratch/KartRider-Native/data");
        if !data_dir.join("aaa.pk").is_file() {
            return;
        }
        let base = std::env::temp_dir().join(format!("kr_campaign_test_{}", std::process::id()));
        let web_dir = base.join("web");
        fs::create_dir_all(web_dir.join("pkg")).unwrap();
        fs::write(web_dir.join("index.html"), b"<html></html>").unwrap();
        fs::write(web_dir.join("pkg").join("kr_web.js"), b"//").unwrap();

        let cfg = WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            web_dir: Some(web_dir.clone()),
            data_dir: data_dir.clone(),
            db_path: None,
            unlock_all: false,
            extra_ports: Vec::new(),
        };
        let (listener, addr, web_root, data_root) = bind_server(&cfg).unwrap();
        let vfs = Arc::new(kr_rho::Vfs::open_data_dir(&data_root).unwrap());
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: Some(vfs),
            vault: None,
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        let login = store.login_or_register("StoryHero", None).unwrap();
        let tok = login.token.clone();
        std::thread::spawn(move || serve_listener(listener, roots, store));

        // 1) GET /api/license/catalog
        let lic = String::from_utf8(raw_http_request(
            addr,
            &format!("GET /api/license/catalog HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {tok}\r\nConnection: close\r\n\r\n"),
        )).unwrap();
        assert!(lic.starts_with("HTTP/1.1 200 OK\r\n"), "{lic}");
        assert!(lic.contains("新手驾照") && lic.contains("0x45") && lic.contains("northeu_R01"));

        // 2) POST /api/license/complete enforces strict sequential prerequisites:
        //    skipping straight to 0x05 is rejected (403), while clearing 0x00..=0x05 grants Novice!
        let skip_body = r#"{"examId":"0x05","passed":true,"timeMs":48500}"#;
        let skip_resp = String::from_utf8(raw_http_request(
            addr,
            &format!("POST /api/license/complete HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {tok}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{skip_body}", skip_body.len()),
        )).unwrap();
        assert!(skip_resp.starts_with("HTTP/1.1 403 Forbidden\r\n"), "{skip_resp}");

        let mut last_lc = String::new();
        for exam_id in ["0x00", "0x01", "0x02", "0x03", "0x04", "0x05"] {
            let lc_body = format!(r#"{{"examId":"{exam_id}","passed":true,"timeMs":48500}}"#);
            last_lc = String::from_utf8(raw_http_request(
                addr,
                &format!("POST /api/license/complete HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {tok}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{lc_body}", lc_body.len()),
            )).unwrap();
            assert!(last_lc.starts_with("HTTP/1.1 200 OK\r\n"), "{exam_id}: {last_lc}");
        }
        assert!(last_lc.contains("\"licensePromoted\":true") && last_lc.contains("\"newLicenseLevel\":1"));

        // 3) GET /api/story/catalog + GET /api/story/episode?chapter=chapter1&step=1
        let st = String::from_utf8(raw_http_request(
            addr,
            &format!("GET /api/story/catalog HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {tok}\r\nConnection: close\r\n\r\n"),
        )).unwrap();
        assert!(st.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(st.contains("\"totalEpisodes\":120") && st.contains("车手的诞生") && st.contains("不眠都市月光之城"));

        let ep = String::from_utf8(raw_http_request(
            addr,
            &format!("GET /api/story/episode?chapter=chapter1&step=1 HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {tok}\r\nConnection: close\r\n\r\n"),
        )).unwrap();
        assert!(ep.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(ep.contains("初来乍到") && ep.contains("皮蛋") && ep.contains("\"bg\":\"vill5\""));

        // 4) POST /api/story/complete
        let sc_body = r#"{"chapterId":1,"stepId":1,"cleared":true,"timeMs":64200}"#;
        let sc = String::from_utf8(raw_http_request(
            addr,
            &format!("POST /api/story/complete HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {tok}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{sc_body}", sc_body.len()),
        )).unwrap();
        assert!(sc.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(sc.contains("\"firstClear\":true") && sc.contains("\"storyStepsCleared\":1"));

        // 5) Stitched panoramic PNGs, auto-cropped license badges & common story sprites
        for url in [
            "/api/campaign_asset/license_badge/0",
            "/api/campaign_asset/license_badge/3",
            "/api/campaign_asset/license_badge/6",
            "/api/campaign_asset/story_banner/info1",
            "/api/campaign_asset/story_map/chapter1",
            "/api/campaign_asset/scene_bg/vill5",
            "/api/campaign_asset/story_img/chapter3/dao01",
            "/api/campaign_asset/story_img/chapter_moonhill/dao01",
        ] {
            let raw = raw_http_request(
                addr,
                &format!("GET {url} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"),
            );
            let hend = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            let hdr = String::from_utf8_lossy(&raw[..hend]);
            assert!(hdr.starts_with("HTTP/1.1 200 OK\r\n"), "{url}: {hdr}");
            assert!(hdr.contains("Content-Type: image/png"), "{url}: {hdr}");
            let body = &raw[hend + 4..];
            assert!(body.starts_with(b"\x89PNG\r\n\x1a\n"), "{url} must return valid PNG");
        }

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn websocket_speed_channel_license_gating_enforced_strictly() {
        let data_dir = PathBuf::from("/Users/t/.gemini/antigravity/scratch/KartRider-Native/data");
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let base = std::env::temp_dir().join(format!(
            "kr_channel_gate_test_{}_{}",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        let web_dir = base.join("web");
        fs::create_dir_all(web_dir.join("pkg")).unwrap();
        fs::write(web_dir.join("index.html"), "<html>ok</html>").unwrap();
        fs::write(web_dir.join("pkg").join("kr_web.js"), "export default {};").unwrap();

        let cfg = WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            web_dir: Some(web_dir),
            data_dir: data_dir.clone(),
            db_path: None,
            unlock_all: false,
            extra_ports: Vec::new(),
        };
        let (listener, addr, web_root, data_root) = bind_server(&cfg).unwrap();
        let vfs = Arc::new(kr_rho::Vfs::open_data_dir(&data_root).unwrap());
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: Some(vfs),
            vault: None,
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        let rookie_login = store.login_or_register("NoLicRider", None).unwrap();
        let pro_login = store.login_or_register("ProRider", None).unwrap();
        let rookie_tok = rookie_login.token.clone();
        let pro_tok = pro_login.token.clone();
        std::thread::spawn(move || serve_listener(listener, roots, store));

        let mut rookie_ws = WsConn::connect(&format!("ws://{addr}/ws?token={rookie_tok}")).unwrap();
        let mut pro_ws = WsConn::connect(&format!("ws://{addr}/ws?token={pro_tok}")).unwrap();

        // 1) Unlicensed rider opens room -> defaults strictly to S1 Rookie (speed_type = 0)!
        rookie_ws
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("ROOK1".into()),
                    name: "NoLicRider".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                }
                .to_json(),
            )
            .unwrap();
        let r_snap = recv_snapshot(&mut rookie_ws);
        assert_eq!(r_snap.settings.speed_type, SPEED_CHANNEL_ROOKIE);
        assert_eq!(r_snap.members[0].license_level, 0);

        // 2) Unlicensed rider CANNOT switch room to L2 Fast (3) or L1 Pro (5)!
        for forbidden_speed in [SPEED_CHANNEL_L2, 5u8] {
            rookie_ws
                .send_text(
                    &RoomCmd::UpdateSettings(RoomSettings {
                        track_id: "village_R01".into(),
                        mode: "speedindi".into(),
                        speed_type: forbidden_speed,
                        ai_count: 0,
                    })
                    .to_json(),
                )
                .unwrap();
            match recv_next_ws(&mut rookie_ws, Duration::from_secs(2)) {
                WsMessage::Text(txt) => match RoomServerMsg::from_json(&txt).unwrap() {
                    RoomServerMsg::Error { message } => {
                        assert!(
                            message.contains("license"),
                            "expected license error for speed={forbidden_speed}, got {message}"
                        );
                    }
                    other => panic!("expected error, got {other:?}"),
                },
                other => panic!("expected text error, got {other:?}"),
            }
        }
        rookie_ws.send_text(&RoomCmd::LeaveRoom.to_json()).unwrap();
        let _ = recv_next_ws(&mut rookie_ws, Duration::from_secs(2)); // RoomList

        // 3) Promote ProRider sequentially through Novice -> Rookie -> L3 -> L2 (`0x35`) while WS is LIVE!
        let pass_exam = |exam_id: &str| -> String {
            let body = format!(r#"{{"examId":"{exam_id}","passed":true,"timeMs":45000}}"#);
            let resp = String::from_utf8(raw_http_request(
                addr,
                &format!(
                    "POST /api/license/complete HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {pro_tok}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ),
            ))
            .unwrap();
            assert!(resp.starts_with("HTTP/1.1 200 OK\r\n"), "{exam_id}: {resp}");
            resp
        };
        for exam_id in [
            "0x00", "0x01", "0x02", "0x03", "0x04", "0x05",
            "0x10", "0x11", "0x12", "0x13", "0x14", "0x15",
            "0x20", "0x21", "0x22", "0x23", "0x24", "0x25",
            "0x30", "0x31", "0x32", "0x33", "0x34", "0x35",
        ] {
            pass_exam(exam_id);
        }
        std::thread::sleep(Duration::from_millis(30));

        // 4) ProRider (now L2) opens a room -> defaults to L2 Fast (3) without reconnecting WS!
        pro_ws
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("L2PRO".into()),
                    name: "ProRider".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                }
                .to_json(),
            )
            .unwrap();
        let p_snap = recv_snapshot(&mut pro_ws);
        assert_eq!(p_snap.settings.speed_type, SPEED_CHANNEL_L2);
        assert_eq!(p_snap.members[0].license_level, 4);

        let recv_error = |ws: &mut WsConn| -> String {
            let deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < deadline {
                if let WsMessage::Text(txt) = recv_next_ws(ws, Duration::from_secs(2)) {
                    match RoomServerMsg::from_json(&txt).unwrap() {
                        RoomServerMsg::Error { message } => return message,
                        RoomServerMsg::RoomList { .. } => continue,
                        other => panic!("expected error, got {other:?}"),
                    }
                }
            }
            panic!("timed out waiting for RoomServerMsg::Error");
        };

        // 5) Unlicensed rider trying to join L2 room is REJECTED by server!
        rookie_ws
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("L2PRO".into()),
                    name: "NoLicRider".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                }
                .to_json(),
            )
            .unwrap();
        let err_msg = recv_error(&mut rookie_ws);
        assert!(err_msg.contains("L2"), "expected L2 error, got {err_msg}");

        // 6) L2 host lowers room to Rookie (0) -> unlicensed rider joins cleanly ->
        //    L2 host trying to upgrade room back to L2 (3) while unlicensed guest is inside is REJECTED!
        pro_ws
            .send_text(
                &RoomCmd::UpdateSettings(RoomSettings {
                    track_id: "village_R01".into(),
                    mode: "speedindi".into(),
                    speed_type: SPEED_CHANNEL_ROOKIE,
                    ai_count: 0,
                })
                .to_json(),
            )
            .unwrap();
        let p_rook = recv_snapshot(&mut pro_ws);
        assert_eq!(p_rook.settings.speed_type, SPEED_CHANNEL_ROOKIE);

        rookie_ws
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("L2PRO".into()),
                    name: "NoLicRider".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                }
                .to_json(),
            )
            .unwrap();
        let _ = recv_snapshot(&mut rookie_ws);
        let p_joined = recv_snapshot(&mut pro_ws);
        assert_eq!(p_joined.members.len(), 2);

        pro_ws
            .send_text(
                &RoomCmd::UpdateSettings(RoomSettings {
                    track_id: "village_R01".into(),
                    mode: "speedindi".into(),
                    speed_type: SPEED_CHANNEL_L2,
                    ai_count: 0,
                })
                .to_json(),
            )
            .unwrap();
        match recv_next_ws(&mut pro_ws, Duration::from_secs(2)) {
            WsMessage::Text(txt) => match RoomServerMsg::from_json(&txt).unwrap() {
                RoomServerMsg::Error { message } => {
                    assert!(
                        message.contains("NoLicRider") && message.contains("L2"),
                        "expected guest license block, got {message}"
                    );
                }
                other => panic!("expected guest license block, got {other:?}"),
            },
            other => panic!("expected text error, got {other:?}"),
        }

        // 7) Rookie leaves -> ProRider earns L1 (`0x40..=0x45`) -> live WS unlocks L1 Pro (5)!
        rookie_ws.send_text(&RoomCmd::LeaveRoom.to_json()).unwrap();
        let _ = recv_snapshot(&mut pro_ws);
        for exam_id in ["0x41", "0x42", "0x43", "0x44", "0x45"] {
            pass_exam(exam_id);
        }
        // Live progress updates push refreshed snapshots; drain until license_level == 5 arrives
        let mut synced_l1 = false;
        for _ in 0..10 {
            let snap = recv_snapshot(&mut pro_ws);
            if snap.members.first().is_some_and(|m| m.license_level == 5) {
                synced_l1 = true;
                break;
            }
        }
        assert!(synced_l1, "expected live WS snapshot with license_level == 5");

        pro_ws
            .send_text(
                &RoomCmd::UpdateSettings(RoomSettings {
                    track_id: "village_R01".into(),
                    mode: "speedindi".into(),
                    speed_type: 5,
                    ai_count: 0,
                })
                .to_json(),
            )
            .unwrap();
        let p_l1 = recv_snapshot(&mut pro_ws);
        assert_eq!(p_l1.settings.speed_type, 5);

        // 8) Chinese UTF-8 chat broadcasts intact over WebSocket!
        let zh_chat = "豆包输入法测试：来一局L1太空蜿蜒！🏁";
        pro_ws
            .send_text(&RoomCmd::Chat { text: zh_chat.into() }.to_json())
            .unwrap();
        let mut got_zh_chat = false;
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if let WsMessage::Text(txt) = recv_next_ws(&mut pro_ws, Duration::from_secs(2)) {
                match RoomServerMsg::from_json(&txt).unwrap() {
                    RoomServerMsg::Chat { slot, text, .. } => {
                        assert_eq!(slot, 0);
                        assert_eq!(text, zh_chat);
                        got_zh_chat = true;
                        break;
                    }
                    RoomServerMsg::Snapshot(_) | RoomServerMsg::RoomList { .. } => continue,
                    other => panic!("expected Chinese Chat broadcast, got {other:?}"),
                }
            }
        }
        assert!(got_zh_chat, "expected Chinese UTF-8 Chat broadcast");

        let _ = fs::remove_dir_all(base);
    }
}

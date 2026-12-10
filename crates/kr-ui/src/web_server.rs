//! Built-in HTTP static asset & KartRider `/data/*` server for `kartrider --web`.
//!
//! Serves the compiled WebAssembly frontend (`web/`) and native `.pk`/`.rho` assets (`data/`)
//! from a single `kartrider` binary without external Python or Node servers.

use std::collections::HashMap;
use std::fs;
use std::io::{self, ErrorKind, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use p256::elliptic_curve::rand_core::OsRng;
use p256::elliptic_curve::sec1::ToEncodedPoint;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncSeekExt, AsyncWriteExt, BufReader};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener as AsyncTcpListener, TcpStream as AsyncTcpStream};

use kr_net::room::{SPEED_CHANNEL_ROOKIE, can_enter_speed_channel, canonical_speed_type};
use kr_net::ws::websocket_accept_key;
use kr_store::{
    PlayerStore, SqliteStore, SubmitRunReq, base64_decode, escape_json, json_i64, json_str,
    json_u32_array,
};

use crate::room_runtime::{
    ServerRegistry, WsAuthInfo, run_ws_connection, speed_channel_license_error,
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
    let wildcard_bind = addr.ip().is_unspecified();
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(16);
    println!("  async engine: tokio multi-thread ({workers} workers, per-room actors, bounded non-blocking queues)");

    serve_listeners_with_options(
        listeners,
        roots,
        store,
        workers,
        wildcard_bind.then_some(bound_ports),
    );
    Ok(())
}

/// Connects to each advertised URL from this host itself and reports whether it really answers,
/// catching bind-address mistakes and the macOS Application Firewall immediately at startup.
fn spawn_lan_self_test_async(ports: Vec<u16>) {
    let Some(lan_ip) = detect_lan_ipv4() else {
        return;
    };
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(400)).await;
        let mut ok_ports = Vec::new();
        let mut bad_ports = Vec::new();
        for p in ports {
            let target = SocketAddr::new(lan_ip, p);
            let ok = tokio::time::timeout(Duration::from_secs(2), async {
                let mut s = AsyncTcpStream::connect(target).await?;
                s.write_all(b"HEAD / HTTP/1.1\r\nHost: self-test\r\nConnection: close\r\n\r\n")
                    .await?;
                let mut buf = [0u8; 32];
                let n = s.read(&mut buf).await?;
                Ok::<bool, io::Error>(buf[..n].starts_with(b"HTTP/1.1 200"))
            })
            .await
            .ok()
            .and_then(Result::ok)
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
    serve_listeners_with_options(vec![listener], roots, store, 4, None);
}

#[cfg(test)]
fn serve_listener_with_workers(
    listener: TcpListener,
    roots: Arc<ResolvedRoots>,
    store: Arc<dyn PlayerStore>,
    worker_threads: usize,
) {
    serve_listeners_with_options(vec![listener], roots, store, worker_threads, None);
}

fn serve_listeners_with_options(
    listeners: Vec<TcpListener>,
    roots: Arc<ResolvedRoots>,
    store: Arc<dyn PlayerStore>,
    worker_threads: usize,
    self_test_ports: Option<Vec<u16>>,
) {
    if listeners.is_empty() {
        return;
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(worker_threads.max(2))
        .thread_name("kr-web-worker")
        .enable_all()
        .build()
        .expect("build tokio multi-thread runtime");

    rt.block_on(async move {
        let registry = Arc::new(ServerRegistry::with_vfs(roots.vfs.as_deref()));
        let campaign = Arc::new(crate::campaign_api::CampaignCache::from_vfs(
            roots.vfs.as_deref(),
        ));

        let mut async_listeners = Vec::with_capacity(listeners.len());
        for l in listeners {
            if let Err(e) = l.set_nonblocking(true) {
                eprintln!("set_nonblocking listener error: {e}");
                continue;
            }
            match AsyncTcpListener::from_std(l) {
                Ok(al) => async_listeners.push(al),
                Err(e) => eprintln!("tokio listener wrap error: {e}"),
            }
        }
        if async_listeners.is_empty() {
            return;
        }
        if let Some(ports) = self_test_ports {
            spawn_lan_self_test_async(ports);
        }
        let primary = async_listeners.remove(0);
        for l in async_listeners {
            let roots = Arc::clone(&roots);
            let store = Arc::clone(&store);
            let registry = Arc::clone(&registry);
            let campaign = Arc::clone(&campaign);
            tokio::spawn(async move {
                accept_loop(l, roots, store, registry, campaign).await;
            });
        }
        accept_loop(primary, roots, store, registry, campaign).await;
    });
}

async fn accept_loop(
    listener: AsyncTcpListener,
    roots: Arc<ResolvedRoots>,
    store: Arc<dyn PlayerStore>,
    registry: Arc<ServerRegistry>,
    campaign: Arc<crate::campaign_api::CampaignCache>,
) {
    loop {
        match listener.accept().await {
            Ok((stream, _peer_addr)) => {
                let roots = Arc::clone(&roots);
                let store = Arc::clone(&store);
                let registry = Arc::clone(&registry);
                let campaign = Arc::clone(&campaign);
                tokio::spawn(async move {
                    handle_connection(stream, roots, store, registry, campaign).await;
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

async fn handle_connection(
    stream: AsyncTcpStream,
    roots: Arc<ResolvedRoots>,
    store: Arc<dyn PlayerStore>,
    registry: Arc<ServerRegistry>,
    campaign: Arc<crate::campaign_api::CampaignCache>,
) {
    let _ = stream.set_nodelay(true);
    let (read_half, mut writer) = stream.into_split();
    let mut reader = BufReader::with_capacity(MAX_LINE_BYTES, read_half);

    loop {
        let req = match tokio::time::timeout(SOCKET_TIMEOUT, read_request_async(&mut reader)).await
        {
            Ok(Ok(Some(req))) => req,
            Ok(Ok(None)) => break,
            Ok(Err((status, reason))) => {
                let mut buf = Vec::with_capacity(256);
                let _ = write_text_error(&mut buf, status, reason, false);
                let _ = tokio::time::timeout(SOCKET_TIMEOUT, writer.write_all(&buf)).await;
                break;
            }
            Err(_) => break,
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
                        if let Some(tok) = raw_tok {
                            let st = Arc::clone(&store);
                            let res = tokio::task::spawn_blocking(move || st.resolve_session(&tok))
                                .await;
                            match res {
                                Ok(Ok(Some(profile))) => (
                                    Some(profile.username),
                                    profile.rp,
                                    profile.license_level,
                                    profile.unlock_all,
                                ),
                                Ok(Ok(None)) => {
                                    let mut buf = Vec::with_capacity(256);
                                    let _ = write_text_error(&mut buf, 401, "Unauthorized", false);
                                    let _ = writer.write_all(&buf).await;
                                    return;
                                }
                                _ => {
                                    let mut buf = Vec::with_capacity(256);
                                    let _ = write_text_error(
                                        &mut buf,
                                        500,
                                        "Internal Server Error",
                                        false,
                                    );
                                    let _ = writer.write_all(&buf).await;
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
                    if tokio::time::timeout(SOCKET_TIMEOUT, writer.write_all(resp.as_bytes()))
                        .await
                        .is_ok_and(|r| r.is_ok())
                        && writer.flush().await.is_ok()
                    {
                        let preloaded = reader.buffer().to_vec();
                        let read_half = reader.into_inner();
                        run_ws_connection(
                            registry,
                            read_half,
                            writer,
                            preloaded,
                            WsAuthInfo {
                                auth_username,
                                auth_rp,
                                auth_license_level,
                                auth_unlock_all,
                                claim_id,
                            },
                        )
                        .await;
                    }
                    return;
                }
            }
            let mut buf = Vec::with_capacity(256);
            let _ = write_text_error(&mut buf, 400, "WebSocket Upgrade Required", false);
            let _ = writer.write_all(&buf).await;
            return;
        }

        let keep_alive = req.keep_alive;
        if let Err(err) =
            dispatch_request(&mut writer, &req, &roots, &store, &registry, &campaign).await
        {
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

async fn read_request_async(
    reader: &mut BufReader<OwnedReadHalf>,
) -> Result<Option<ParsedRequest>, (u16, &'static str)> {
    let mut req_line = String::new();
    match read_bounded_line_async(reader, &mut req_line).await {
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
        let n = read_bounded_line_async(reader, &mut line)
            .await
            .map_err(|_| (400, "Bad Request"))?;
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
                reader
                    .read_exact(&mut body)
                    .await
                    .map_err(|_| (400, "Bad Request"))?;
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

async fn read_bounded_line_async(
    reader: &mut BufReader<OwnedReadHalf>,
    out: &mut String,
) -> io::Result<usize> {
    let mut total = 0usize;
    loop {
        let avail = reader.fill_buf().await?;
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

async fn flush_buf_async(writer: &mut OwnedWriteHalf, buf: &[u8]) -> io::Result<()> {
    tokio::time::timeout(SOCKET_TIMEOUT, async {
        writer.write_all(buf).await?;
        writer.flush().await
    })
    .await
    .map_err(|_| io::Error::new(ErrorKind::TimedOut, "http write timeout"))?
}

async fn dispatch_request(
    writer: &mut OwnedWriteHalf,
    req: &ParsedRequest,
    roots: &Arc<ResolvedRoots>,
    store: &Arc<dyn PlayerStore>,
    registry: &Arc<ServerRegistry>,
    campaign: &Arc<crate::campaign_api::CampaignCache>,
) -> io::Result<()> {
    let without_frag = req.target.split('#').next().unwrap_or("");
    let (clean_target, query_str) = match without_frag.split_once('?') {
        Some((p, q)) => (p, q),
        None => (without_frag, ""),
    };
    if req.method == Method::Options {
        let mut buf = Vec::with_capacity(256);
        write_options_ok(&mut buf, req.keep_alive)?;
        return flush_buf_async(writer, &buf).await;
    }
    if clean_target.starts_with("/api/") {
        let mut buf = Vec::with_capacity(1024);
        dispatch_api(
            &mut buf,
            req,
            clean_target,
            query_str,
            roots,
            store,
            registry,
            campaign,
        )
        .await?;
        return flush_buf_async(writer, &buf).await;
    }

    if !matches!(req.method, Method::Get | Method::Head) {
        let mut buf = Vec::with_capacity(256);
        write_text_error(&mut buf, 405, "Method Not Allowed", req.keep_alive)?;
        return flush_buf_async(writer, &buf).await;
    }

    let is_data_req = clean_target.starts_with("/data/");
    let mut data_mask_key_nonce: Option<([u8; 32], [u8; 12])> = None;
    if is_data_req && roots.vault.is_some() {
        let Some(tok) = bearer_token(req) else {
            let mut buf = Vec::with_capacity(256);
            write_text_error(&mut buf, 401, "Unauthorized", req.keep_alive)?;
            return flush_buf_async(writer, &buf).await;
        };
        let tok_owned = tok.to_string();
        let st = Arc::clone(store);
        let authed = tokio::task::spawn_blocking(move || matches!(st.resolve_session(&tok_owned), Ok(Some(_))))
            .await
            .unwrap_or(false);
        if !authed {
            let mut buf = Vec::with_capacity(256);
            write_text_error(&mut buf, 401, "Unauthorized", req.keep_alive)?;
            return flush_buf_async(writer, &buf).await;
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

    let target_owned = req.target.clone();
    let roots_clone = Arc::clone(roots);
    let path_opt = tokio::task::spawn_blocking(move || resolve_request_path(&target_owned, &roots_clone))
        .await
        .ok()
        .flatten();
    let Some(path) = path_opt else {
        let mut buf = Vec::with_capacity(256);
        write_text_error(&mut buf, 404, "Not Found", req.keep_alive)?;
        return flush_buf_async(writer, &buf).await;
    };

    let mut file = match tokio::fs::File::open(&path).await {
        Ok(f) => f,
        Err(_) => {
            let mut buf = Vec::with_capacity(256);
            write_text_error(&mut buf, 404, "Not Found", req.keep_alive)?;
            return flush_buf_async(writer, &buf).await;
        }
    };
    let meta = file.metadata().await?;
    if !meta.is_file() {
        let mut buf = Vec::with_capacity(256);
        write_text_error(&mut buf, 404, "Not Found", req.keep_alive)?;
        return flush_buf_async(writer, &buf).await;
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
        flush_buf_async(writer, head.as_bytes()).await?;
        if req.method == Method::Get {
            stream_exact_bytes_chacha20_async(&mut file, writer, total_len, &key, &nonce).await?;
        }
        return writer.flush().await;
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
                flush_buf_async(writer, head.as_bytes()).await?;
                if req.method == Method::Get {
                    file.seek(SeekFrom::Start(start)).await?;
                    stream_exact_bytes_async(&mut file, writer, len).await?;
                }
                return writer.flush().await;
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
                return flush_buf_async(writer, head.as_bytes()).await;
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
    flush_buf_async(writer, head.as_bytes()).await?;
    if req.method == Method::Get {
        stream_exact_bytes_async(&mut file, writer, total_len).await?;
    }
    writer.flush().await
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

fn write_json<W: Write>(
    writer: &mut W,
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

fn write_json_err<W: Write>(
    writer: &mut W,
    status: u16,
    reason: &str,
    msg: &str,
    keep_alive: bool,
) -> io::Result<()> {
    let body = format!("{{\"error\":\"{}\"}}", escape_json(msg));
    write_json(writer, status, reason, &body, keep_alive, false)
}

fn write_options_ok<W: Write>(writer: &mut W, keep_alive: bool) -> io::Result<()> {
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

fn write_binary_ghost<W: Write>(
    writer: &mut W,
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

fn write_png<W: Write>(
    writer: &mut W,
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

#[allow(clippy::too_many_arguments)]
async fn dispatch_api(
    writer: &mut Vec<u8>,
    req: &ParsedRequest,
    path: &str,
    query: &str,
    roots: &Arc<ResolvedRoots>,
    store: &Arc<dyn PlayerStore>,
    registry: &Arc<ServerRegistry>,
    campaign: &Arc<crate::campaign_api::CampaignCache>,
) -> io::Result<()> {
    let head_only = req.method == Method::Head;

    if path.starts_with("/api/license/")
        || path.starts_with("/api/story/")
        || path.starts_with("/api/campaign_asset/")
        || path.starts_with("/api/campaign/")
        || path.starts_with("/api/i18n/")
        || path.starts_with("/api/content/")
    {
        let method_is_post = req.method == Method::Post;
        let method_is_get_or_head = matches!(req.method, Method::Get | Method::Head);
        let keep_alive = req.keep_alive;
        let path_owned = path.to_string();
        let query_owned = query.to_string();
        let body_owned = req.body.clone();
        let tok_owned = bearer_token(req).map(str::to_string);
        let vfs_opt = roots.vfs.clone();
        let st = Arc::clone(store);
        let camp = Arc::clone(campaign);
        let block_res = tokio::task::spawn_blocking(move || {
            let mut out = Vec::with_capacity(1024);
            let mut progress_updates: Vec<(String, u32, u8, bool)> = Vec::new();
            let handled = crate::campaign_api::try_handle_campaign_route(
                &mut out,
                method_is_post,
                method_is_get_or_head,
                head_only,
                keep_alive,
                &path_owned,
                &query_owned,
                &body_owned,
                tok_owned.as_deref(),
                vfs_opt.as_ref(),
                &st,
                &camp,
                |username, rp, license_level, unlock_all| {
                    if let Some(key) = ServerRegistry::normalize_user_key(username) {
                        progress_updates.push((key, rp, license_level, unlock_all));
                    }
                },
            )?;
            Ok::<(bool, Vec<u8>, Vec<(String, u32, u8, bool)>), io::Error>((
                handled,
                out,
                progress_updates,
            ))
        })
        .await
        .map_err(|e| io::Error::new(ErrorKind::Other, format!("campaign task join: {e}")))??;

        let (handled, out, progress_updates) = block_res;
        for (user_key, rp, license_level, unlock_all) in progress_updates {
            registry
                .update_user_progress(&user_key, rp, Some(license_level), Some(unlock_all))
                .await;
        }
        if handled {
            writer.extend_from_slice(&out);
            return Ok(());
        }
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
        let st = Arc::clone(store);
        let login_res = tokio::task::spawn_blocking(move || {
            st.login_or_register(&username, password.as_deref())
        })
        .await
        .map_err(|e| io::Error::new(ErrorKind::Other, format!("login task: {e}")))?;
        return match login_res {
            Ok(out) => {
                if let Err(reason) = registry
                    .acquire_user_session(&out.profile.username, claim_id)
                    .await
                {
                    // Revoke only this newly minted token (never touches the active session's token).
                    let st2 = Arc::clone(store);
                    let tok_drop = out.token.clone();
                    let _ = tokio::task::spawn_blocking(move || st2.logout_session(&tok_drop)).await;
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
            .or_else(|| query_param(query, "token"))
            .map(str::to_string);
        if let Some(tok) = tok_opt {
            let st = Arc::clone(store);
            if let Ok(Ok(Some(uname))) =
                tokio::task::spawn_blocking(move || st.logout_session(&tok)).await
            {
                if let Some(key) = ServerRegistry::normalize_user_key(&uname) {
                    registry.release_user_session(&key, None).await;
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
            .or_else(|| query_param(query, "token"))
            .map(str::to_string);
        let body_str = String::from_utf8_lossy(&req.body);
        let claim_id = query_param(query, "claim")
            .and_then(percent_decode)
            .or_else(|| json_str(&body_str, "claimId"))
            .map(|s| s.trim().chars().take(64).collect::<String>())
            .filter(|s| !s.is_empty());
        if let Some(tok) = tok_opt {
            let st = Arc::clone(store);
            if let Ok(Ok(Some(profile))) =
                tokio::task::spawn_blocking(move || st.resolve_session(&tok)).await
            {
                if let Some(key) = ServerRegistry::normalize_user_key(&profile.username) {
                    registry.release_user_session(&key, claim_id.as_deref()).await;
                }
            }
        }
        return write_json(writer, 200, "OK", "{\"ok\":true}", req.keep_alive, false);
    }

    if path == "/api/session/claim" && req.method == Method::Post {
        // Acquires or refreshes the per-account loading lease while the client downloads WASM &
        // `.rho` packs on the login loading page, immediately blocking simultaneous 2nd tabs/devices!
        let Some(tok) = bearer_token(req).map(str::to_string) else {
            return write_json_err(writer, 401, "Unauthorized", "missing bearer token", req.keep_alive);
        };
        let body_str = String::from_utf8_lossy(&req.body);
        let Some(claim_id) = json_str(&body_str, "claimId")
            .map(|s| s.trim().chars().take(64).collect::<String>())
            .filter(|s| !s.is_empty())
        else {
            return write_json_err(writer, 400, "Bad Request", "claimId is required", req.keep_alive);
        };
        let st = Arc::clone(store);
        let res = tokio::task::spawn_blocking(move || st.resolve_session(&tok))
            .await
            .map_err(|e| io::Error::new(ErrorKind::Other, format!("claim task: {e}")))?;
        return match res {
            Ok(Some(profile)) => {
                match registry
                    .acquire_user_session(&profile.username, Some(claim_id))
                    .await
                {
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
        let Some(tok) = bearer_token(req).map(str::to_string) else {
            return write_json_err(writer, 401, "Unauthorized", "missing bearer token", req.keep_alive);
        };
        let claim_id = query_param(query, "claim")
            .and_then(percent_decode)
            .map(|s| s.trim().chars().take(64).collect::<String>())
            .filter(|s| !s.is_empty());
        let st = Arc::clone(store);
        let res = tokio::task::spawn_blocking(move || st.resolve_session(&tok))
            .await
            .map_err(|e| io::Error::new(ErrorKind::Other, format!("profile task: {e}")))?;
        return match res {
            Ok(Some(profile)) => {
                if !head_only {
                    if let Some(cid) = claim_id {
                        if let Err(reason) = registry
                            .acquire_user_session(&profile.username, Some(cid))
                            .await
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
        let Some(tok) = bearer_token(req).map(str::to_string) else {
            return write_json_err(writer, 401, "Unauthorized", "missing bearer token", req.keep_alive);
        };
        let body_str = String::from_utf8_lossy(&req.body);
        let kart_id = json_i64(&body_str, "kartId").map(|v| v as i16);
        let kart_folder = json_str(&body_str, "kartFolder");
        let char_name = json_str(&body_str, "charName");
        let st = Arc::clone(store);
        let res = tokio::task::spawn_blocking(move || {
            st.equip_loadout(&tok, kart_id, kart_folder.as_deref(), char_name.as_deref())
        })
        .await
        .map_err(|e| io::Error::new(ErrorKind::Other, format!("equip task: {e}")))?;
        return match res {
            Ok(profile) => write_json(writer, 200, "OK", &profile.to_json(), req.keep_alive, false),
            Err(msg) => {
                let st = if msg == "unauthorized" { (401, "Unauthorized") } else { (400, "Bad Request") };
                write_json_err(writer, st.0, st.1, &msg, req.keep_alive)
            }
        };
    }

    if path == "/api/shop/buy" && req.method == Method::Post {
        let Some(tok) = bearer_token(req).map(str::to_string) else {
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
        let st = Arc::clone(store);
        let res = tokio::task::spawn_blocking(move || {
            st.buy_item(&tok, &item_kind, &item_key, kart_folder.as_deref())
        })
        .await
        .map_err(|e| io::Error::new(ErrorKind::Other, format!("buy task: {e}")))?;
        return match res {
            Ok(profile) => write_json(writer, 200, "OK", &profile.to_json(), req.keep_alive, false),
            Err(msg) => {
                let st = if msg == "unauthorized" { (401, "Unauthorized") } else { (400, "Bad Request") };
                write_json_err(writer, st.0, st.1, &msg, req.keep_alive)
            }
        };
    }

    if path == "/api/runs" && req.method == Method::Post {
        let Some(tok) = bearer_token(req).map(str::to_string) else {
            return write_json_err(writer, 401, "Unauthorized", "missing bearer token", req.keep_alive);
        };
        let st = Arc::clone(store);
        let tok_check = tok.clone();
        let prof_res = tokio::task::spawn_blocking(move || st.resolve_session(&tok_check))
            .await
            .map_err(|e| io::Error::new(ErrorKind::Other, format!("runs auth task: {e}")))?;
        let profile = match prof_res {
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
        let kart_id = json_i64(&body_str, "kartId").unwrap_or(0) as i16;
        let kart_folder = json_str(&body_str, "kartFolder").unwrap_or_else(|| "practice0".to_string());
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
        let st2 = Arc::clone(store);
        let run_res = tokio::task::spawn_blocking(move || st2.submit_run(&tok, run_req))
            .await
            .map_err(|e| io::Error::new(ErrorKind::Other, format!("submit_run task: {e}")))?;
        return match run_res {
            Ok(resp) => {
                if let Some(key) = ServerRegistry::normalize_user_key(&resp.profile.username) {
                    registry
                        .update_user_progress(
                            &key,
                            resp.profile.rp,
                            Some(resp.profile.license_level),
                            Some(resp.profile.unlock_all),
                        )
                        .await;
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
            let entry: Option<(&'static str, bool)> = match asset_name {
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
                let v = Arc::clone(vfs);
                if let Ok(Ok(bytes)) =
                    tokio::task::spawn_blocking(move || v.read(vfs_path)).await
                {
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
                    writer.extend_from_slice(head.as_bytes());
                    if !head_only {
                        writer.extend_from_slice(&bytes);
                    }
                    return Ok(());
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
                    let v = Arc::clone(vfs);
                    let folder_owned = folder.to_string();
                    let found = tokio::task::spawn_blocking(move || {
                        if folder_owned.eq_ignore_ascii_case("random") {
                            for p in [
                                "KartRider/dialog/selectTrackEx/wholeRandom@zz.png",
                                "KartRider/dialog/selectTrackEx/totalRandom@zz.png",
                                "KartRider/stage/common/icon/트랙랜덤_1.png",
                            ] {
                                if let Ok(bytes) = v.read(p) {
                                    return Some(bytes);
                                }
                            }
                            return None;
                        }
                        for name in [
                            "xt_trackCard.png",
                            "xt_trackThumb.png",
                            "xt_minimap.png",
                            "xt_bigmap.png",
                        ] {
                            if let Ok(bytes) = v.read(&format!("KartRider/track/{folder_owned}/{name}")) {
                                return Some(bytes);
                            }
                        }
                        None
                    })
                    .await
                    .ok()
                    .flatten();
                    if let Some(bytes) = found {
                        return write_png(writer, &bytes, req.keep_alive, head_only);
                    }
                }
                return write_json_err(writer, 404, "Not Found", "track preview not found", req.keep_alive);
            }
        }
        if let Some(track_id) = rest.strip_suffix("/leaderboard") {
            if matches!(req.method, Method::Get | Method::Head) {
                let speed = canonical_speed_type(
                    query_param(query, "speed")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(SPEED_CHANNEL_ROOKIE),
                );
                let tok = bearer_token(req).map(str::to_string);
                let tid = track_id.to_string();
                let st = Arc::clone(store);
                let res = tokio::task::spawn_blocking(move || {
                    st.track_leaderboard(tok.as_deref(), &tid, speed, 10)
                })
                .await
                .map_err(|e| io::Error::new(ErrorKind::Other, format!("lb task: {e}")))?;
                return match res {
                    Ok(lb) => write_json(writer, 200, "OK", &lb.to_json(), req.keep_alive, head_only),
                    Err(e) => write_json_err(writer, 500, "Internal Server Error", &e, req.keep_alive),
                };
            }
        }
        if let Some(track_id) = rest.strip_suffix("/ghost") {
            if matches!(req.method, Method::Get | Method::Head) {
                let speed = canonical_speed_type(
                    query_param(query, "speed")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(SPEED_CHANNEL_ROOKIE),
                );
                let target = query_param(query, "target")
                    .and_then(percent_decode)
                    .unwrap_or_else(|| "pb".to_string());
                let tok = bearer_token(req).map(str::to_string);
                let tid = track_id.to_string();
                let st = Arc::clone(store);
                let res = tokio::task::spawn_blocking(move || {
                    st.load_track_ghost(tok.as_deref(), &tid, speed, &target)
                })
                .await
                .map_err(|e| io::Error::new(ErrorKind::Other, format!("ghost task: {e}")))?;
                return match res {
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
        let Some(tok) = bearer_token(req).map(str::to_string) else {
            return write_json_err(writer, 401, "Unauthorized", "missing bearer token", req.keep_alive);
        };
        let st = Arc::clone(store);
        let prof_res = tokio::task::spawn_blocking(move || st.resolve_session(&tok))
            .await
            .map_err(|e| io::Error::new(ErrorKind::Other, format!("ticket task: {e}")))?;
        let profile = match prof_res {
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
        let Some(tok) = bearer_token(req).map(str::to_string) else {
            return write_json_err(writer, 401, "Unauthorized", "missing bearer token", req.keep_alive);
        };
        let st = Arc::clone(store);
        let tok_check = tok.clone();
        let prof_res = tokio::task::spawn_blocking(move || st.resolve_session(&tok_check))
            .await
            .map_err(|e| io::Error::new(ErrorKind::Other, format!("engine auth task: {e}")))?;
        let profile = match prof_res {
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
        let cpk_opt = json_str(&body_str, "cpk").filter(|s| !s.is_empty());
        let vault_arc = Arc::clone(vault);
        let enc_res = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, (u16, &'static str, &'static str)> {
            if let Some(cpk_b64) = cpk_opt {
                let cpk_bytes = base64_decode(&cpk_b64).map_err(|_| (400, "Bad Request", "invalid cpk"))?;
                let client_pk = p256::PublicKey::from_sec1_bytes(&cpk_bytes)
                    .map_err(|_| (400, "Bad Request", "invalid p256 key"))?;
                let server_sk = p256::ecdh::EphemeralSecret::random(&mut OsRng);
                let server_pk_point = server_sk.public_key().to_encoded_point(false);
                let qs = server_pk_point.as_bytes();
                if qs.len() != 65 {
                    return Err((500, "Internal Server Error", "pubkey length"));
                }
                let shared = server_sk.diffie_hellman(&client_pk);
                let aad = format!("{tid}|{cn}|{sn}");
                let mut hasher = Sha256::new();
                hasher.update(shared.raw_secret_bytes());
                hasher.update(b"kr-ecdh-v1|");
                hasher.update(aad.as_bytes());
                let key_bytes: [u8; 32] = hasher.finalize().into();

                let mut iv = [0u8; 12];
                getrandom::getrandom(&mut iv).map_err(|_| (500, "Internal Server Error", "rng error"))?;
                let cipher = Aes256Gcm::new_from_slice(&key_bytes)
                    .map_err(|_| (500, "Internal Server Error", "cipher init"))?;
                let ct = cipher
                    .encrypt(
                        &Nonce::from(iv),
                        Payload {
                            msg: &vault_arc.engine_z,
                            aad: aad.as_bytes(),
                        },
                    )
                    .map_err(|_| (500, "Internal Server Error", "encrypt failed"))?;
                let mut out = Vec::with_capacity(4 + 65 + 12 + ct.len());
                out.extend_from_slice(b"KRW1");
                out.extend_from_slice(qs);
                out.extend_from_slice(&iv);
                out.extend_from_slice(&ct);
                return Ok(out);
            }

            // Plain-HTTP LAN fallback (`KRW2`) when browser disables `crypto.subtle` on non-localhost HTTP.
            let mut seed = [0u8; 32];
            let mut iv = [0u8; 12];
            if getrandom::getrandom(&mut seed).is_err() || getrandom::getrandom(&mut iv).is_err() {
                return Err((500, "Internal Server Error", "rng error"));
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
            let mut ct = (*vault_arc.engine_z).clone();
            chacha20_xor(&key_bytes, &iv, 1, &mut ct);
            let mut out = Vec::with_capacity(4 + 32 + 12 + ct.len());
            out.extend_from_slice(b"KRW2");
            out.extend_from_slice(&seed);
            out.extend_from_slice(&iv);
            out.extend_from_slice(&ct);
            Ok(out)
        })
        .await
        .map_err(|e| io::Error::new(ErrorKind::Other, format!("engine enc task: {e}")))?;
        return match enc_res {
            Ok(out) => write_binary_opaque(writer, &out, req.keep_alive, head_only),
            Err((code, reason, msg)) => write_json_err(writer, code, reason, msg, req.keep_alive),
        };
    }

    if let Some(run_id_str) = path.strip_prefix("/api/ghost/") {
        if matches!(req.method, Method::Get | Method::Head) {
            if let Ok(run_id) = run_id_str.parse::<i64>() {
                let st = Arc::clone(store);
                let res = tokio::task::spawn_blocking(move || st.load_ghost_by_run_id(run_id))
                    .await
                    .map_err(|e| io::Error::new(ErrorKind::Other, format!("ghost id task: {e}")))?;
                return match res {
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

fn write_binary_opaque<W: Write>(
    writer: &mut W,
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

async fn stream_exact_bytes_chacha20_async(
    file: &mut tokio::fs::File,
    writer: &mut OwnedWriteHalf,
    mut remaining: u64,
    key: &[u8; 32],
    nonce: &[u8; 12],
) -> io::Result<()> {
    let mut buf = vec![0u8; IO_CHUNK_BYTES];
    let mut block_counter: u32 = 1;
    let mut ks = [0u8; 64];
    let mut ks_pos: usize = 64;
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        let n = file.read(&mut buf[..to_read]).await?;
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
        tokio::time::timeout(SOCKET_TIMEOUT, writer.write_all(&buf[..n]))
            .await
            .map_err(|_| io::Error::new(ErrorKind::TimedOut, "masked stream write timeout"))??;
        remaining -= n as u64;
    }
    Ok(())
}

async fn stream_exact_bytes_async(
    file: &mut tokio::fs::File,
    writer: &mut OwnedWriteHalf,
    mut remaining: u64,
) -> io::Result<()> {
    let mut buf = vec![0u8; IO_CHUNK_BYTES];
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        let n = file.read(&mut buf[..to_read]).await?;
        if n == 0 {
            break;
        }
        tokio::time::timeout(SOCKET_TIMEOUT, writer.write_all(&buf[..n]))
            .await
            .map_err(|_| io::Error::new(ErrorKind::TimedOut, "file stream write timeout"))??;
        remaining -= n as u64;
    }
    Ok(())
}

fn write_text_error<W: Write>(
    writer: &mut W,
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
            || lower == "engine-worker.js"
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

fn write_session_conflict<W: Write>(
    writer: &mut W,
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

#[cfg(test)]
mod tests {
    use kr_net::packets::NetPacket;
    use kr_net::room::{
        RoomCmd, RoomPhase, RoomServerMsg, RoomSettings, RoomSnapshot, SERVER_SENDER_SLOT,
        SPEED_CHANNEL_L2,
    };
    use kr_net::ws::WsMessage;
    use super::*;
    use kr_net::ws::WsConn;
    use std::io::{Read, Write};
    use std::net::TcpStream;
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
        let start = Instant::now();
        let mut out = Vec::new();
        loop {
            out.clear();
            let closed = conn.try_read_messages(&mut out).unwrap();
            for msg in out.drain(..) {
                if let WsMessage::Text(txt) = msg {
                    if let Some(RoomServerMsg::Snapshot(snap)) = RoomServerMsg::from_json(&txt) {
                        return snap;
                    }
                }
            }
            assert!(!closed, "WS closed before Snapshot arrived");
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "timed out waiting for Snapshot"
            );
            std::thread::sleep(Duration::from_millis(2));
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
                room_name: None,
                password: None,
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
                    room_name: None,
                    password: None,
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
                ..Default::default()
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

        // 5b) Register a slower rival & verify percent-encoded `target=run%3A<id>` returns THAT
        // exact rival's ghost (NOT #1 SpeedKing WR!), and invalid targets return 404 instead of WR!
        let rival_login_body = r#"{"username":"RivalSlow","password":"secret"}"#;
        let rival_login_resp = String::from_utf8(raw_http_request(
            addr,
            &format!(
                "POST /api/auth/login HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{rival_login_body}",
                rival_login_body.len()
            ),
        ))
        .unwrap();
        let rival_token = json_str(&rival_login_resp, "token").expect("rival token");
        let rival_ghost = kr_store::GhostTrack {
            track_id: "northeu_R01".into(),
            speed_type: 0,
            kart_id: 0,
            kart_folder: "practice0".into(),
            char_name: "bazzi".into(),
            rider_name: "RivalSlow".into(),
            finish_time_ms: 95_400,
            samples: vec![kr_store::GhostSample {
                t_ms: 0,
                pos: [5.0, 6.0, 0.0],
                quat: [0.0, 0.0, 0.0, 1.0],
                speed_kmh: 90.0,
                steer: 0.0,
                flags: kr_store::GHOST_FLAG_GROUNDED,
                lap: 1,
                ..Default::default()
            }],
        };
        let rival_b64 = kr_store::base64_encode(&rival_ghost.encode_compressed().unwrap());
        let rival_run_body = format!(
            "{{\"trackId\":\"northeu_R01\",\"mode\":\"time_attack\",\"speedType\":0,\"kartId\":0,\"kartFolder\":\"practice0\",\"charName\":\"bazzi\",\"finishTimeMs\":95400,\"lapSplitsMs\":[47000,95400],\"rank\":2,\"ghostB64\":\"{rival_b64}\"}}"
        );
        let rival_run_resp = String::from_utf8(raw_http_request(
            addr,
            &format!(
                "POST /api/runs HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {rival_token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{rival_run_body}",
                rival_run_body.len()
            ),
        ))
        .unwrap();
        assert!(rival_run_resp.starts_with("HTTP/1.1 200 OK\r\n"), "{rival_run_resp}");
        let rival_run_id = kr_store::json_i64(&rival_run_resp, "runId").expect("rival runId");

        let encoded_resp = raw_http_request(
            addr,
            &format!(
                "GET /api/tracks/northeu_R01/ghost?speed=0&target=run%3A{rival_run_id} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
            ),
        );
        let enc_hdr_end = encoded_resp
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .unwrap();
        let enc_hdr_txt = String::from_utf8_lossy(&encoded_resp[..enc_hdr_end]);
        assert!(enc_hdr_txt.starts_with("HTTP/1.1 200 OK\r\n"), "{enc_hdr_txt}");
        let decoded_rival =
            kr_store::GhostTrack::decode_compressed(&encoded_resp[enc_hdr_end + 4..]).unwrap();
        assert_eq!(decoded_rival.rider_name, "RivalSlow");
        assert_eq!(decoded_rival.finish_time_ms, 95_400);
        assert_eq!(decoded_rival.char_name, "bazzi");

        let bad_target_resp = String::from_utf8(raw_http_request(
            addr,
            &format!(
                "GET /api/tracks/northeu_R01/ghost?speed=0&target=unknown_target HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
            ),
        ))
        .unwrap();
        assert!(bad_target_resp.starts_with("HTTP/1.1 404 "), "{bad_target_resp}");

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
                room_name: None,
                password: None,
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
                    room_name: None,
                    password: None,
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
                room_name: None,
                password: None,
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
                    room_name: None,
                    password: None,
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
                room_name: None,
                password: None,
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
                    room_name: None,
                    password: None,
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
                room_name: None,
                password: None,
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
                    room_name: None,
                    password: None,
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
        let data_dir = kr_rho::default_data_dir();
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

        // 3b) Multi-language JSON-driven endpoints (`?lang=en` + `/api/i18n/ui?lang=en|zh-CN`)
        for (lang_q, expect_map, expect_village) in [("en", "MAP", "Village"), ("zh-CN", "地图", "城镇")] {
            let resp = String::from_utf8(raw_http_request(
                addr,
                &format!("GET /api/i18n/ui?lang={lang_q} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"),
            ))
            .unwrap();
            assert!(resp.starts_with("HTTP/1.1 200 OK\r\n"));
            let (_, body) = resp.split_once("\r\n\r\n").expect("http body");
            let parsed = kr_store::JsonValue::parse(body)
                .unwrap_or_else(|e| panic!("/api/i18n/ui?lang={lang_q} returned invalid JSON: {e}"));
            assert_eq!(parsed.get_str("lang"), Some(lang_q));
            assert_eq!(
                parsed.get("strings").and_then(|s| s.get_str("campaign.map")),
                Some(expect_map)
            );
            assert!(
                parsed
                    .get("strings")
                    .and_then(|s| s.get_str("campaign.ep_tag"))
                    .is_some()
            );
            assert_eq!(
                parsed.get("themes").and_then(|t| t.get_str("village")),
                Some(expect_village)
            );
        }

        let lic_en = String::from_utf8(raw_http_request(
            addr,
            &format!("GET /api/license/catalog?lang=en HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {tok}\r\nConnection: close\r\n\r\n"),
        ))
        .unwrap();
        assert!(lic_en.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(lic_en.contains("\"lang\":\"en\"") && lic_en.contains("Novice Driving Practice"));

        let ep_en = String::from_utf8(raw_http_request(
            addr,
            &format!("GET /api/story/episode?chapter=chapter1&step=1&lang=en HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {tok}\r\nConnection: close\r\n\r\n"),
        ))
        .unwrap();
        assert!(ep_en.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(ep_en.contains("\"lang\":\"en\"") && !ep_en.contains("初来乍到"));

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
            let body = &raw[hend + 4..];
            if hdr.contains("Content-Type: image/jpeg") {
                assert!(body.starts_with(b"\xFF\xD8\xFF"), "{url} must return valid JPEG");
            } else {
                assert!(hdr.contains("Content-Type: image/png"), "{url}: {hdr}");
                assert!(body.starts_with(b"\x89PNG\r\n\x1a\n"), "{url} must return valid PNG");
            }
        }

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn websocket_speed_channel_license_gating_enforced_strictly() {
        let data_dir = kr_rho::default_data_dir();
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
                    room_name: None,
                    password: None,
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
                    room_name: None,
                    password: None,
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
                    room_name: None,
                    password: None,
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
                    room_name: None,
                    password: None,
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

    #[test]
    fn slow_lagging_client_drops_stale_relay_packets_without_blocking_other_racers() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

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
        std::thread::spawn(move || serve_listener_with_workers(listener, roots, store, 4));

        let ws_url = format!("ws://{addr}/ws");
        let mut host = WsConn::connect(&ws_url).unwrap();
        let mut fast = WsConn::connect(&ws_url).unwrap();
        let mut lagging = WsConn::connect(&ws_url).unwrap();

        host.send_text(
            &RoomCmd::CreateOrJoin {
                room_code: Some("LAG01".into()),
                name: "HostRacer".into(),
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
                room_name: None,
                password: None,
            }
            .to_json(),
        )
        .unwrap();
        let h_init = recv_snapshot(&mut host);
        assert_eq!(h_init.you_slot, 0);

        for (conn, name) in [(&mut fast, "FastRacer"), (&mut lagging, "LagRacer")] {
            conn.send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("LAG01".into()),
                    name: name.into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                    room_name: None,
                    password: None,
                }
                .to_json(),
            )
            .unwrap();
        }
        // Drain initial join snapshots until all 3 players are seated in LAG01.
        let wait_3 = |conn: &mut WsConn| {
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut buf = Vec::new();
            while Instant::now() < deadline {
                buf.clear();
                let _ = conn.try_read_messages(&mut buf).unwrap();
                for msg in buf.drain(..) {
                    if let WsMessage::Text(txt) = msg {
                        if let Some(RoomServerMsg::Snapshot(snap)) = RoomServerMsg::from_json(&txt) {
                            if snap.members.len() == 3 {
                                return;
                            }
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            panic!("timed out waiting for 3 players in room LAG01");
        };
        wait_3(&mut host);
        wait_3(&mut fast);
        wait_3(&mut lagging);

        // `fast` drains continuously on its own thread; `lagging` intentionally stops reading
        // completely so its TCP receive/send buffers and per-client bounded relay queue saturate.
        const TOTAL_FRAMES: usize = 240;
        const PAYLOAD_BYTES: usize = 16 * 1024; // ~3.9 MiB total -> guaranteed TCP backpressure
        let fast_rx_count = Arc::new(AtomicUsize::new(0));
        let fast_got_chat = Arc::new(AtomicBool::new(false));
        let fast_rx_clone = Arc::clone(&fast_rx_count);
        let fast_chat_clone = Arc::clone(&fast_got_chat);

        let fast_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let mut expected_seq = 0u32;
            let deadline = Instant::now() + Duration::from_secs(10);
            while Instant::now() < deadline {
                buf.clear();
                let closed = fast.try_read_messages(&mut buf).unwrap();
                assert!(!closed, "fast client disconnected unexpectedly");
                for msg in buf.drain(..) {
                    match msg {
                        WsMessage::Binary(raw) => {
                            if let Some((slot, payload)) = kr_net::room::unpack_relay_frame(&raw) {
                                assert_eq!(slot, 0);
                                assert_eq!(payload.len(), PAYLOAD_BYTES);
                                let seq = u32::from_le_bytes(payload[..4].try_into().unwrap());
                                assert_eq!(seq, expected_seq, "fast racer missed/reordered frame");
                                expected_seq += 1;
                                fast_rx_clone.store(expected_seq as usize, Ordering::Release);
                            }
                        }
                        WsMessage::Text(txt) => {
                            if let Some(RoomServerMsg::Chat { text, .. }) =
                                RoomServerMsg::from_json(&txt)
                            {
                                if text == "no-hol-block" {
                                    fast_chat_clone.store(true, Ordering::Release);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if fast_rx_clone.load(Ordering::Acquire) >= TOTAL_FRAMES
                    && fast_chat_clone.load(Ordering::Acquire)
                {
                    break;
                }
                std::thread::sleep(Duration::from_micros(250));
            }
        });

        let burst_start = Instant::now();
        let mut payload = vec![0xA5u8; PAYLOAD_BYTES];
        for seq in 0..TOTAL_FRAMES {
            payload[..4].copy_from_slice(&(seq as u32).to_le_bytes());
            host.send_binary(&payload).unwrap();
            // Pace gently to `fast`'s drain rate so `fast` never overflows its own 32-frame queue,
            // while `lagging` reads nothing and hits full kernel + channel backpressure.
            let pace_deadline = Instant::now() + Duration::from_secs(5);
            while seq + 1 > fast_rx_count.load(Ordering::Acquire) + 12 {
                assert!(
                    Instant::now() < pace_deadline,
                    "fast racer stalled at {}/{TOTAL_FRAMES} (lagging client blocked room!)",
                    fast_rx_count.load(Ordering::Acquire)
                );
                std::thread::sleep(Duration::from_micros(500));
            }
        }

        // Send a reliable Chat control message immediately after the relay burst.
        host.send_text(
            &RoomCmd::Chat {
                text: "no-hol-block".into(),
            }
            .to_json(),
        )
        .unwrap();

        fast_thread.join().unwrap();
        let burst_elapsed = burst_start.elapsed();
        assert_eq!(
            fast_rx_count.load(Ordering::Acquire),
            TOTAL_FRAMES,
            "fast racer must receive all {TOTAL_FRAMES} relay packets"
        );
        assert!(
            fast_got_chat.load(Ordering::Acquire),
            "fast racer must receive post-burst reliable Chat without HOL blocking"
        );
        assert!(
            burst_elapsed < Duration::from_secs(5),
            "burst took too long ({burst_elapsed:?}), lagging peer may have stalled room"
        );

        // Now let `lagging` finally drain its socket: it MUST have dropped stale relay packets
        // rather than stalling the server, AND still receive the prioritized reliable Chat!
        let mut lag_binary_count = 0usize;
        let mut lag_got_chat = false;
        let mut last_activity = Instant::now();
        let drain_deadline = Instant::now() + Duration::from_secs(4);
        let mut buf = Vec::new();
        while Instant::now() < drain_deadline {
            buf.clear();
            let closed = lagging.try_read_messages(&mut buf).unwrap();
            if !buf.is_empty() {
                last_activity = Instant::now();
                for msg in buf.drain(..) {
                    match msg {
                        WsMessage::Binary(raw) => {
                            if kr_net::room::unpack_relay_frame(&raw).is_some() {
                                lag_binary_count += 1;
                            }
                        }
                        WsMessage::Text(txt) => {
                            if let Some(RoomServerMsg::Chat { text, .. }) =
                                RoomServerMsg::from_json(&txt)
                            {
                                if text == "no-hol-block" {
                                    lag_got_chat = true;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            if closed || (lag_got_chat && last_activity.elapsed() > Duration::from_millis(150)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }

        assert!(
            lag_binary_count < TOTAL_FRAMES,
            "expected lagging client to drop stale relay packets under backpressure, but it received {lag_binary_count}/{TOTAL_FRAMES}"
        );
        assert!(
            lag_got_chat,
            "lagging client must still receive prioritized reliable Chat control frame once drained"
        );

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn independent_rooms_run_concurrently_across_tokio_workers() {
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
        // Explicitly exercise a 16-worker Tokio runtime matching 16-core multi-room scheduling.
        std::thread::spawn(move || serve_listener_with_workers(listener, roots, store, 16));

        const NUM_ROOMS: usize = 16;
        const FRAMES_PER_DIR: u32 = 40;
        let start = Instant::now();
        let mut handles = Vec::with_capacity(NUM_ROOMS);

        for room_idx in 0..NUM_ROOMS {
            let ws_url = format!("ws://{addr}/ws");
            handles.push(std::thread::spawn(move || {
                let code = format!("CORE{room_idx:02}");
                let mut host = WsConn::connect(&ws_url).unwrap();
                let mut guest = WsConn::connect(&ws_url).unwrap();

                host.send_text(
                    &RoomCmd::CreateOrJoin {
                        room_code: Some(code.clone()),
                        name: format!("Host{room_idx}"),
                        kart_id: 114,
                        kart_folder: "cotton7".into(),
                        char_name: "dao".into(),
                        room_name: None,
                        password: None,
                    }
                    .to_json(),
                )
                .unwrap();
                let h0 = recv_snapshot(&mut host);
                assert_eq!(h0.room_code, code);
                assert_eq!(h0.you_slot, 0);

                guest
                    .send_text(
                        &RoomCmd::CreateOrJoin {
                            room_code: Some(code.clone()),
                            name: format!("Guest{room_idx}"),
                            kart_id: 114,
                            kart_folder: "cotton7".into(),
                            char_name: "bazzi".into(),
                            room_name: None,
                            password: None,
                        }
                        .to_json(),
                    )
                    .unwrap();
                let g1 = recv_snapshot(&mut guest);
                assert_eq!(g1.room_code, code);
                assert_eq!(g1.you_slot, 1);
                assert_eq!(g1.members.len(), 2);
                let _ = recv_snapshot(&mut host);

                // Bidirectional telemetry relay + room-scoped chat isolated to this room actor.
                let mut host_got = 0u32;
                let mut guest_got = 0u32;
                let mut host_chat = false;
                let mut guest_chat = false;
                let expected_chat = format!("hello-from-room-{room_idx}");
                let mut h_buf = Vec::new();
                let mut g_buf = Vec::new();

                for seq in 0..FRAMES_PER_DIR {
                    let mut hp = [0u8; 32];
                    hp[0] = room_idx as u8;
                    hp[1] = 0;
                    hp[4..8].copy_from_slice(&seq.to_le_bytes());
                    host.send_binary(&hp).unwrap();

                    let mut gp = [0u8; 32];
                    gp[0] = room_idx as u8;
                    gp[1] = 1;
                    gp[4..8].copy_from_slice(&seq.to_le_bytes());
                    guest.send_binary(&gp).unwrap();

                    // Drain as we send so neither peer overflows its 32-frame bounded queue.
                    let step_deadline = Instant::now() + Duration::from_secs(3);
                    while (guest_got <= seq || host_got <= seq) && Instant::now() < step_deadline {
                        g_buf.clear();
                        let _ = guest.try_read_messages(&mut g_buf).unwrap();
                        for m in g_buf.drain(..) {
                            if let WsMessage::Binary(raw) = m {
                                if let Some((slot, body)) = kr_net::room::unpack_relay_frame(&raw) {
                                    assert_eq!(slot, 0, "room {code} wrong sender slot");
                                    assert_eq!(
                                        body[0], room_idx as u8,
                                        "cross-room packet leak into {code}!"
                                    );
                                    guest_got += 1;
                                }
                            }
                        }
                        h_buf.clear();
                        let _ = host.try_read_messages(&mut h_buf).unwrap();
                        for m in h_buf.drain(..) {
                            if let WsMessage::Binary(raw) = m {
                                if let Some((slot, body)) = kr_net::room::unpack_relay_frame(&raw) {
                                    assert_eq!(slot, 1, "room {code} wrong sender slot");
                                    assert_eq!(
                                        body[0], room_idx as u8,
                                        "cross-room packet leak into {code}!"
                                    );
                                    host_got += 1;
                                }
                            }
                        }
                        if guest_got <= seq || host_got <= seq {
                            std::thread::sleep(Duration::from_micros(250));
                        }
                    }
                }
                assert_eq!(guest_got, FRAMES_PER_DIR, "room {code} guest missing frames");
                assert_eq!(host_got, FRAMES_PER_DIR, "room {code} host missing frames");

                host.send_text(
                    &RoomCmd::Chat {
                        text: expected_chat.clone(),
                    }
                    .to_json(),
                )
                .unwrap();
                let chat_deadline = Instant::now() + Duration::from_secs(3);
                while (!host_chat || !guest_chat) && Instant::now() < chat_deadline {
                    h_buf.clear();
                    let _ = host.try_read_messages(&mut h_buf).unwrap();
                    for m in h_buf.drain(..) {
                        if let WsMessage::Text(txt) = m {
                            if let Some(RoomServerMsg::Chat { text, .. }) =
                                RoomServerMsg::from_json(&txt)
                            {
                                assert_eq!(text, expected_chat, "cross-room chat leak!");
                                host_chat = true;
                            }
                        }
                    }
                    g_buf.clear();
                    let _ = guest.try_read_messages(&mut g_buf).unwrap();
                    for m in g_buf.drain(..) {
                        if let WsMessage::Text(txt) = m {
                            if let Some(RoomServerMsg::Chat { text, .. }) =
                                RoomServerMsg::from_json(&txt)
                            {
                                assert_eq!(text, expected_chat, "cross-room chat leak!");
                                guest_chat = true;
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                assert!(host_chat && guest_chat, "room {code} missed isolated chat");

                host.send_text(&RoomCmd::LeaveRoom.to_json()).unwrap();
                guest.send_text(&RoomCmd::LeaveRoom.to_json()).unwrap();
            }));
        }

        for h in handles {
            h.join().unwrap();
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "16 concurrent rooms took too long: {:?}",
            start.elapsed()
        );

        // Verify all 16 independent room actors cleaned up and deregistered from ServerRegistry.
        let mut obs = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        let cleanup_deadline = Instant::now() + Duration::from_secs(3);
        let mut empty_verified = false;
        let mut obs_buf = Vec::new();
        while Instant::now() < cleanup_deadline {
            obs.send_text(&RoomCmd::ListRooms.to_json()).unwrap();
            std::thread::sleep(Duration::from_millis(15));
            obs_buf.clear();
            let _ = obs.try_read_messages(&mut obs_buf).unwrap();
            for msg in obs_buf.drain(..) {
                if let WsMessage::Text(txt) = msg {
                    if let Some(RoomServerMsg::RoomList { rooms }) = RoomServerMsg::from_json(&txt)
                    {
                        if rooms.is_empty() {
                            empty_verified = true;
                            break;
                        }
                    }
                }
            }
            if empty_verified {
                break;
            }
        }
        assert!(
            empty_verified,
            "expected all 16 room actors to exit and deregister cleanly"
        );

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn random_track_authoritative_resolution_and_4mode_normalization() {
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

        let mut host = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        host.send_text(
            &RoomCmd::CreateOrJoin {
                room_code: Some("RAND01".into()),
                name: "HostRand".into(),
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
                room_name: None,
                password: None,
            }
            .to_json(),
        )
        .unwrap();
        let snap0 = recv_snapshot(&mut host);
        let code = snap0.room_code.clone();

        let mut guest = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        guest
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some(code),
                    name: "GuestRand".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                    room_name: None,
                    password: None,
                }
                .to_json(),
            )
            .unwrap();
        let _ = recv_snapshot(&mut guest);
        let _ = recv_snapshot(&mut host);

        // 1) Sending legacy "time" mode normalizes to "speed", and track_id "random" persists in Lobby!
        host.send_text(
            &RoomCmd::UpdateSettings(RoomSettings {
                track_id: "random".into(),
                mode: "time".into(),
                speed_type: 0,
                ai_count: 0,
            })
            .to_json(),
        )
        .unwrap();
        let s_host = recv_snapshot(&mut host);
        let s_guest = recv_snapshot(&mut guest);
        assert_eq!(s_host.settings.mode, "speed");
        assert_eq!(s_host.settings.track_id, "random");
        assert_eq!(s_guest.settings.track_id, "random");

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
        let _ = recv_snapshot(&mut guest);

        // 2) StartRace authoritatively resolves "random" to the EXACT SAME concrete Speed track for both!
        host.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        let load_h = recv_snapshot(&mut host);
        let load_g = recv_snapshot(&mut guest);
        assert_eq!(load_h.phase, RoomPhase::Loading);
        assert_ne!(load_h.settings.track_id, "random");
        assert_eq!(
            load_h.settings.track_id, load_g.settings.track_id,
            "all players in the room MUST load the exact same server-resolved random track!"
        );

        // 3) Returning to Lobby restores "random" automatically!
        host.send_text(&RoomCmd::ReturnToLobby.to_json()).unwrap();
        let back_h = recv_snapshot(&mut host);
        let back_g = recv_snapshot(&mut guest);
        assert_eq!(back_h.phase, RoomPhase::Lobby);
        assert_eq!(back_h.settings.track_id, "random");
        assert_eq!(back_g.settings.track_id, "random");

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn late_joiner_can_enter_in_progress_room_wait_and_join_next_round() {
        let base = std::env::temp_dir().join(format!(
            "kr_web_late_join_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let web_root = base.join("web");
        let data_root = base.join("data");
        fs::create_dir_all(&web_root).unwrap();
        fs::create_dir_all(&data_root).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: None,
            vault: None,
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        std::thread::spawn(move || serve_listener(listener, roots, store));

        let mut host = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        host.send_text(
            &RoomCmd::CreateOrJoin {
                room_code: Some("LATE01".into()),
                name: "HostA".into(),
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
                room_name: None,
                password: None,
            }
            .to_json(),
        )
        .unwrap();
        let snap0 = recv_snapshot(&mut host);
        let code = snap0.room_code.clone();

        let mut guest = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        guest
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some(code.clone()),
                    name: "GuestB".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                    room_name: None,
                    password: None,
                }
                .to_json(),
            )
            .unwrap();
        let _ = recv_snapshot(&mut guest);
        let _ = recv_snapshot(&mut host);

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
        let _ = recv_snapshot(&mut guest);

        // Start Round 1 (`Loading` with HostA & GuestB).
        host.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        let load_h = recv_snapshot(&mut host);
        let load_g = recv_snapshot(&mut guest);
        assert_eq!(load_h.phase, RoomPhase::Loading);
        assert_eq!(load_h.active_racer_count(), 2);
        assert!(load_h.local_in_active_race());
        assert!(load_g.local_in_active_race());
        let rid1 = load_h.race_id;

        // 1) WaiterC joins while the room is in `Loading`!
        let mut waiter_c = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        waiter_c
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some(code.clone()),
                    name: "WaiterC".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dizni".into(),
                    room_name: None,
                    password: None,
                }
                .to_json(),
            )
            .unwrap();
        let snap_wc = recv_snapshot(&mut waiter_c);
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);
        assert_eq!(snap_wc.phase, RoomPhase::Loading);
        assert_eq!(snap_wc.members.len(), 3);
        assert_eq!(snap_wc.active_racer_count(), 2);
        assert!(!snap_wc.local_in_active_race());
        assert!(snap_wc.is_waiting_for_match());

        // 2) HostA + GuestB report loaded -> transitions to Racing WITHOUT waiting on WaiterC!
        host.send_text(&RoomCmd::ReportLoaded { race_id: rid1 }.to_json())
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);
        let _ = recv_snapshot(&mut waiter_c);
        guest
            .send_text(&RoomCmd::ReportLoaded { race_id: rid1 }.to_json())
            .unwrap();
        let race_h = recv_snapshot(&mut host);
        let race_g = recv_snapshot(&mut guest);
        let race_wc = recv_snapshot(&mut waiter_c);
        assert_eq!(race_h.phase, RoomPhase::Racing);
        assert_eq!(race_g.phase, RoomPhase::Racing);
        assert_eq!(race_wc.phase, RoomPhase::Racing);
        assert!(race_h.local_in_active_race());
        assert!(race_wc.is_waiting_for_match());

        // 3) WaiterD joins mid-race (`Racing`) and pre-toggles READY for the next round!
        let mut waiter_d = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        waiter_d
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some(code.clone()),
                    name: "WaiterD".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "marid".into(),
                    room_name: None,
                    password: None,
                }
                .to_json(),
            )
            .unwrap();
        let snap_wd = recv_snapshot(&mut waiter_d);
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);
        let _ = recv_snapshot(&mut waiter_c);
        assert_eq!(snap_wd.phase, RoomPhase::Racing);
        assert_eq!(snap_wd.members.len(), 4);
        assert_eq!(snap_wd.active_racer_count(), 2);
        assert!(snap_wd.is_waiting_for_match());

        waiter_d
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
        let _ = recv_snapshot(&mut guest);
        let _ = recv_snapshot(&mut waiter_c);
        let snap_wd_ready = recv_snapshot(&mut waiter_d);
        assert!(snap_wd_ready.local_member().unwrap().ready);

        // 4) Active racer binary relay goes to active peers ONLY (not waiting players),
        //    and binary frames from a waiting player are ignored!
        host.send_binary(b"RACE_PKT_1").unwrap();
        waiter_d.send_binary(b"SPOOF_WAIT").unwrap();
        let mut guest_got_race = false;
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline && !guest_got_race {
            let mut msgs = Vec::new();
            let _ = guest.try_read_messages(&mut msgs);
            for m in msgs {
                if let WsMessage::Binary(frame) = m {
                    let (sender_slot, payload) = kr_net::room::unpack_relay_frame(&frame).unwrap();
                    assert_ne!(payload, b"SPOOF_WAIT", "waiting player binary must not relay");
                    if sender_slot == race_h.you_slot && payload == b"RACE_PKT_1" {
                        guest_got_race = true;
                    }
                }
            }
            if !guest_got_race {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        assert!(guest_got_race, "active peer must receive relay frame");
        std::thread::sleep(Duration::from_millis(60));
        let mut wd_msgs = Vec::new();
        let _ = waiter_d.try_read_messages(&mut wd_msgs);
        assert!(
            !wd_msgs.iter().any(|m| matches!(m, WsMessage::Binary(_))),
            "waiting player must not receive live race binary frames"
        );

        // 5) HostA + GuestB finish Round 1 -> room returns to Lobby WITHOUT waiting on WaiterC/D,
        //    GuestB (faster) becomes owner, and WaiterD keeps pre-selected READY = true!
        guest
            .send_text(
                &RoomCmd::ReportFinished {
                    race_id: rid1,
                    finish_time_ms: 48_000,
                }
                .to_json(),
            )
            .unwrap();
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);
        let _ = recv_snapshot(&mut waiter_c);
        let _ = recv_snapshot(&mut waiter_d);

        host.send_text(
            &RoomCmd::ReportFinished {
                race_id: rid1,
                finish_time_ms: 51_000,
            }
            .to_json(),
        )
        .unwrap();
        // Wait until room settles back to Lobby (~2.5s settle delay).
        let wait_lobby = |conn: &mut WsConn| -> RoomSnapshot {
            let dl = Instant::now() + Duration::from_secs(8);
            while Instant::now() < dl {
                let mut msgs = Vec::new();
                let _ = conn.try_read_messages(&mut msgs);
                for m in msgs {
                    if let WsMessage::Text(t) = m {
                        if let Some(RoomServerMsg::Snapshot(s)) = RoomServerMsg::from_json(&t) {
                            if s.phase == RoomPhase::Lobby {
                                return s;
                            }
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("timed out waiting for Lobby snapshot after active racers finished");
        };
        let lobby_g = wait_lobby(&mut guest);
        let lobby_h = wait_lobby(&mut host);
        let lobby_wc = wait_lobby(&mut waiter_c);
        let lobby_wd = wait_lobby(&mut waiter_d);
        assert_eq!(lobby_g.owner_slot, lobby_g.you_slot);
        assert!(lobby_wd.local_member().unwrap().ready, "WaiterD pre-READY must persist");
        assert!(!lobby_wc.local_member().unwrap().ready);
        assert!(!lobby_h.local_member().unwrap().ready);

        // 6) Remaining guests press READY -> Round 2 starts with ALL 4 players `in_race == true`!
        let ready_json = RoomCmd::UpdateMember {
            name: None,
            kart_id: None,
            kart_folder: None,
            char_name: None,
            ready: Some(true),
            team: None,
        }
        .to_json();
        host.send_text(&ready_json).unwrap();
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);
        let _ = recv_snapshot(&mut waiter_c);
        let _ = recv_snapshot(&mut waiter_d);

        waiter_c.send_text(&ready_json).unwrap();
        let _ = recv_snapshot(&mut host);
        let _ = recv_snapshot(&mut guest);
        let _ = recv_snapshot(&mut waiter_c);
        let _ = recv_snapshot(&mut waiter_d);
        guest.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        let r2_h = recv_snapshot(&mut host);
        let r2_g = recv_snapshot(&mut guest);
        let r2_wc = recv_snapshot(&mut waiter_c);
        let r2_wd = recv_snapshot(&mut waiter_d);
        assert_eq!(r2_g.phase, RoomPhase::Loading);
        assert_eq!(r2_g.race_id, rid1 + 1);
        assert_eq!(r2_g.active_racer_count(), 4);
        assert!(r2_h.local_in_active_race());
        assert!(r2_g.local_in_active_race());
        assert!(r2_wc.local_in_active_race());
        assert!(r2_wd.local_in_active_race());

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn late_joiner_recovers_if_all_racers_leave_and_full_in_progress_room_rejects() {
        let base = std::env::temp_dir().join(format!(
            "kr_web_late_leave_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let web_root = base.join("web");
        let data_root = base.join("data");
        fs::create_dir_all(&web_root).unwrap();
        fs::create_dir_all(&data_root).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: None,
            vault: None,
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        std::thread::spawn(move || serve_listener(listener, roots, store));

        // Part A: Solo host starts race, waiter joins, host leaves -> room aborts cleanly to Lobby!
        let mut host = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        host.send_text(
            &RoomCmd::CreateOrJoin {
                room_code: Some("SOLO01".into()),
                name: "SoloHost".into(),
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
                room_name: None,
                password: None,
            }
            .to_json(),
        )
        .unwrap();
        let _ = recv_snapshot(&mut host);
        host.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        let load_h = recv_snapshot(&mut host);
        host.send_text(&RoomCmd::ReportLoaded { race_id: load_h.race_id }.to_json())
            .unwrap();
        let race_h = recv_snapshot(&mut host);
        assert_eq!(race_h.phase, RoomPhase::Racing);

        let mut waiter = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        waiter
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("SOLO01".into()),
                    name: "SoloWaiter".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                    room_name: None,
                    password: None,
                }
                .to_json(),
            )
            .unwrap();
        let w_snap = recv_snapshot(&mut waiter);
        let _ = recv_snapshot(&mut host);
        assert!(w_snap.is_waiting_for_match());

        host.send_text(&RoomCmd::LeaveRoom.to_json()).unwrap();
        let w_after = recv_snapshot(&mut waiter);
        assert_eq!(w_after.phase, RoomPhase::Lobby);
        assert_eq!(w_after.owner_slot, w_after.you_slot);
        assert!(w_after.local_member().unwrap().is_owner);
        assert!(w_after.local_member().unwrap().ready);

        // Part B: Fill all 8 slots while Racing; 9th player MUST be rejected as full!
        waiter.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        let load_w = recv_snapshot(&mut waiter);
        waiter
            .send_text(&RoomCmd::ReportLoaded { race_id: load_w.race_id }.to_json())
            .unwrap();
        let _ = recv_snapshot(&mut waiter);

        let mut extras = Vec::new();
        for i in 1..8usize {
            let mut c = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
            c.send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("SOLO01".into()),
                    name: format!("Extra{i}"),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                    room_name: None,
                    password: None,
                }
                .to_json(),
            )
            .unwrap();
            let s = recv_snapshot(&mut c);
            assert!(s.is_waiting_for_match());
            assert_eq!(s.members.len(), i + 1);
            extras.push(c);
        }

        let mut ninth = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        ninth
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("SOLO01".into()),
                    name: "Ninth".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                    room_name: None,
                    password: None,
                }
                .to_json(),
            )
            .unwrap();
        let dl = Instant::now() + Duration::from_secs(3);
        let mut err_msg = None;
        while Instant::now() < dl && err_msg.is_none() {
            let mut msgs = Vec::new();
            let _ = ninth.try_read_messages(&mut msgs);
            for m in msgs {
                if let WsMessage::Text(t) = m {
                    if let Some(RoomServerMsg::Error { message }) = RoomServerMsg::from_json(&t) {
                        err_msg = Some(message);
                        break;
                    }
                }
            }
            if err_msg.is_none() {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        assert!(
            err_msg.as_deref().is_some_and(|e| e.contains("full")),
            "9th player should be rejected as full, got: {err_msg:?}"
        );

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn room_custom_name_and_password_enforcement_and_owner_updates() {
        let base = std::env::temp_dir().join(format!(
            "kr_room_pw_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let web_root = base.join("web");
        let data_root = base.join("data");
        fs::create_dir_all(&web_root).unwrap();
        fs::create_dir_all(&data_root).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: None,
            vault: None,
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        std::thread::spawn(move || serve_listener(listener, roots, store));

        let recv_error = |conn: &mut WsConn| -> String {
            let dl = Instant::now() + Duration::from_secs(3);
            while Instant::now() < dl {
                let mut msgs = Vec::new();
                let _ = conn.try_read_messages(&mut msgs);
                for m in msgs {
                    if let WsMessage::Text(t) = m {
                        if let Some(RoomServerMsg::Error { message }) = RoomServerMsg::from_json(&t)
                        {
                            return message;
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("timed out waiting for RoomServerMsg::Error");
        };

        let recv_room_list = |conn: &mut WsConn,
                              want_code: &str|
         -> (Vec<kr_net::room::RoomListing>, String) {
            let dl = Instant::now() + Duration::from_secs(3);
            while Instant::now() < dl {
                let mut msgs = Vec::new();
                let _ = conn.try_read_messages(&mut msgs);
                for m in msgs {
                    if let WsMessage::Text(t) = m {
                        if let Some(RoomServerMsg::RoomList { rooms }) =
                            RoomServerMsg::from_json(&t)
                        {
                            if rooms.iter().any(|r| r.room_code == want_code) {
                                return (rooms, t);
                            }
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("timed out waiting for RoomList containing {want_code}");
        };

        // 1) Host creates a password-protected room with a custom bilingual room name.
        let mut host = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        let mut lobby = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        host.send_text(
            &RoomCmd::CreateOrJoin {
                room_code: Some("LOCK77".into()),
                name: "HostDao".into(),
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
                room_name: Some("城镇高速 VIP".into()),
                password: Some("kart99".into()),
            }
            .to_json(),
        )
        .unwrap();
        let h_snap = recv_snapshot(&mut host);
        assert_eq!(h_snap.room_code, "LOCK77");
        assert_eq!(h_snap.room_name, "城镇高速 VIP");
        assert!(h_snap.has_password);
        assert!(
            !h_snap.to_json().contains("kart99"),
            "RoomSnapshot JSON must NEVER expose plaintext password"
        );

        // Lobby client sees custom room_name & has_password=true, with zero plaintext password leak!
        lobby.send_text(&RoomCmd::ListRooms.to_json()).unwrap();
        let (rooms, raw_list_json) = recv_room_list(&mut lobby, "LOCK77");
        let entry = rooms.iter().find(|r| r.room_code == "LOCK77").unwrap();
        assert_eq!(entry.room_name, "城镇高速 VIP");
        assert!(entry.has_password);
        assert!(
            !raw_list_json.contains("kart99"),
            "RoomList JSON must NEVER expose plaintext password"
        );

        // 2) Guest trying to join WITHOUT password -> rejected ("Room password required").
        let mut guest = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        guest
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("LOCK77".into()),
                    name: "GuestBazzi".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                    room_name: None,
                    password: None,
                }
                .to_json(),
            )
            .unwrap();
        let err_missing = recv_error(&mut guest);
        assert!(
            err_missing.to_ascii_lowercase().contains("password required"),
            "expected password required error, got: {err_missing}"
        );

        // 3) Guest trying to join with WRONG password -> rejected ("Incorrect room password").
        guest
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("LOCK77".into()),
                    name: "GuestBazzi".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                    room_name: None,
                    password: Some("wrongpass".into()),
                }
                .to_json(),
            )
            .unwrap();
        let err_wrong = recv_error(&mut guest);
        assert!(
            err_wrong.to_ascii_lowercase().contains("incorrect room password"),
            "expected incorrect room password error, got: {err_wrong}"
        );

        // 4) Guest joining with CORRECT password -> succeeds!
        guest
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("LOCK77".into()),
                    name: "GuestBazzi".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "bazzi".into(),
                    room_name: None,
                    password: Some("kart99".into()),
                }
                .to_json(),
            )
            .unwrap();
        let g_snap = recv_snapshot(&mut guest);
        assert_eq!(g_snap.room_code, "LOCK77");
        assert_eq!(g_snap.room_name, "城镇高速 VIP");
        assert!(g_snap.has_password);
        assert_eq!(g_snap.members.len(), 2);
        // Drain host's member-join snapshot before sending UpdateRoomMeta.
        let h_join_snap = recv_snapshot(&mut host);
        assert_eq!(h_join_snap.members.len(), 2);

        // 5) Non-owner trying to rename or unlock the room -> rejected!
        guest
            .send_text(
                &RoomCmd::UpdateRoomMeta {
                    room_name: Some("Hacked".into()),
                    password: Some(String::new()),
                }
                .to_json(),
            )
            .unwrap();
        let err_non_owner = recv_error(&mut guest);
        assert!(
            err_non_owner.to_ascii_lowercase().contains("only the room owner"),
            "expected owner-only error, got: {err_non_owner}"
        );

        // 6) Owner renames room & removes password -> both members + lobby see updated public room!
        // Include uncommon Chinese, Japanese, Korean, emoji, and special symbols to verify full UTF-8 preservation!
        let exotic_title = "饕餮飙车🔥日本語한국어★\"\\/";
        host.send_text(
            &RoomCmd::UpdateRoomMeta {
                room_name: Some(exotic_title.into()),
                password: Some(String::new()),
            }
            .to_json(),
        )
        .unwrap();
        let h_snap2 = recv_snapshot(&mut host);
        assert_eq!(h_snap2.room_name, exotic_title);
        assert!(!h_snap2.has_password);

        // 7) Third player can now join WITHOUT a password and receives the exact arbitrary Unicode room name!
        let mut third = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        third
            .send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("LOCK77".into()),
                    name: "ThirdDizni".into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dizni".into(),
                    room_name: None,
                    password: None,
                }
                .to_json(),
            )
            .unwrap();
        let t_snap = recv_snapshot(&mut third);
        assert_eq!(t_snap.room_name, exotic_title);
        assert!(!t_snap.has_password);
        assert_eq!(t_snap.members.len(), 3);

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn room_relay_applies_proximity_decimation_and_immediate_event_bypass() {
        use glam::Vec3;
        use kr_net::{
            GameKartBumpPacket, GameKartPacket, ItemControlMsg, NetPacket, SYNC_MAX_HZ,
            unpack_relay_frame,
        };

        let base = std::env::temp_dir().join(format!(
            "kr_prox_relay_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let web_root = base.join("web");
        let data_root = base.join("data");
        fs::create_dir_all(&web_root).unwrap();
        fs::create_dir_all(&data_root).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let roots = Arc::new(ResolvedRoots {
            web_root,
            data_root,
            vfs: None,
            vault: None,
        });
        let store: Arc<dyn PlayerStore> = Arc::new(SqliteStore::open_in_memory(false).unwrap());
        std::thread::spawn(move || serve_listener(listener, roots, store));

        let mut sender = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        let mut close_peer = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();
        let mut far_peer = WsConn::connect(&format!("ws://{addr}/ws")).unwrap();

        let join_room = |conn: &mut WsConn, name: &str| {
            conn.send_text(
                &RoomCmd::CreateOrJoin {
                    room_code: Some("PROX01".into()),
                    name: name.into(),
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                    room_name: None,
                    password: None,
                }
                .to_json(),
            )
            .unwrap();
        };

        let wait_snap = |conn: &mut WsConn, pred: &dyn Fn(&RoomSnapshot) -> bool| -> RoomSnapshot {
            let dl = Instant::now() + Duration::from_secs(3);
            let mut msgs = Vec::new();
            while Instant::now() < dl {
                msgs.clear();
                let closed = conn.try_read_messages(&mut msgs).unwrap();
                for m in msgs.drain(..) {
                    if let WsMessage::Text(txt) = m {
                        if let Some(RoomServerMsg::Snapshot(snap)) = RoomServerMsg::from_json(&txt) {
                            if pred(&snap) {
                                return snap;
                            }
                        }
                    }
                }
                assert!(!closed, "WS closed while waiting for matching Snapshot");
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("timed out waiting for matching Snapshot");
        };

        join_room(&mut sender, "SenderDao");
        let s0 = wait_snap(&mut sender, &|s| s.members.len() == 1);
        assert_eq!(s0.sync_hz, SYNC_MAX_HZ);

        join_room(&mut close_peer, "CloseBazzi");
        let _ = wait_snap(&mut close_peer, &|s| s.members.len() == 2);

        join_room(&mut far_peer, "FarDizni");
        let _ = wait_snap(&mut far_peer, &|s| s.members.len() == 3);
        let _ = wait_snap(&mut sender, &|s| s.members.len() == 3);
        let _ = wait_snap(&mut close_peer, &|s| s.members.len() == 3);

        // Both guests ready up, host starts race, all 3 report loaded -> Racing!
        for guest in [&mut close_peer, &mut far_peer] {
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
        }
        let _ = wait_snap(&mut sender, &|s| {
            s.members.len() == 3 && s.members.iter().all(|m| m.ready)
        });

        sender.send_text(&RoomCmd::StartRace.to_json()).unwrap();
        let load_snap = wait_snap(&mut sender, &|s| s.phase == RoomPhase::Loading);
        let _ = wait_snap(&mut close_peer, &|s| s.phase == RoomPhase::Loading);
        let _ = wait_snap(&mut far_peer, &|s| s.phase == RoomPhase::Loading);

        for c in [&mut sender, &mut close_peer, &mut far_peer] {
            c.send_text(
                &RoomCmd::ReportLoaded {
                    race_id: load_snap.race_id,
                }
                .to_json(),
            )
            .unwrap();
        }
        let race_snap = wait_snap(&mut sender, &|s| s.phase == RoomPhase::Racing);
        assert_eq!(race_snap.sync_hz, SYNC_MAX_HZ);
        let _ = wait_snap(&mut close_peer, &|s| s.phase == RoomPhase::Racing);
        let _ = wait_snap(&mut far_peer, &|s| s.phase == RoomPhase::Racing);

        let make_kart = |t_ms: u32, x: f32, flags0: u8| GameKartPacket {
            is_half: true,
            sim_time_ms: t_ms,
            flags: [flags0, 0, 0x0f],
            pos: Vec3::new(x, 0.0, 0.0),
            vel: Vec3::new(0.0, 30.0, 0.0),
            course_state: [1, 1, 10.0f32.to_bits(), 0],
            ..Default::default()
        };

        // 1) Seed initial positions: Sender=0m, ClosePeer=10m (close <= 45m), FarPeer=220m (far > 120m).
        sender.send_binary(&make_kart(100, 0.0, 0).encode()).unwrap();
        close_peer.send_binary(&make_kart(100, 10.0, 0).encode()).unwrap();
        far_peer.send_binary(&make_kart(100, 220.0, 0).encode()).unwrap();
        std::thread::sleep(Duration::from_millis(80));
        // Drain initial seed frames.
        let mut drain = Vec::new();
        let _ = close_peer.try_read_messages(&mut drain);
        drain.clear();
        let _ = far_peer.try_read_messages(&mut drain);
        drain.clear();

        // 2) Stream 18 steady-state 60 Hz kart frames from Sender (16 ms apart = ~288 ms).
        for i in 1..=18u32 {
            let pkt = make_kart(200 + i * 16, 0.0, 0).encode();
            sender.send_binary(&pkt).unwrap();
            std::thread::sleep(Duration::from_millis(16));
        }
        std::thread::sleep(Duration::from_millis(40));

        let count_sender_karts = |conn: &mut WsConn| -> usize {
            let mut msgs = Vec::new();
            let _ = conn.try_read_messages(&mut msgs);
            msgs.iter()
                .filter(|m| {
                    if let WsMessage::Binary(b) = m {
                        if let Some((0, payload)) = unpack_relay_frame(b) {
                            return matches!(NetPacket::decode_datagram(payload), Some(NetPacket::Kart(_)));
                        }
                    }
                    false
                })
                .count()
        };
        let close_rx = count_sender_karts(&mut close_peer);
        let far_rx = count_sender_karts(&mut far_peer);
        assert!(
            close_rx >= 12,
            "close peer (10 m) must receive near-full 60 Hz stream (got {close_rx}/18)"
        );
        assert!(
            (3..=9).contains(&far_rx) && far_rx < close_rx,
            "far peer (220 m) must be decimated to ~15 Hz (>= 10 Hz floor) and strictly less than close peer (far={far_rx}, close={close_rx})"
        );

        // 3) Immediately inside FarPeer's throttle window: send kart frame -> bump -> item control -> boost-edge kart!
        sender.send_binary(&make_kart(900, 0.0, 0).encode()).unwrap();
        std::thread::sleep(Duration::from_millis(2));
        let bump = GameKartBumpPacket {
            target_slot: 2,
            sim_time_ms: 902,
            dv: Vec3::new(3.0, 0.0, 0.0),
            d_omega: Vec3::ZERO,
            impact_speed: 8.0,
        };
        let ctrl = ItemControlMsg::ItemCast {
            item_idx: 7,
            target_slot: Some(2),
            pos: [0.0, 0.0, 0.0],
            fwd: [0.0, 1.0, 0.0],
        }
        .to_packet(903, 0);
        let boost_edge = make_kart(904, 0.0, 0x10);
        sender.send_binary(&bump.encode()).unwrap();
        sender.send_binary(&ctrl.encode()).unwrap();
        sender.send_binary(&boost_edge.encode()).unwrap();

        // Both ClosePeer and FarPeer MUST receive bump, control, AND boost-edge immediately!
        for (label, peer) in [("close", &mut close_peer), ("far", &mut far_peer)] {
            let dl = Instant::now() + Duration::from_secs(2);
            let (mut got_bump, mut got_ctrl, mut got_boost) = (false, false, false);
            while Instant::now() < dl && !(got_bump && got_ctrl && got_boost) {
                let mut msgs = Vec::new();
                let _ = peer.try_read_messages(&mut msgs);
                for m in msgs {
                    if let WsMessage::Binary(b) = m {
                        if let Some((0, payload)) = unpack_relay_frame(&b) {
                            match NetPacket::decode_datagram(payload) {
                                Some(NetPacket::KartBump(_)) => got_bump = true,
                                Some(NetPacket::Control(_)) => got_ctrl = true,
                                Some(NetPacket::Kart(k)) if k.is_boosting() => got_boost = true,
                                _ => {}
                            }
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(got_bump, "{label} peer must immediately receive GameKartBumpPacket");
            assert!(got_ctrl, "{label} peer must immediately receive GameControlPacket");
            assert!(got_boost, "{label} peer must immediately receive kart boost state edge");
        }

        let _ = fs::remove_dir_all(base);
    }
}

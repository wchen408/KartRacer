//! Minimal zero-OpenSSL HTTP/1.1 + HTTPS (TLS 1.2/1.3 via `rustls` + `ring` + `webpki-roots`)
//! client for native desktop account login, profile sync, shop, leaderboards, and run submission.

use std::io::{self, ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};

/// Shared pure-Rust `rustls` client configuration using Mozilla WebPKI roots + `ring` crypto.
pub fn tls_client_config() -> Arc<ClientConfig> {
    static CFG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    Arc::clone(CFG.get_or_init(|| {
        let mut root_store = RootCertStore::empty();
        root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let cfg = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("valid TLS protocol versions")
            .with_root_certificates(root_store)
            .with_no_client_auth();
        Arc::new(cfg)
    }))
}

#[derive(Debug, Clone)]
pub struct ParsedUrl {
    pub is_tls: bool,
    pub host: String,
    pub port: u16,
    pub host_header: String,
    pub path_and_query: String,
}

/// Parses `http://`, `https://`, `ws://`, or `wss://` URLs.
pub fn parse_url(url: &str) -> io::Result<ParsedUrl> {
    let trimmed = url.trim();
    let (is_tls, default_port, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, 443u16, r)
    } else if let Some(r) = trimmed.strip_prefix("wss://") {
        (true, 443u16, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, 80u16, r)
    } else if let Some(r) = trimmed.strip_prefix("ws://") {
        (false, 80u16, r)
    } else {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!("unsupported URL scheme: {trimmed}"),
        ));
    };

    let (authority, path_and_query) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => match rest.find('?') {
            Some(idx) => (&rest[..idx], rest[idx..].trim()),
            None => (rest, "/"),
        },
    };
    let path_and_query = if path_and_query.starts_with('/') {
        path_and_query.to_string()
    } else {
        format!("/{path_and_query}")
    };

    if authority.is_empty() {
        return Err(io::Error::new(ErrorKind::InvalidInput, "URL missing host"));
    }

    let (host, port) = if authority.starts_with('[') {
        // IPv6 literal `[::1]:8080`
        let end = authority
            .find(']')
            .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "unclosed IPv6 host"))?;
        let h = &authority[1..end];
        let after = &authority[end + 1..];
        let p = if let Some(ps) = after.strip_prefix(':') {
            ps.parse::<u16>()
                .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "invalid port"))?
        } else {
            default_port
        };
        (h.to_string(), p)
    } else if let Some((h, ps)) = authority.rsplit_once(':') {
        let p = ps
            .parse::<u16>()
            .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "invalid port"))?;
        (h.to_string(), p)
    } else {
        (authority.to_string(), default_port)
    };

    let host_header = if port == default_port {
        if host.contains(':') {
            format!("[{host}]")
        } else {
            host.clone()
        }
    } else if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };

    Ok(ParsedUrl {
        is_tls,
        host,
        port,
        host_header,
        path_and_query,
    })
}

/// Opens a TCP connection with connect + I/O timeouts, optionally wrapping in `rustls` TLS.
pub fn connect_tcp(host: &str, port: u16, timeout: Duration) -> io::Result<TcpStream> {
    let addrs: Vec<_> = (host, port).to_socket_addrs()?.collect();
    if addrs.is_empty() {
        return Err(io::Error::new(
            ErrorKind::AddrNotAvailable,
            format!("DNS lookup returned no addresses for {host}:{port}"),
        ));
    }
    let mut last_err = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, timeout) {
            Ok(stream) => {
                let _ = stream.set_nodelay(true);
                let _ = stream.set_read_timeout(Some(timeout));
                let _ = stream.set_write_timeout(Some(timeout));
                return Ok(stream);
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| io::Error::new(ErrorKind::TimedOut, "connect failed")))
}

/// Wraps an already-connected blocking `TcpStream` in a `rustls` TLS client stream.
pub fn wrap_tls(host: &str, stream: TcpStream) -> io::Result<StreamOwned<ClientConnection, TcpStream>> {
    let server_name = ServerName::try_from(host.to_string())
        .map_err(|_| io::Error::new(ErrorKind::InvalidInput, format!("invalid TLS host: {host}")))?;
    let mut conn = ClientConnection::new(tls_client_config(), server_name)
        .map_err(|e| io::Error::new(ErrorKind::Other, format!("TLS init: {e}")))?;
    let mut sock = stream;
    // Complete TLS handshake while blocking so callers get clean errors if cert/TLS fails.
    while conn.is_handshaking() {
        conn.complete_io(&mut sock)?;
    }
    Ok(StreamOwned::new(conn, sock))
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
    pub body_bytes: Vec<u8>,
}

/// Performs a blocking HTTP/1.1 or HTTPS GET/POST request with optional Bearer token & JSON body.
pub fn http_request(
    method: &str,
    url: &str,
    bearer_token: Option<&str>,
    json_body: Option<&str>,
    timeout: Duration,
) -> io::Result<HttpResponse> {
    let mut current_url = url.to_string();
    for _redirects in 0..4 {
        let parsed = parse_url(&current_url)?;
        let tcp = connect_tcp(&parsed.host, parsed.port, timeout)?;
        let body_bytes = json_body.unwrap_or("").as_bytes();
        let mut req = format!(
            "{method} {} HTTP/1.1\r\n\
             Host: {}\r\n\
             User-Agent: KartRider/1.0\r\n\
             Accept: application/json\r\n\
             Connection: close\r\n",
            parsed.path_and_query, parsed.host_header
        );
        if let Some(tok) = bearer_token {
            req.push_str(&format!("Authorization: Bearer {tok}\r\n"));
        }
        if json_body.is_some() {
            req.push_str("Content-Type: application/json\r\n");
            req.push_str(&format!("Content-Length: {}\r\n", body_bytes.len()));
        } else if method.eq_ignore_ascii_case("POST") {
            req.push_str("Content-Length: 0\r\n");
        }
        req.push_str("\r\n");

        let raw_resp = if parsed.is_tls {
            let mut tls = wrap_tls(&parsed.host, tcp)?;
            tls.write_all(req.as_bytes())?;
            if !body_bytes.is_empty() {
                tls.write_all(body_bytes)?;
            }
            tls.flush()?;
            read_to_end_allow_close_notify(&mut tls)?
        } else {
            let mut plain = tcp;
            plain.write_all(req.as_bytes())?;
            if !body_bytes.is_empty() {
                plain.write_all(body_bytes)?;
            }
            plain.flush()?;
            read_to_end_allow_close_notify(&mut plain)?
        };

        let hdr_end = raw_resp
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "incomplete HTTP response"))?;
        let hdr_str = std::str::from_utf8(&raw_resp[..hdr_end])
            .map_err(|_| io::Error::new(ErrorKind::InvalidData, "non-UTF8 HTTP headers"))?;
        let status_line = hdr_str.lines().next().unwrap_or("");
        let status = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok())
            .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, format!("bad status: {status_line}")))?;

        let mut is_chunked = false;
        let mut location: Option<String> = None;
        for line in hdr_str.lines().skip(1) {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("transfer-encoding")
                    && v.to_ascii_lowercase().contains("chunked")
                {
                    is_chunked = true;
                } else if k.trim().eq_ignore_ascii_case("location") {
                    location = Some(v.trim().to_string());
                }
            }
        }

        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if let Some(loc) = location {
                if loc.starts_with("http://") || loc.starts_with("https://") {
                    current_url = loc;
                    continue;
                } else if loc.starts_with('/') {
                    let scheme = if parsed.is_tls { "https" } else { "http" };
                    current_url = format!("{scheme}://{}{loc}", parsed.host_header);
                    continue;
                }
            }
        }

        let raw_body = &raw_resp[hdr_end + 4..];
        let body_bytes = if is_chunked {
            decode_chunked(raw_body)?
        } else {
            raw_body.to_vec()
        };
        let body = String::from_utf8_lossy(&body_bytes).into_owned();
        return Ok(HttpResponse {
            status,
            body,
            body_bytes,
        });
    }
    Err(io::Error::new(ErrorKind::Other, "too many HTTP redirects"))
}

fn read_to_end_allow_close_notify(reader: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    loop {
        match reader.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                out.extend_from_slice(&tmp[..n]);
                if out.len() > 8 * 1024 * 1024 {
                    return Err(io::Error::new(ErrorKind::InvalidData, "HTTP response too large"));
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            // Some proxies close TCP cleanly right after sending the full body without TLS close_notify.
            Err(e) if e.kind() == ErrorKind::UnexpectedEof && !out.is_empty() => break,
            Err(e) => return Err(e),
        }
    }
    Ok(out)
}

fn decode_chunked(raw: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0usize;
    while i < raw.len() {
        let Some(rel_end) = raw[i..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = std::str::from_utf8(&raw[i..i + rel_end])
            .map_err(|_| io::Error::new(ErrorKind::InvalidData, "invalid chunk size"))?;
        let hex_part = size_line.split(';').next().unwrap_or("").trim();
        let sz = usize::from_str_radix(hex_part, 16)
            .map_err(|_| io::Error::new(ErrorKind::InvalidData, "bad chunk hex"))?;
        i += rel_end + 2;
        if sz == 0 {
            break;
        }
        if i + sz > raw.len() {
            out.extend_from_slice(&raw[i..]);
            break;
        }
        out.extend_from_slice(&raw[i..i + sz]);
        i += sz;
        if raw.get(i..i + 2) == Some(b"\r\n") {
            i += 2;
        }
    }
    Ok(out)
}

/// Converts an HTTP(S) base server URL (`https://play.popkart.top`) into its WebSocket URL
/// (`wss://play.popkart.top/ws?token=...&claim=...`).
pub fn server_url_to_ws_url(
    server_url: &str,
    token: Option<&str>,
    claim_id: Option<&str>,
) -> io::Result<String> {
    let trimmed = server_url.trim().trim_end_matches('/');
    let base_ws = if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}/ws")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}/ws")
    } else if trimmed.starts_with("wss://") || trimmed.starts_with("ws://") {
        if trimmed.ends_with("/ws") || trimmed.contains("/ws?") {
            trimmed.to_string()
        } else {
            format!("{trimmed}/ws")
        }
    } else {
        format!("wss://{trimmed}/ws")
    };

    let mut params = Vec::new();
    if let Some(tok) = token.filter(|s| !s.is_empty()) {
        params.push(format!("token={}", url_encode(tok)));
    }
    if let Some(cid) = claim_id.filter(|s| !s.is_empty()) {
        params.push(format!("claim={}", url_encode(cid)));
    }
    if params.is_empty() {
        Ok(base_ws)
    } else {
        let sep = if base_ws.contains('?') { '&' } else { '?' };
        Ok(format!("{base_ws}{sep}{}", params.join("&")))
    }
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_http_https_ws_wss_and_chunked() {
        let u = parse_url("https://play.popkart.top/api/profile?claim=abc").unwrap();
        assert!(u.is_tls);
        assert_eq!(u.host, "play.popkart.top");
        assert_eq!(u.port, 443);
        assert_eq!(u.host_header, "play.popkart.top");
        assert_eq!(u.path_and_query, "/api/profile?claim=abc");

        let ws = server_url_to_ws_url("https://play.popkart.top/", Some("tok123"), Some("c1")).unwrap();
        assert_eq!(ws, "wss://play.popkart.top/ws?token=tok123&claim=c1");

        let decoded = decode_chunked(b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n").unwrap();
        assert_eq!(decoded, b"hello world");
    }
}

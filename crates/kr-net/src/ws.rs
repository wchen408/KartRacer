//! Pure-Rust RFC 6455 WebSocket framing, handshake, and native `TcpStream` client/server support.

use std::io::{self, BufReader, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_WS_PAYLOAD: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WsMessage {
    Text(String),
    Binary(Vec<u8>),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    Close,
}

/// Computes `Sec-WebSocket-Accept` per RFC 6455 (`base64(sha1(key + GUID))`).
pub fn websocket_accept_key(client_key: &str) -> String {
    let mut combined = Vec::with_capacity(client_key.trim().len() + WS_GUID.len());
    combined.extend_from_slice(client_key.trim().as_bytes());
    combined.extend_from_slice(WS_GUID.as_bytes());
    base64_encode(&sha1_digest(&combined))
}

/// Pre-encodes an unmasked server->client RFC 6455 WebSocket frame into a single contiguous buffer
/// for zero-copy `Arc<Vec<u8>>` fan-out across async client writer tasks.
pub fn encode_server_ws_frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let len = payload.len();
    let header_len = if len <= 125 {
        2
    } else if len <= 65535 {
        4
    } else {
        10
    };
    let mut out = Vec::with_capacity(header_len + len);
    out.push(0x80u8 | (opcode & 0x0f));
    if len <= 125 {
        out.push(len as u8);
    } else if len <= 65535 {
        out.push(126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
    out.extend_from_slice(payload);
    out
}

/// Writes an unmasked (server->client) or masked (client->server) RFC 6455 frame.
pub fn write_ws_frame(
    writer: &mut impl Write,
    opcode: u8,
    payload: &[u8],
    mask_key: Option<[u8; 4]>,
) -> io::Result<()> {
    let fin_op = 0x80u8 | (opcode & 0x0f);
    let len = payload.len();
    let mask_bit = if mask_key.is_some() { 0x80u8 } else { 0 };
    let mut head = Vec::with_capacity(14);
    head.push(fin_op);
    if len <= 125 {
        head.push(mask_bit | (len as u8));
    } else if len <= 65535 {
        head.push(mask_bit | 126);
        head.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        head.push(mask_bit | 127);
        head.extend_from_slice(&(len as u64).to_be_bytes());
    }
    if let Some(m) = mask_key {
        head.extend_from_slice(&m);
        writer.write_all(&head)?;
        let mut masked = Vec::with_capacity(len);
        for (i, &b) in payload.iter().enumerate() {
            masked.push(b ^ m[i & 3]);
        }
        writer.write_all(&masked)?;
    } else {
        writer.write_all(&head)?;
        writer.write_all(payload)?;
    }
    writer.flush()
}

enum WsStream {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

impl WsStream {
    fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        match self {
            Self::Plain(s) => s.set_nonblocking(nonblocking),
            Self::Tls(tls) => tls.sock.set_nonblocking(nonblocking),
        }
    }

    fn set_timeouts(&self, dur: Option<Duration>) -> io::Result<()> {
        match self {
            Self::Plain(s) => {
                s.set_read_timeout(dur)?;
                s.set_write_timeout(dur)
            }
            Self::Tls(tls) => {
                tls.sock.set_read_timeout(dur)?;
                tls.sock.set_write_timeout(dur)
            }
        }
    }

    fn try_clone_tcp(&self) -> io::Result<TcpStream> {
        match self {
            Self::Plain(s) => s.try_clone(),
            Self::Tls(tls) => tls.sock.try_clone(),
        }
    }

    fn flush_tls_pending(&mut self) -> io::Result<()> {
        if let Self::Tls(tls) = self {
            while tls.conn.wants_write() {
                match tls.conn.write_tls(&mut tls.sock) {
                    Ok(0) => {
                        return Err(io::Error::new(
                            ErrorKind::WriteZero,
                            "TLS socket closed during flush",
                        ));
                    }
                    Ok(_) => {}
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(())
    }
}

impl Read for WsStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(s) => s.read(buf),
            Self::Tls(tls) => tls.read(buf),
        }
    }
}

impl Write for WsStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(s) => s.write(buf),
            Self::Tls(tls) => tls.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Plain(s) => s.flush(),
            Self::Tls(tls) => tls.flush(),
        }
    }
}

/// Incrementally buffered WebSocket connection wrapper supporting non-blocking polling cleanly
/// over both plain `ws://` and TLS `wss://` (`rustls`).
pub struct WsConn {
    stream: WsStream,
    rx_buf: Vec<u8>,
    tx_buf: Vec<u8>,
    expect_masked_incoming: bool,
    mask_seq: u32,
}

impl WsConn {
    pub fn from_accepted_stream(stream: TcpStream, preloaded: Vec<u8>) -> io::Result<Self> {
        stream.set_nodelay(true)?;
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream: WsStream::Plain(stream),
            rx_buf: preloaded,
            tx_buf: Vec::with_capacity(4096),
            expect_masked_incoming: true,
            mask_seq: 0x1357_2468,
        })
    }

    pub fn try_clone_stream(&self) -> io::Result<TcpStream> {
        self.stream.try_clone_tcp()
    }

    /// Connects to a `ws://` or `wss://` endpoint synchronously, performs TLS (if `wss://`) +
    /// RFC 6455 upgrade, then switches the socket into non-blocking mode for frame-rate
    /// independent polling.
    pub fn connect(ws_url: &str) -> io::Result<Self> {
        let parsed = crate::http::parse_url(ws_url)?;
        if !(ws_url.trim().starts_with("ws://") || ws_url.trim().starts_with("wss://")) {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "URL must start with ws:// or wss://",
            ));
        }
        let tcp = crate::http::connect_tcp(&parsed.host, parsed.port, Duration::from_secs(8))?;
        let mut stream = if parsed.is_tls {
            WsStream::Tls(Box::new(crate::http::wrap_tls(&parsed.host, tcp)?))
        } else {
            WsStream::Plain(tcp)
        };

        let key_bytes: [u8; 16] = [
            0x4b, 0x52, 0x5f, 0x57, 0x53, 0x5f, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38,
            0x39, 0x30,
        ];
        let sec_key = base64_encode(&key_bytes);
        let expected_accept = websocket_accept_key(&sec_key);

        let origin_scheme = if parsed.is_tls { "https" } else { "http" };
        let req = format!(
            "GET {} HTTP/1.1\r\n\
             Host: {}\r\n\
             Origin: {origin_scheme}://{}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Key: {sec_key}\r\n\
             Sec-WebSocket-Version: 13\r\n\r\n",
            parsed.path_and_query, parsed.host_header, parsed.host_header
        );
        stream.write_all(req.as_bytes())?;
        stream.flush()?;

        // Read HTTP response header cleanly without dropping trailing WS frame bytes.
        let mut hdr_buf = Vec::with_capacity(512);
        let mut tmp = [0u8; 256];
        let hdr_end = loop {
            let n = stream.read(&mut tmp)?;
            if n == 0 {
                return Err(io::Error::new(
                    ErrorKind::UnexpectedEof,
                    "server closed during WS handshake",
                ));
            }
            hdr_buf.extend_from_slice(&tmp[..n]);
            if let Some(idx) = hdr_buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break idx + 4;
            }
            if hdr_buf.len() > 8192 {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    "WS handshake headers too large",
                ));
            }
        };

        let hdr_str = std::str::from_utf8(&hdr_buf[..hdr_end])
            .map_err(|_| io::Error::new(ErrorKind::InvalidData, "non-utf8 handshake"))?;
        if !hdr_str.starts_with("HTTP/1.1 101") {
            return Err(io::Error::new(
                ErrorKind::ConnectionRefused,
                format!("unexpected WS response: {}", hdr_str.lines().next().unwrap_or("")),
            ));
        }
        let accept_ok = hdr_str.lines().any(|line| {
            line.split_once(':')
                .is_some_and(|(k, v)| {
                    k.trim().eq_ignore_ascii_case("sec-websocket-accept")
                        && v.trim() == expected_accept
                })
        });
        if !accept_ok {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "Sec-WebSocket-Accept mismatch",
            ));
        }

        let leftover = hdr_buf[hdr_end..].to_vec();
        stream.set_timeouts(None)?;
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream,
            rx_buf: leftover,
            tx_buf: Vec::with_capacity(4096),
            expect_masked_incoming: false,
            mask_seq: 0x9e37_79b9,
        })
    }

    pub fn send_text(&mut self, text: &str) -> io::Result<()> {
        self.queue_and_flush(0x1, text.as_bytes())
    }

    pub fn send_binary(&mut self, data: &[u8]) -> io::Result<()> {
        self.queue_and_flush(0x2, data)
    }

    pub fn send_ping(&mut self, data: &[u8]) -> io::Result<()> {
        self.queue_and_flush(0x9, data)
    }

    pub fn send_pong(&mut self, data: &[u8]) -> io::Result<()> {
        self.queue_and_flush(0xA, data)
    }

    pub fn send_close(&mut self) -> io::Result<()> {
        self.queue_and_flush(0x8, &[])
    }

    fn queue_and_flush(&mut self, opcode: u8, payload: &[u8]) -> io::Result<()> {
        let mask = self.next_mask();
        write_ws_frame(&mut self.tx_buf, opcode, payload, mask)?;
        if self.tx_buf.len() > MAX_WS_PAYLOAD * 8 {
            return Err(io::Error::new(
                ErrorKind::WouldBlock,
                "WS transmit buffer full",
            ));
        }
        self.flush_tx()
    }

    /// Flushes any pending outgoing bytes without tearing WebSocket frame boundaries.
    pub fn flush_tx(&mut self) -> io::Result<()> {
        while !self.tx_buf.is_empty() {
            match self.stream.write(&self.tx_buf) {
                Ok(0) => {
                    return Err(io::Error::new(
                        ErrorKind::WriteZero,
                        "socket closed during write",
                    ));
                }
                Ok(n) => {
                    self.tx_buf.drain(..n);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        self.stream.flush_tls_pending()
    }

    fn next_mask(&mut self) -> Option<[u8; 4]> {
        if self.expect_masked_incoming {
            None
        } else {
            let mut x = self.mask_seq;
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            self.mask_seq = x.max(1);
            Some(self.mask_seq.to_le_bytes())
        }
    }

    /// Reads all currently queued WebSocket messages without blocking.
    /// Returns `Ok(true)` if the peer closed the connection cleanly or sent a Close frame.
    pub fn try_read_messages(&mut self, out: &mut Vec<WsMessage>) -> io::Result<bool> {
        let mut tmp = [0u8; 8192];
        let mut closed_eof = false;
        loop {
            while let Some((consumed, msg)) =
                decode_one_frame(&self.rx_buf, self.expect_masked_incoming)?
            {
                self.rx_buf.drain(..consumed);
                let is_close = matches!(msg, WsMessage::Close);
                out.push(msg);
                if is_close {
                    return Ok(true);
                }
            }
            if self.rx_buf.len() > MAX_WS_PAYLOAD * 4 {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    "WS receive buffer overflow",
                ));
            }
            match self.stream.read(&mut tmp) {
                Ok(0) => {
                    closed_eof = true;
                    break;
                }
                Ok(n) => {
                    self.rx_buf.extend_from_slice(&tmp[..n]);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(closed_eof)
    }
}

/// Helper to drain buffered bytes from a `BufReader<TcpStream>` upon WebSocket HTTP upgrade.
pub fn take_reader_buffer(reader: BufReader<TcpStream>) -> (TcpStream, Vec<u8>) {
    let buffered = reader.buffer().to_vec();
    let stream = reader.into_inner();
    (stream, buffered)
}

/// Decodes one complete RFC 6455 frame from `buf`, returning `Ok(Some((bytes_consumed, msg)))`
/// when a full frame is present or `Ok(None)` when more bytes are needed.
pub fn decode_one_frame(buf: &[u8], require_mask: bool) -> io::Result<Option<(usize, WsMessage)>> {
    if buf.len() < 2 {
        return Ok(None);
    }
    let b0 = buf[0];
    let b1 = buf[1];
    let opcode = b0 & 0x0f;
    let masked = (b1 & 0x80) != 0;
    if require_mask && !masked {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "unmasked client WS frame",
        ));
    }

    let mut pos = 2usize;
    let len_code = b1 & 0x7f;
    let payload_len: usize = match len_code {
        126 => {
            if buf.len() < pos + 2 {
                return Ok(None);
            }
            let v = u16::from_be_bytes([buf[pos], buf[pos + 1]]) as usize;
            pos += 2;
            v
        }
        127 => {
            if buf.len() < pos + 8 {
                return Ok(None);
            }
            let v = u64::from_be_bytes(buf[pos..pos + 8].try_into().unwrap()) as usize;
            pos += 8;
            v
        }
        n => n as usize,
    };

    if payload_len > MAX_WS_PAYLOAD {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "WS payload exceeds 256 KiB",
        ));
    }

    let mask_key = if masked {
        if buf.len() < pos + 4 {
            return Ok(None);
        }
        let m = [buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]];
        pos += 4;
        Some(m)
    } else {
        None
    };

    if buf.len() < pos + payload_len {
        return Ok(None);
    }

    let mut payload = buf[pos..pos + payload_len].to_vec();
    if let Some(m) = mask_key {
        for (i, byte) in payload.iter_mut().enumerate() {
            *byte ^= m[i & 3];
        }
    }
    let total = pos + payload_len;

    let msg = match opcode {
        0x1 => {
            let s = String::from_utf8(payload)
                .map_err(|_| io::Error::new(ErrorKind::InvalidData, "invalid utf8 WS text"))?;
            WsMessage::Text(s)
        }
        0x2 | 0x0 => WsMessage::Binary(payload),
        0x8 => WsMessage::Close,
        0x9 => WsMessage::Ping(payload),
        0xA => WsMessage::Pong(payload),
        _ => {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "unsupported WS opcode",
            ));
        }
    };
    Ok(Some((total, msg)))
}

fn sha1_digest(data: &[u8]) -> [u8; 20] {
    let bit_len = (data.len() as u64) * 8;
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut h: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5a827999u32),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdcu32),
                _ => (b ^ c ^ d, 0xca62c1d6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (i, &word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn base64_encode(input: &[u8]) -> String {
    const LUT: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(LUT[((n >> 18) & 63) as usize] as char);
        out.push(LUT[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(LUT[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(LUT[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc6455_accept_vector_and_frame_roundtrip() {
        // Exact RFC 6455 Section 1.3 test vector
        assert_eq!(
            websocket_accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );

        let mut wire = Vec::new();
        write_ws_frame(&mut wire, 0x2, b"kartrider-ws", Some([0x12, 0x34, 0x56, 0x78])).unwrap();
        let (consumed, msg) = decode_one_frame(&wire, true).unwrap().unwrap();
        assert_eq!(consumed, wire.len());
        assert_eq!(msg, WsMessage::Binary(b"kartrider-ws".to_vec()));
    }
}

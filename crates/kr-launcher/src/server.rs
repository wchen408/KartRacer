//! TCP sidecar listener serving unmodified `kartrider.exe` on `127.0.0.1:39312`.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use kr_proto::crypto::{
    FrameDecodeError, INITIAL_SESSION_KEY, encode_frame, try_decode_frame,
};
use kr_proto::packet::InPacket;
use kr_proto::protocol::{REQUEST_NAMES, RiderState, build_first_message, dispatch_packet};

use crate::profile::{load_item_ranges, load_rider_state, save_equipped, save_my_room};

pub fn run_server(game_dir: PathBuf, port: u16, verbose: bool) -> std::io::Result<()> {
    let state = Arc::new(Mutex::new(load_rider_state(&game_dir)));
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    println!("Load server IP : 127.0.0.1:{port}");

    for stream in listener.incoming() {
        match stream {
            Ok(sock) => {
                let _ = sock.set_nodelay(true);
                let gdir = game_dir.clone();
                let st = Arc::clone(&state);
                handle_client(sock, gdir, st, verbose);
            }
            Err(e) => {
                eprintln!("[net] accept failed: {e}");
            }
        }
    }
    Ok(())
}

pub fn handle_client(
    mut sock: TcpStream,
    game_dir: PathBuf,
    shared: Arc<Mutex<RiderState>>,
    verbose: bool,
) {
    let mut tx_key: Option<u32> = None;

    // 1. Send unencrypted PcFirstMessage, then arm initial rolling cipher keys.
    let first = build_first_message();
    let (frame, _) = encode_frame(&first.buf, tx_key);
    if sock.write_all(&frame).is_err() {
        return;
    }
    let mut rx_key = Some(INITIAL_SESSION_KEY);
    tx_key = Some(INITIAL_SESSION_KEY);

    let mut rx_buf: Vec<u8> = Vec::with_capacity(0x20000);
    let mut tmp = [0u8; 0x10000];

    loop {
        let n = match sock.read(&mut tmp) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        if rx_buf.len() + n > 0x20000 {
            eprintln!("[net] receive buffer overflow, dropping session");
            break;
        }
        rx_buf.extend_from_slice(&tmp[..n]);

        loop {
            match try_decode_frame(&mut rx_buf, rx_key) {
                Ok((payload, next_rx)) => {
                    rx_key = next_rx;
                    if verbose {
                        let op = InPacket::new(&payload).read_u32();
                        let name = REQUEST_NAMES
                            .iter()
                            .find(|&&n| kr_proto::crypto::packet_opcode(n) == op)
                            .copied()
                            .unwrap_or("Unknown");
                        println!("[pkt] rx {name} (op=0x{op:08x}, {} bytes)", payload.len());
                    }
                    let mut st = shared.lock().unwrap();
                    // Refresh item ranges on PqGetRider if needed (matches Launcher.exe reading item.txt on each PqGetRider)
                    st.item_ranges = load_item_ranges(&game_dir);
                    let res = dispatch_packet(&mut st, &payload);
                    if res.save_equipped {
                        save_equipped(&game_dir, &st);
                    }
                    if res.save_my_room {
                        save_my_room(&game_dir, &st);
                    }
                    drop(st);

                    for reply in &res.replies {
                        let (wire, next_tx) = encode_frame(&reply.buf, tx_key);
                        tx_key = next_tx;
                        if sock.write_all(&wire).is_err() {
                            return;
                        }
                    }
                    if res.disconnect {
                        let _ = sock.shutdown(std::net::Shutdown::Both);
                        return;
                    }
                }
                Err(FrameDecodeError::NeedMoreData) => break,
                Err(FrameDecodeError::BogusLength(len)) => {
                    eprintln!("[net] bogus frame length {len}, dropping session");
                    let _ = sock.shutdown(std::net::Shutdown::Both);
                    return;
                }
                Err(FrameDecodeError::ChecksumMismatch { expected, actual }) => {
                    eprintln!(
                        "[net] Different checksum while decrypting: expected={expected:#x} actual={actual:#x}"
                    );
                    let _ = sock.shutdown(std::net::Shutdown::Both);
                    return;
                }
            }
        }
    }
    println!("Client disconnected.");
}

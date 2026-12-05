//! Non-blocking P2P/relay UDP socket transport (`UdpCommunicator` `0x9eb038` / `0x8f7330`).

use std::collections::HashMap;
use std::io;
use std::net::{SocketAddr, UdpSocket};

use crate::packets::{GameControlPacket, GameKartPacket, NetPacket, UdpTimeSyncReq, UdpTimeSyncResp};
use crate::sync::{ClockSync, GoNetKart};

#[derive(Debug, Clone)]
pub struct UdpPeerState {
    pub slot: u8,
    pub addr: SocketAddr,
    pub kart: GoNetKart,
    pub clock: ClockSync,
    pub rx_packets: u64,
    pub tx_packets: u64,
}

/// Multi-peer UDP communicator handling kinematic broadcasts, control messages & NTP pings.
pub struct UdpCommunicator {
    socket: UdpSocket,
    peers: HashMap<u8, UdpPeerState>,
    by_addr: HashMap<SocketAddr, u8>,
    rx_buf: Vec<u8>,
}

impl UdpCommunicator {
    pub fn bind(bind_addr: &str) -> io::Result<Self> {
        let socket = UdpSocket::bind(bind_addr)?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            peers: HashMap::new(),
            by_addr: HashMap::new(),
            rx_buf: vec![0u8; 2048],
        })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    pub fn add_peer(&mut self, slot: u8, addr: SocketAddr) {
        self.by_addr.insert(addr, slot);
        self.peers.entry(slot).or_insert_with(|| UdpPeerState {
            slot,
            addr,
            kart: GoNetKart::default(),
            clock: ClockSync::default(),
            rx_packets: 0,
            tx_packets: 0,
        });
    }

    pub fn peer(&self, slot: u8) -> Option<&UdpPeerState> {
        self.peers.get(&slot)
    }

    pub fn peer_karts(&self) -> impl Iterator<Item = (&u8, &GoNetKart)> {
        self.peers.iter().map(|(s, p)| (s, &p.kart))
    }

    pub fn send_kart_state(&mut self, pkt: &GameKartPacket) -> usize {
        let wire = pkt.encode();
        let mut sent = 0usize;
        for peer in self.peers.values_mut() {
            if self.socket.send_to(&wire, peer.addr).is_ok() {
                peer.tx_packets += 1;
                sent += 1;
            }
        }
        sent
    }

    pub fn send_control(&mut self, pkt: &GameControlPacket) -> usize {
        let wire = pkt.encode();
        let mut sent = 0usize;
        for peer in self.peers.values_mut() {
            if self.socket.send_to(&wire, peer.addr).is_ok() {
                peer.tx_packets += 1;
                sent += 1;
            }
        }
        sent
    }

    pub fn send_time_sync(&mut self, slot: u8, now_ms: u32) -> bool {
        let Some(peer) = self.peers.get_mut(&slot) else {
            return false;
        };
        let wire = UdpTimeSyncReq {
            client_send_ms: now_ms,
        }
        .encode();
        if self.socket.send_to(&wire, peer.addr).is_ok() {
            peer.tx_packets += 1;
            true
        } else {
            false
        }
    }

    /// Drain pending UDP datagrams, update remote `GoNetKart` & `ClockSync`, auto-reply `PqUdpTimeSync`,
    /// step all peer dead-reckoning models to `now_ms`, and return any `GameControlPacket` / non-kart events.
    pub fn poll_and_step(&mut self, now_ms: u32) -> Vec<(u8, NetPacket)> {
        let mut out_events = Vec::new();
        loop {
            match self.socket.recv_from(&mut self.rx_buf) {
                Ok((len, src)) => {
                    let Some(&slot) = self.by_addr.get(&src) else {
                        continue;
                    };
                    let Some(pkt) = NetPacket::decode_datagram(&self.rx_buf[..len]) else {
                        continue;
                    };
                    if let Some(peer) = self.peers.get_mut(&slot) {
                        peer.rx_packets += 1;
                        match &pkt {
                            NetPacket::Kart(kp) => peer.kart.apply_packet(kp, now_ms),
                            NetPacket::TimeSyncReq(req) => {
                                let reply = UdpTimeSyncResp {
                                    client_send_ms: req.client_send_ms,
                                    server_time_ms: now_ms,
                                }
                                .encode();
                                let _ = self.socket.send_to(&reply, src);
                            }
                            NetPacket::TimeSyncResp(resp) => {
                                peer.clock.record_reply(
                                    resp.client_send_ms,
                                    resp.server_time_ms,
                                    now_ms,
                                );
                            }
                            NetPacket::TimeSyncUsReq(req) => {
                                let reply = crate::packets::UdpTimeSyncUsResp {
                                    client_send_us: req.client_send_us,
                                    server_time_us: now_ms as u64 * 1000,
                                }
                                .encode();
                                let _ = self.socket.send_to(&reply, src);
                            }
                            NetPacket::TimeSyncUsResp(resp) => {
                                peer.clock.record_reply_us(
                                    resp.client_send_us,
                                    resp.server_time_us,
                                    now_ms as u64 * 1000,
                                );
                            }
                            NetPacket::KartBump(_)
                            | NetPacket::Control(_)
                            | NetPacket::BadUdp { .. } => {}
                        }
                    }
                    out_events.push((slot, pkt));
                }
                Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }

        for peer in self.peers.values_mut() {
            peer.kart.update(now_ms);
        }
        out_events
    }
}

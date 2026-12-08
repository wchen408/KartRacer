//! Multi-core async Tokio room actors, session registry, and non-blocking bounded WebSocket
//! client queues for `kartrider --web`.
//!
//! Architecture:
//! - Every WebSocket client runs an async reader task and a dedicated writer task fed by TWO
//!   bounded channels: a prioritized reliable control lane (`CLIENT_CTRL_QUEUE_CAP`) and a
//!   non-blocking droppable binary telemetry lane (`CLIENT_RELAY_QUEUE_CAP`).
//! - Every active multiplayer room runs as its own independent `tokio::spawn` actor across all
//!   Tokio worker threads (all CPU cores), with zero global locks on the 60 Hz relay hot path.
//! - If a lagging client's TCP send buffer backs up, `try_send_relay` drops stale telemetry
//!   packets immediately instead of delaying or blocking any other racer in the room.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use glam::Vec3;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{Mutex as AsyncMutex, Notify, mpsc, oneshot};
use tokio::time::Instant as TokioInstant;

use kr_net::packets::{NetPacket, UdpTimeSyncResp, UdpTimeSyncUsResp, peek_kart_relay_info};
use kr_net::room::{
    MAX_ROOM_SLOTS, RoomCmd, RoomListing, RoomMember, RoomPhase, RoomServerMsg, RoomSettings,
    RoomSnapshot, SERVER_SENDER_SLOT, SPEED_CHANNEL_L2, SPEED_CHANNEL_ROOKIE,
    can_enter_speed_channel, canonical_speed_type, default_speed_channel_for_license,
    normalize_room_code, normalize_room_name, normalize_room_password, pack_relay_frame,
    required_license_for_speed_channel,
};
use kr_net::sync::{SYNC_MAX_HZ, SYNC_MIN_CLOSE_HZ, adaptive_sync_interval_ms, load_aware_sync_hz};
use kr_net::ws::{WsMessage, decode_one_frame, encode_server_ws_frame};

/// Reliable control-plane queue depth per WebSocket client (`Snapshot`, `RoomList`, `Chat`,
/// `TimeSync`, `Kicked`, `Error`, `Ping`/`Pong`, `Close`).
pub(crate) const CLIENT_CTRL_QUEUE_CAP: usize = 64;
/// Ephemeral real-time binary telemetry queue depth per WebSocket client.
/// When full for a lagging client, new stale kart frames are dropped immediately via `try_send`.
pub(crate) const CLIENT_RELAY_QUEUE_CAP: usize = 32;
/// Per-room control command mailbox capacity.
const ROOM_CMD_QUEUE_CAP: usize = 256;
/// Per-room real-time binary relay mailbox capacity.
const ROOM_RELAY_QUEUE_CAP: usize = 512;

const WS_IDLE_PING_SECS: u64 = 5;
const WS_DEAD_TIMEOUT_SECS: u64 = 20;
const WS_WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const LOADING_LEASE_TTL_SECS: u64 = 15;
const MAX_WS_RX_BUF: usize = 1024 * 1024;

const LOAD_BARRIER_TIMEOUT_MS: u32 = 45_000;
/// 1.5 s starting-grid settle buffer + exact 3.000000 s `3-2-1-GO!` countdown so even high-latency
/// clients receive the `Racing` epoch, dismiss their loading overlay, and see the full `3-2-1-GO!`
/// countdown in synchronized hardware audio/visual lockstep.
const SYNC_COUNTDOWN_LEAD_US: u64 = 4_500_000;
/// Once the first racer crosses the finish line, give remaining players 10 seconds to finish
/// before returning the room to the Waiting Lobby with the race winner promoted to Room Owner.
const FINISH_RETURN_WAIT_US: u64 = 10_000_000;
/// Celebration camera settle window once every human racer has already crossed the finish line.
const FINISH_ALL_SETTLE_US: u64 = 3_200_000;

pub(crate) fn speed_channel_name_en(speed_type: u8) -> &'static str {
    match canonical_speed_type(speed_type) {
        SPEED_CHANNEL_ROOKIE => "S1 Rookie",
        SPEED_CHANNEL_L2 => "L2 Fast",
        _ => "L1 Pro",
    }
}

pub(crate) fn required_license_name_en(speed_type: u8) -> &'static str {
    match required_license_for_speed_channel(speed_type) {
        4 => "L2",
        5 => "L1",
        _ => "Rookie",
    }
}

pub(crate) fn speed_channel_license_error(speed_type: u8) -> String {
    let req = required_license_name_en(speed_type);
    let ch = speed_channel_name_en(speed_type);
    format!("{req} license required for {ch} channel — pass Driver License exams first")
}

/// Authenticated metadata extracted during `/ws` HTTP upgrade.
pub(crate) struct WsAuthInfo {
    pub auth_username: Option<String>,
    pub auth_rp: u32,
    pub auth_license_level: u8,
    pub auth_unlock_all: bool,
    pub claim_id: Option<String>,
}

#[derive(Clone)]
enum CtrlFrame {
    Bytes(Arc<Vec<u8>>),
    Close,
}

/// Non-blocking, two-lane bounded outbound handle for a single WebSocket client.
#[derive(Clone)]
pub(crate) struct ClientSender {
    ctrl_tx: mpsc::Sender<CtrlFrame>,
    relay_tx: mpsc::Sender<Arc<Vec<u8>>>,
    dropped_relay: Arc<AtomicU64>,
    last_activity_us: Arc<AtomicU64>,
    closed_flag: Arc<AtomicBool>,
    closed_notify: Arc<Notify>,
}

impl ClientSender {
    fn new(
        ctrl_tx: mpsc::Sender<CtrlFrame>,
        relay_tx: mpsc::Sender<Arc<Vec<u8>>>,
        now_us: u64,
    ) -> Self {
        Self {
            ctrl_tx,
            relay_tx,
            dropped_relay: Arc::new(AtomicU64::new(0)),
            last_activity_us: Arc::new(AtomicU64::new(now_us)),
            closed_flag: Arc::new(AtomicBool::new(false)),
            closed_notify: Arc::new(Notify::new()),
        }
    }

    fn note_activity(&self, now_us: u64) {
        self.last_activity_us.store(now_us, Ordering::Relaxed);
    }

    fn last_activity_us(&self) -> u64 {
        self.last_activity_us.load(Ordering::Relaxed)
    }

    fn is_closed(&self) -> bool {
        self.closed_flag.load(Ordering::Acquire) || self.ctrl_tx.is_closed()
    }

    fn try_send_ctrl(&self, frame: CtrlFrame) -> bool {
        match self.ctrl_tx.try_send(frame) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                // Control lane saturated => TCP peer is completely wedged/dead. Disconnect cleanly
                // without ever blocking the caller or any other player.
                self.force_disconnect();
                false
            }
            Err(TrySendError::Closed(_)) => {
                self.closed_flag.store(true, Ordering::Release);
                false
            }
        }
    }

    fn try_send_text(&self, text: &str) -> bool {
        let wire = Arc::new(encode_server_ws_frame(0x1, text.as_bytes()));
        self.try_send_ctrl(CtrlFrame::Bytes(wire))
    }

    fn try_send_server_msg(&self, msg: &RoomServerMsg) -> bool {
        self.try_send_text(&msg.to_json())
    }

    fn try_send_preencoded_ctrl(&self, frame: Arc<Vec<u8>>) -> bool {
        self.try_send_ctrl(CtrlFrame::Bytes(frame))
    }

    fn try_send_binary_ctrl(&self, payload: &[u8]) -> bool {
        let wire = Arc::new(encode_server_ws_frame(0x2, payload));
        self.try_send_ctrl(CtrlFrame::Bytes(wire))
    }

    /// Non-blocking real-time relay enqueue: drops stale kart telemetry immediately if full.
    fn try_send_relay(&self, preencoded_frame: Arc<Vec<u8>>) -> bool {
        match self.relay_tx.try_send(preencoded_frame) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                self.dropped_relay.fetch_add(1, Ordering::Relaxed);
                false
            }
            Err(TrySendError::Closed(_)) => false,
        }
    }

    fn try_send_ping(&self, payload: &[u8]) -> bool {
        let wire = Arc::new(encode_server_ws_frame(0x9, payload));
        self.try_send_ctrl(CtrlFrame::Bytes(wire))
    }

    fn try_send_pong(&self, payload: &[u8]) -> bool {
        let wire = Arc::new(encode_server_ws_frame(0xA, payload));
        self.try_send_ctrl(CtrlFrame::Bytes(wire))
    }

    fn send_close_and_disconnect(&self) {
        self.closed_flag.store(true, Ordering::Release);
        let _ = self.ctrl_tx.try_send(CtrlFrame::Close);
        self.closed_notify.notify_waiters();
    }

    fn force_disconnect(&self) {
        self.closed_flag.store(true, Ordering::Release);
        self.closed_notify.notify_waiters();
    }

    #[cfg(test)]
    pub(crate) fn dropped_relay_count(&self) -> u64 {
        self.dropped_relay.load(Ordering::Relaxed)
    }
}

async fn run_ws_writer_task(
    mut write_half: OwnedWriteHalf,
    mut ctrl_rx: mpsc::Receiver<CtrlFrame>,
    mut relay_rx: mpsc::Receiver<Arc<Vec<u8>>>,
    closed_flag: Arc<AtomicBool>,
    closed_notify: Arc<Notify>,
) {
    loop {
        // Strict `biased;` priority: reliable control packets (snapshots, chat, time sync, kick,
        // close) ALWAYS preempt ephemeral high-frequency kart telemetry packets!
        tokio::select! {
            biased;
            ctrl = ctrl_rx.recv() => {
                match ctrl {
                    Some(CtrlFrame::Bytes(frame)) => {
                        match tokio::time::timeout(WS_WRITE_TIMEOUT, write_half.write_all(&frame)).await {
                            Ok(Ok(())) => {}
                            _ => break,
                        }
                    }
                    Some(CtrlFrame::Close) => {
                        let close_frame = encode_server_ws_frame(0x8, &[]);
                        let _ = tokio::time::timeout(
                            Duration::from_secs(2),
                            write_half.write_all(&close_frame),
                        )
                        .await;
                        let _ = tokio::time::timeout(Duration::from_secs(1), write_half.shutdown()).await;
                        break;
                    }
                    None => break,
                }
            }
            relay = relay_rx.recv() => {
                match relay {
                    Some(frame) => {
                        match tokio::time::timeout(WS_WRITE_TIMEOUT, write_half.write_all(&frame)).await {
                            Ok(Ok(())) => {}
                            _ => break,
                        }
                    }
                    None => break,
                }
            }
        }
    }
    closed_flag.store(true, Ordering::Release);
    closed_notify.notify_waiters();
}

#[derive(Clone)]
struct RoomHandle {
    instance_id: u64,
    cmd_tx: mpsc::Sender<RoomCmdMsg>,
    relay_tx: mpsc::Sender<RoomRelayMsg>,
}

#[derive(Clone)]
struct ActiveRoom {
    code: String,
    slot: u8,
    handle: RoomHandle,
}

struct RoomRelayMsg {
    sender_cid: u64,
    sender_slot: u8,
    payload: Vec<u8>,
}

enum JoinRoomResult {
    Joined,
    Rejected(String),
    RoomClosed,
}

enum RoomCmdMsg {
    Join {
        cid: u64,
        name: String,
        rp: u32,
        kart_id: i16,
        kart_folder: String,
        char_name: String,
        password: Option<String>,
        auth_license_level: u8,
        auth_unlock_all: bool,
        sender: ClientSender,
        active_room: Arc<RwLock<Option<ActiveRoom>>>,
        reply: oneshot::Sender<JoinRoomResult>,
    },
    Leave {
        cid: u64,
        reply: Option<oneshot::Sender<()>>,
    },
    UpdateMember {
        cid: u64,
        slot: u8,
        rename_to: Option<String>,
        kart_id: Option<i16>,
        kart_folder: Option<String>,
        char_name: Option<String>,
        ready: Option<bool>,
        team: Option<u8>,
    },
    UpdateSettings {
        cid: u64,
        slot: u8,
        settings: RoomSettings,
    },
    UpdateRoomMeta {
        cid: u64,
        slot: u8,
        room_name: Option<String>,
        password: Option<String>,
    },
    TransferOwner {
        cid: u64,
        slot: u8,
        target_slot: u8,
    },
    KickMember {
        cid: u64,
        slot: u8,
        target_slot: u8,
    },
    StartRace {
        cid: u64,
        slot: u8,
    },
    ReportLoaded {
        cid: u64,
        slot: u8,
        race_id: u32,
    },
    ReportFinished {
        cid: u64,
        slot: u8,
        race_id: u32,
        finish_time_ms: u32,
    },
    ReturnToLobby {
        cid: u64,
        slot: u8,
    },
    Chat {
        cid: u64,
        slot: u8,
        text: String,
    },
    UpdateMemberProgress {
        cid: u64,
        rp: u32,
        license_level: Option<u8>,
        unlock_all: Option<bool>,
    },
}

struct RoomActorMember {
    cid: u64,
    sender: ClientSender,
    active_room: Arc<RwLock<Option<ActiveRoom>>>,
    auth_license_level: u8,
    auth_unlock_all: bool,
    member: RoomMember,
}

/// Per-room, zero-allocation proximity & load-aware telemetry relay filter.
/// Tracks each racer's latest world position and per-(sender, recipient) transmit cadence +
/// discrete state signatures so:
/// - Wheel-to-wheel peers (`<= 45 m`) receive up to `server_max_hz` (60 Hz peak under light load).
/// - Mid-range (`45..=120 m`) and far (`> 120 m`) peers scale smoothly down to `30 / 15 / 10 Hz`
///   with a hard lower bound of `10 Hz` (`SYNC_MIN_FAR_HZ`).
/// - Discrete gameplay events (`GameKartBumpPacket`, `GameControlPacket`) and state edges
///   (drift/boost toggles, lap advances, race finishes) ALWAYS pass through immediately.
struct RoomRelayFilter {
    slot_pos: [Option<Vec3>; MAX_ROOM_SLOTS],
    pair_last_tx_us: [[u64; MAX_ROOM_SLOTS]; MAX_ROOM_SLOTS],
    pair_last_sig: [[u16; MAX_ROOM_SLOTS]; MAX_ROOM_SLOTS],
}

impl Default for RoomRelayFilter {
    fn default() -> Self {
        Self {
            slot_pos: [None; MAX_ROOM_SLOTS],
            pair_last_tx_us: [[0; MAX_ROOM_SLOTS]; MAX_ROOM_SLOTS],
            pair_last_sig: [[0; MAX_ROOM_SLOTS]; MAX_ROOM_SLOTS],
        }
    }
}

impl RoomRelayFilter {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn clear_slot(&mut self, slot: u8) {
        let idx = slot as usize;
        if idx >= MAX_ROOM_SLOTS {
            return;
        }
        self.slot_pos[idx] = None;
        for other in 0..MAX_ROOM_SLOTS {
            self.pair_last_tx_us[idx][other] = 0;
            self.pair_last_tx_us[other][idx] = 0;
            self.pair_last_sig[idx][other] = 0;
            self.pair_last_sig[other][idx] = 0;
        }
    }
}

struct RoomState {
    code: String,
    room_name: String,
    password: Option<String>,
    instance_id: u64,
    owner_slot: u8,
    phase: RoomPhase,
    race_id: u32,
    loading_started_ms: u32,
    race_start_server_us: u64,
    finish_countdown_end_us: u64,
    all_finished_return_us: Option<u64>,
    sync_hz: u8,
    last_sync_hz_broadcast_us: u64,
    relay_filter: RoomRelayFilter,
    winner_slot: Option<u8>,
    settings: RoomSettings,
    /// When the room owner picked `"random"` in Lobby, preserves `"random"` across Loading/Racing
    /// so returning to Lobby restores `"random"` and the next Start rolls a fresh random track.
    lobby_track_id: Option<String>,
    last_random_track: Option<String>,
    members: Vec<RoomActorMember>,
    notice: Option<String>,
}

impl RoomState {
    fn active_racer_count(&self) -> usize {
        self.members.iter().filter(|m| m.member.in_race).count()
    }

    fn loaded_count(&self) -> usize {
        self.members
            .iter()
            .filter(|m| m.member.in_race && m.member.loaded)
            .count()
    }

    fn all_members_loaded(&self) -> bool {
        let mut any = false;
        for m in &self.members {
            if m.member.in_race {
                any = true;
                if !m.member.loaded {
                    return false;
                }
            }
        }
        any
    }

    fn all_members_finished(&self) -> bool {
        let mut any = false;
        for m in &self.members {
            if m.member.in_race {
                any = true;
                if !m.member.finished {
                    return false;
                }
            }
        }
        any
    }

    fn abort_empty_race_to_lobby(&mut self) {
        let owner_slot = self
            .members
            .iter()
            .find(|m| m.member.slot == self.owner_slot)
            .or_else(|| self.members.first())
            .map(|m| m.member.slot)
            .unwrap_or(self.owner_slot);
        self.owner_slot = owner_slot;
        self.phase = RoomPhase::Lobby;
        if let Some(orig_track) = self.lobby_track_id.take() {
            self.settings.track_id = orig_track;
        }
        self.loading_started_ms = 0;
        self.race_start_server_us = 0;
        self.finish_countdown_end_us = 0;
        self.all_finished_return_us = None;
        self.relay_filter.reset();
        self.winner_slot = None;
        for entry in &mut self.members {
            let m = &mut entry.member;
            let was_waiting = !m.in_race;
            m.is_owner = m.slot == owner_slot;
            m.in_race = false;
            m.ready = if m.is_owner {
                true
            } else if was_waiting {
                m.ready
            } else {
                false
            };
            m.loaded = false;
            m.finished = false;
            m.finish_time_ms = None;
        }
        self.notice = Some("All racers left — returned to room lobby".into());
    }

    fn finalize_race_to_lobby(&mut self) {
        let winner = self
            .members
            .iter()
            .filter(|m| {
                m.member.in_race
                    && m.member.finished
                    && m.member.finish_time_ms.is_some_and(|t| t < u32::MAX)
            })
            .min_by_key(|m| (m.member.finish_time_ms.unwrap_or(u32::MAX), m.member.slot))
            .map(|m| (m.member.slot, m.member.name.clone()));
        let (winner_slot, winner_name) = winner.unwrap_or_else(|| {
            self.members
                .iter()
                .find(|m| m.member.slot == self.owner_slot)
                .or_else(|| self.members.iter().find(|m| m.member.in_race))
                .or_else(|| self.members.first())
                .map(|m| (m.member.slot, m.member.name.clone()))
                .unwrap_or((self.owner_slot, "Racer".into()))
        });

        self.owner_slot = winner_slot;
        self.phase = RoomPhase::Lobby;
        if let Some(orig_track) = self.lobby_track_id.take() {
            self.settings.track_id = orig_track;
        }
        self.loading_started_ms = 0;
        self.race_start_server_us = 0;
        self.finish_countdown_end_us = 0;
        self.all_finished_return_us = None;
        self.relay_filter.reset();
        self.winner_slot = Some(winner_slot);
        for entry in &mut self.members {
            let m = &mut entry.member;
            let was_waiting = !m.in_race;
            m.is_owner = m.slot == winner_slot;
            m.in_race = false;
            m.ready = if m.is_owner {
                true
            } else if was_waiting {
                m.ready
            } else {
                false
            };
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
            room_name: self.room_name.clone(),
            has_password: self.password.is_some(),
            you_slot,
            owner_slot: self.owner_slot,
            phase: self.phase,
            race_id: self.race_id,
            server_now_ms: (server_now_us / 1000).min(u32::MAX as u64) as u32,
            server_race_start_ms: (self.race_start_server_us / 1000).min(u32::MAX as u64) as u32,
            server_now_us,
            server_race_start_us: self.race_start_server_us,
            finish_countdown_end_us: self.finish_countdown_end_us,
            sync_hz: self.sync_hz,
            winner_slot: self.winner_slot,
            settings: self.settings.clone(),
            members: self.members.iter().map(|m| m.member.clone()).collect(),
            notice: self.notice.clone(),
        }
    }

    fn listing(&self) -> RoomListing {
        let owner_name = self
            .members
            .iter()
            .find(|m| m.member.is_owner)
            .or_else(|| self.members.first())
            .map(|m| m.member.name.clone())
            .unwrap_or_else(|| "Host".into());
        RoomListing {
            room_code: self.code.clone(),
            room_name: self.room_name.clone(),
            has_password: self.password.is_some(),
            owner_name,
            track_id: self.settings.track_id.clone(),
            mode: self.settings.mode.clone(),
            speed_type: self.settings.speed_type,
            player_count: self.members.len(),
            max_players: MAX_ROOM_SLOTS,
            phase: self.phase,
        }
    }

    fn first_free_slot(&self) -> Option<u8> {
        (0..MAX_ROOM_SLOTS as u8)
            .find(|&s| !self.members.iter().any(|m| m.member.slot == s))
    }

    fn find_member_mut(&mut self, slot: u8) -> Option<&mut RoomActorMember> {
        self.members.iter_mut().find(|m| m.member.slot == slot)
    }

    fn next_deadline(&self, start: TokioInstant) -> Option<TokioInstant> {
        if self.phase == RoomPhase::Loading {
            let target_ms = (self.loading_started_ms as u64).saturating_add(LOAD_BARRIER_TIMEOUT_MS as u64);
            return Some(start + Duration::from_millis(target_ms));
        }
        if self.phase == RoomPhase::Racing && self.finish_countdown_end_us > 0 {
            let target_us = self
                .all_finished_return_us
                .map(|t| t.min(self.finish_countdown_end_us))
                .unwrap_or(self.finish_countdown_end_us);
            return Some(start + Duration::from_micros(target_us));
        }
        None
    }

    fn broadcast_snapshot(&self, now_us: u64) {
        for entry in &self.members {
            let snap = self.snapshot_for(entry.member.slot, now_us);
            entry.sender.try_send_server_msg(&RoomServerMsg::Snapshot(snap));
        }
    }
}

/// Independent per-room actor task scheduled across all Tokio worker cores.
async fn run_room_actor(
    mut room: RoomState,
    handle: RoomHandle,
    mut cmd_rx: mpsc::Receiver<RoomCmdMsg>,
    mut relay_rx: mpsc::Receiver<RoomRelayMsg>,
    registry: Arc<ServerRegistry>,
) {
    // Emit initial room snapshot to the room creator and update lobby clients immediately.
    room.sync_hz = registry
        .update_room_listing(&room.code, room.instance_id, room.listing())
        .await;
    room.broadcast_snapshot(registry.now_us());

    loop {
        let deadline_opt = room.next_deadline(registry.start);
        let sleep_fut = async {
            if let Some(deadline) = deadline_opt {
                tokio::time::sleep_until(deadline).await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        tokio::pin!(sleep_fut);

        tokio::select! {
            biased;
            cmd_opt = cmd_rx.recv() => {
                let Some(cmd) = cmd_opt else {
                    break;
                };
                let keep_alive = handle_room_cmd(&mut room, &handle, cmd, &registry).await;
                if !keep_alive {
                    break;
                }
            }
            relay_opt = relay_rx.recv() => {
                let Some(msg) = relay_opt else {
                    break;
                };
                // Zero-copy fan-out with per-recipient proximity + server-load decimation:
                // - Lazily frame once into `Arc<Vec<u8>>` only if at least one peer receives it.
                // - Non-kart discrete events (`GameKartBumpPacket`, `GameControlPacket`) and
                //   kart state edges (drift/boost toggles, lap advance, finish) ALWAYS pass immediately.
                // - While a match is in progress, late-joiners waiting for the next round neither
                //   inject nor receive live race telemetry frames.
                let filter_active = room.phase != RoomPhase::Lobby;
                if filter_active
                    && !room
                        .members
                        .iter()
                        .any(|m| m.cid == msg.sender_cid && m.member.in_race)
                {
                    continue;
                }
                let now_us = registry.now_us();
                let server_max_hz = registry.target_sync_hz();
                if room.phase == RoomPhase::Racing
                    && room.sync_hz != server_max_hz
                    && now_us.saturating_sub(room.last_sync_hz_broadcast_us) >= 2_000_000
                {
                    room.sync_hz = server_max_hz;
                    room.last_sync_hz_broadcast_us = now_us;
                    room.broadcast_snapshot(now_us);
                }

                let sender_idx = msg.sender_slot as usize;
                let kart_info = if sender_idx < MAX_ROOM_SLOTS {
                    peek_kart_relay_info(&msg.payload)
                } else {
                    None
                };
                if let Some(info) = kart_info {
                    room.relay_filter.slot_pos[sender_idx] = Some(info.pos);
                }

                let mut wire: Option<Arc<Vec<u8>>> = None;
                for peer in &room.members {
                    if peer.cid == msg.sender_cid || (filter_active && !peer.member.in_race) {
                        continue;
                    }
                    let should_send = if let Some(info) = kart_info {
                        let peer_idx = peer.member.slot as usize;
                        if peer_idx < MAX_ROOM_SLOTS {
                            let dist_m = room.relay_filter.slot_pos[peer_idx]
                                .map(|p| p.distance(info.pos));
                            let min_interval_us =
                                adaptive_sync_interval_ms(dist_m, server_max_hz) as u64 * 1_000;
                            let state_sig: u16 = ((info.flags0 & 0x01) as u16)
                                | ((((info.flags0 >> 4) & 0x01) as u16) << 1)
                                | ((info.finished as u16) << 2)
                                | (((info.lap & 0xff) as u16) << 8);
                            let last_tx = room.relay_filter.pair_last_tx_us[sender_idx][peer_idx];
                            let last_sig = room.relay_filter.pair_last_sig[sender_idx][peer_idx];
                            let state_edge = last_tx == 0 || state_sig != last_sig;
                            if state_edge || now_us.saturating_sub(last_tx) >= min_interval_us {
                                room.relay_filter.pair_last_tx_us[sender_idx][peer_idx] = now_us;
                                room.relay_filter.pair_last_sig[sender_idx][peer_idx] = state_sig;
                                true
                            } else {
                                false
                            }
                        } else {
                            true
                        }
                    } else {
                        true
                    };
                    if should_send {
                        let frame = wire.get_or_insert_with(|| {
                            let packed = pack_relay_frame(msg.sender_slot, &msg.payload);
                            Arc::new(encode_server_ws_frame(0x2, &packed))
                        });
                        peer.sender.try_send_relay(Arc::clone(frame));
                    }
                }
            }
            () = &mut sleep_fut => {
                let now_us = registry.now_us();
                let now_ms = (now_us / 1000).min(u32::MAX as u64) as u32;
                let mut changed = false;
                if room.phase == RoomPhase::Loading
                    && now_ms.saturating_sub(room.loading_started_ms) >= LOAD_BARRIER_TIMEOUT_MS
                {
                    room.phase = RoomPhase::Racing;
                    room.race_start_server_us = now_us.saturating_add(SYNC_COUNTDOWN_LEAD_US);
                    room.notice = Some("Load sync timeout — starting race!".into());
                    changed = true;
                } else if room.phase == RoomPhase::Racing
                    && room.finish_countdown_end_us > 0
                    && (now_us >= room.finish_countdown_end_us
                        || room.all_finished_return_us.is_some_and(|t| now_us >= t))
                {
                    room.finalize_race_to_lobby();
                    changed = true;
                }
                if changed {
                    room.sync_hz = registry
                        .update_room_listing(&room.code, room.instance_id, room.listing())
                        .await;
                    room.broadcast_snapshot(now_us);
                }
            }
        }
    }

    registry
        .remove_room_if_instance(&room.code, room.instance_id)
        .await;
}

/// Processes a single room control command inside the room's dedicated actor task.
/// Returns `false` when the room becomes empty and the actor task should exit.
async fn handle_room_cmd(
    room: &mut RoomState,
    handle: &RoomHandle,
    cmd: RoomCmdMsg,
    registry: &Arc<ServerRegistry>,
) -> bool {
    match cmd {
        RoomCmdMsg::Join {
            cid,
            name,
            rp,
            kart_id,
            kart_folder,
            char_name,
            password,
            auth_license_level,
            auth_unlock_all,
            sender,
            active_room,
            reply,
        } => {
            if room.members.is_empty() {
                let _ = reply.send(JoinRoomResult::RoomClosed);
                return false;
            }
            if !can_enter_speed_channel(
                auth_license_level,
                auth_unlock_all,
                room.settings.speed_type,
            ) {
                let _ = reply.send(JoinRoomResult::Rejected(speed_channel_license_error(
                    room.settings.speed_type,
                )));
                return true;
            }
            let Some(slot) = room.first_free_slot() else {
                let _ = reply.send(JoinRoomResult::Rejected(format!(
                    "Room {} is full ({MAX_ROOM_SLOTS}/{MAX_ROOM_SLOTS})",
                    room.code
                )));
                return true;
            };
            if let Some(ref expected) = room.password {
                let provided = password.as_deref().and_then(normalize_room_password);
                if provided.is_none() {
                    let _ = reply.send(JoinRoomResult::Rejected("Room password required".into()));
                    return true;
                }
                if provided.as_deref() != Some(expected.as_str()) {
                    let _ = reply.send(JoinRoomResult::Rejected("Incorrect room password".into()));
                    return true;
                }
            }
            let red_cnt = room.members.iter().filter(|m| m.member.team == 0).count();
            let blue_cnt = room.members.iter().filter(|m| m.member.team == 1).count();
            let balanced_team = if red_cnt <= blue_cnt { 0 } else { 1 };
            let active = ActiveRoom {
                code: room.code.clone(),
                slot,
                handle: handle.clone(),
            };
            if let Ok(mut guard) = active_room.write() {
                *guard = Some(active.clone());
            }
            room.members.push(RoomActorMember {
                cid,
                sender,
                active_room,
                auth_license_level,
                auth_unlock_all,
                member: RoomMember {
                    slot,
                    name: name.clone(),
                    rp,
                    license_level: auth_license_level,
                    team: balanced_team,
                    kart_id,
                    kart_folder,
                    char_name,
                    ready: false,
                    loaded: false,
                    is_owner: false,
                    finished: false,
                    finish_time_ms: None,
                    in_race: false,
                },
            });
            room.notice = Some(if room.phase == RoomPhase::Lobby {
                format!("{name} joined room {}", room.code)
            } else {
                format!("{name} entered room {} (waiting for next round)", room.code)
            });
            room.sync_hz = registry
                .set_client_room_and_listing(cid, Some(active), &room.code, room.instance_id, room.listing())
                .await;
            let _ = reply.send(JoinRoomResult::Joined);
            room.broadcast_snapshot(registry.now_us());
            true
        }
        RoomCmdMsg::Leave { cid, reply } => {
            let mut removed_name = None;
            let mut was_owner = false;
            let mut was_in_race = false;
            if let Some(idx) = room.members.iter().position(|m| m.cid == cid) {
                let entry = room.members.remove(idx);
                room.relay_filter.clear_slot(entry.member.slot);
                if let Ok(mut guard) = entry.active_room.write() {
                    if guard.as_ref().is_some_and(|a| a.handle.instance_id == room.instance_id) {
                        *guard = None;
                    }
                }
                was_owner = entry.member.is_owner;
                was_in_race = entry.member.in_race;
                removed_name = Some(entry.member.name);
            }
            registry
                .clear_client_room_if(cid, &room.code, room.instance_id)
                .await;
            if room.members.is_empty() {
                registry
                    .remove_room_if_instance(&room.code, room.instance_id)
                    .await;
                if let Some(tx) = reply {
                    let _ = tx.send(());
                }
                return false;
            }
            if was_owner {
                let next_idx = room
                    .members
                    .iter()
                    .position(|m| m.member.in_race)
                    .unwrap_or(0);
                if let Some(next_owner) = room.members.get_mut(next_idx) {
                    next_owner.member.is_owner = true;
                    next_owner.member.ready = true;
                    room.owner_slot = next_owner.member.slot;
                    room.notice = Some(format!("Host migrated to {}", next_owner.member.name));
                }
            } else if let Some(name) = removed_name {
                room.notice = Some(format!("{name} left the room"));
            }
            let now_us = registry.now_us();
            if room.phase != RoomPhase::Lobby && room.active_racer_count() == 0 {
                room.abort_empty_race_to_lobby();
            } else if was_in_race && room.phase == RoomPhase::Loading && room.all_members_loaded() {
                room.phase = RoomPhase::Racing;
                room.race_start_server_us = now_us.saturating_add(SYNC_COUNTDOWN_LEAD_US);
                room.notice = Some(format!(
                    "All {} remaining racer(s) loaded — 3-2-1 GO!",
                    room.active_racer_count()
                ));
            } else if was_in_race && room.phase == RoomPhase::Racing && room.all_members_finished() {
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
                    .filter(|m| m.member.in_race)
                    .all(|m| m.member.finish_time_ms.is_some_and(|t| t < u32::MAX));
                room.notice = Some(if all_crossed {
                    "All remaining racer(s) finished! Returning to room...".into()
                } else {
                    "Race over! Returning to room...".into()
                });
            }
            room.sync_hz = registry
                .update_room_listing(&room.code, room.instance_id, room.listing())
                .await;
            room.broadcast_snapshot(now_us);
            if let Some(tx) = reply {
                let _ = tx.send(());
            }
            true
        }
        RoomCmdMsg::UpdateMember {
            cid,
            slot,
            rename_to,
            kart_id,
            kart_folder,
            char_name,
            ready,
            team,
        } => {
            if let Some(entry) = room.members.iter_mut().find(|m| m.cid == cid && m.member.slot == slot) {
                let m = &mut entry.member;
                if let Some(new_name) = rename_to {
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
                room.notice = None;
                room.broadcast_snapshot(registry.now_us());
                registry
                    .update_room_listing(&room.code, room.instance_id, room.listing())
                    .await;
            }
            true
        }
        RoomCmdMsg::UpdateSettings {
            cid,
            slot,
            mut settings,
        } => {
            let Some(sender) = room
                .members
                .iter()
                .find(|m| m.cid == cid && m.member.slot == slot)
                .map(|m| (m.sender.clone(), m.auth_license_level, m.auth_unlock_all))
            else {
                return true;
            };
            let (owner_tx, owner_lic, owner_unlock_all) = sender;
            if room.owner_slot != slot {
                owner_tx.try_send_server_msg(&RoomServerMsg::Error {
                    message: "Only the room owner can modify settings or start the race".into(),
                });
                return true;
            }
            settings.speed_type = canonical_speed_type(settings.speed_type.min(5));
            settings.ai_count = settings.ai_count.min(7);
            if settings.track_id.trim().is_empty() {
                settings.track_id = "village_R01".into();
            }
            settings.mode = match settings.mode.trim().to_ascii_lowercase().as_str() {
                "speedteam" | "speed_team" => "speedteam".into(),
                "item" | "itemindi" | "item_indi" => "item".into(),
                "itemteam" | "item_team" => "itemteam".into(),
                _ => "speed".into(),
            };
            if !can_enter_speed_channel(owner_lic, owner_unlock_all, settings.speed_type) {
                owner_tx.try_send_server_msg(&RoomServerMsg::Error {
                    message: speed_channel_license_error(settings.speed_type),
                });
                return true;
            }
            let blocked_members: Vec<String> = room
                .members
                .iter()
                .filter_map(|m| {
                    (!can_enter_speed_channel(
                        m.auth_license_level,
                        m.auth_unlock_all,
                        settings.speed_type,
                    ))
                    .then(|| m.member.name.clone())
                })
                .collect();
            if !blocked_members.is_empty() {
                let req = required_license_name_en(settings.speed_type);
                let ch = speed_channel_name_en(settings.speed_type);
                owner_tx.try_send_server_msg(&RoomServerMsg::Error {
                    message: format!(
                        "Cannot switch to {ch} channel: {} require {req} license",
                        blocked_members.join(", ")
                    ),
                });
                return true;
            }
            let map_or_mode_changed = !room
                .settings
                .track_id
                .eq_ignore_ascii_case(&settings.track_id)
                || !room.settings.mode.eq_ignore_ascii_case(&settings.mode)
                || room.settings.speed_type != settings.speed_type;
            room.settings = settings;
            room.lobby_track_id = None;
            if map_or_mode_changed && room.phase == RoomPhase::Lobby {
                let mut cleared_any = false;
                for entry in &mut room.members {
                    if !entry.member.is_owner && entry.member.ready {
                        entry.member.ready = false;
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
            room.broadcast_snapshot(registry.now_us());
            registry
                .update_room_listing(&room.code, room.instance_id, room.listing())
                .await;
            true
        }
        RoomCmdMsg::UpdateRoomMeta {
            cid,
            slot,
            room_name,
            password,
        } => {
            let Some(owner_tx) = room
                .members
                .iter()
                .find(|m| m.cid == cid && m.member.slot == slot)
                .map(|m| m.sender.clone())
            else {
                return true;
            };
            if room.owner_slot != slot {
                owner_tx.try_send_server_msg(&RoomServerMsg::Error {
                    message: "Only the room owner can modify room name or password".into(),
                });
                return true;
            }
            let mut name_changed = false;
            if let Some(rn) = room_name {
                let clean = normalize_room_name(&rn);
                if clean != room.room_name {
                    room.room_name = clean;
                    name_changed = true;
                }
            }
            let mut pw_changed: Option<bool> = None;
            if let Some(pw) = password {
                let next_pw = normalize_room_password(&pw);
                if next_pw != room.password {
                    pw_changed = Some(next_pw.is_some());
                    room.password = next_pw;
                }
            }
            if name_changed || pw_changed.is_some() {
                room.notice = Some(
                    match (name_changed, pw_changed) {
                        (true, Some(true)) => "Room name and password updated",
                        (true, Some(false)) => "Room name updated · password removed",
                        (true, None) => "Room name updated",
                        (false, Some(true)) => "Room password updated",
                        (false, Some(false)) => "Room password removed",
                        (false, None) => "Room settings updated",
                    }
                    .into(),
                );
                room.broadcast_snapshot(registry.now_us());
                registry
                    .update_room_listing(&room.code, room.instance_id, room.listing())
                    .await;
            }
            true
        }
        RoomCmdMsg::TransferOwner {
            cid,
            slot,
            target_slot,
        } => {
            let Some(owner_tx) = room
                .members
                .iter()
                .find(|m| m.cid == cid && m.member.slot == slot)
                .map(|m| m.sender.clone())
            else {
                return true;
            };
            if room.owner_slot != slot {
                owner_tx.try_send_server_msg(&RoomServerMsg::Error {
                    message: "Only the room owner can modify settings or start the race".into(),
                });
                return true;
            }
            if room.find_member_mut(target_slot).is_none() {
                owner_tx.try_send_server_msg(&RoomServerMsg::Error {
                    message: format!("Slot {target_slot} not in room"),
                });
                return true;
            }
            let mut new_host_name = String::new();
            for entry in &mut room.members {
                entry.member.is_owner = entry.member.slot == target_slot;
                if entry.member.is_owner {
                    entry.member.ready = true;
                    new_host_name = entry.member.name.clone();
                }
            }
            room.owner_slot = target_slot;
            room.notice = Some(format!("Room host transferred to {new_host_name}"));
            room.broadcast_snapshot(registry.now_us());
            registry
                .update_room_listing(&room.code, room.instance_id, room.listing())
                .await;
            true
        }
        RoomCmdMsg::KickMember {
            cid,
            slot,
            target_slot,
        } => {
            let Some(owner_tx) = room
                .members
                .iter()
                .find(|m| m.cid == cid && m.member.slot == slot)
                .map(|m| m.sender.clone())
            else {
                return true;
            };
            if room.owner_slot != slot {
                owner_tx.try_send_server_msg(&RoomServerMsg::Error {
                    message: "Only the room owner can modify settings or start the race".into(),
                });
                return true;
            }
            if target_slot == room.owner_slot {
                owner_tx.try_send_server_msg(&RoomServerMsg::Error {
                    message: "Room owner cannot kick themselves".into(),
                });
                return true;
            }
            let Some(pos) = room.members.iter().position(|m| m.member.slot == target_slot) else {
                return true;
            };
            let kicked = room.members.remove(pos);
            room.relay_filter.clear_slot(kicked.member.slot);
            let kicked_in_race = kicked.member.in_race;
            if let Ok(mut guard) = kicked.active_room.write() {
                if guard.as_ref().is_some_and(|a| a.handle.instance_id == room.instance_id) {
                    *guard = None;
                }
            }
            room.notice = Some(format!("{} was removed by room owner", kicked.member.name));
            let now_us = registry.now_us();
            if room.phase != RoomPhase::Lobby && room.active_racer_count() == 0 {
                room.abort_empty_race_to_lobby();
            } else if kicked_in_race && room.phase == RoomPhase::Loading && room.all_members_loaded() {
                room.phase = RoomPhase::Racing;
                room.race_start_server_us = now_us.saturating_add(SYNC_COUNTDOWN_LEAD_US);
                room.notice = Some(format!(
                    "All {} remaining racer(s) loaded — 3-2-1 GO!",
                    room.active_racer_count()
                ));
            } else if kicked_in_race && room.phase == RoomPhase::Racing && room.all_members_finished() {
                if room.finish_countdown_end_us == 0 {
                    room.finish_countdown_end_us = now_us.saturating_add(FINISH_ALL_SETTLE_US);
                }
                room.all_finished_return_us = Some(
                    now_us
                        .saturating_add(FINISH_ALL_SETTLE_US)
                        .min(room.finish_countdown_end_us),
                );
                room.notice = Some("Race over! Returning to room...".into());
            }
            registry
                .clear_client_room_if(kicked.cid, &room.code, room.instance_id)
                .await;
            kicked.sender.try_send_server_msg(&RoomServerMsg::Kicked {
                reason: "Removed by room owner".into(),
            });
            room.sync_hz = registry
                .update_room_listing(&room.code, room.instance_id, room.listing())
                .await;
            room.broadcast_snapshot(now_us);
            true
        }
        RoomCmdMsg::StartRace { cid, slot } => {
            let Some(owner_tx) = room
                .members
                .iter()
                .find(|m| m.cid == cid && m.member.slot == slot)
                .map(|m| m.sender.clone())
            else {
                return true;
            };
            if room.owner_slot != slot {
                owner_tx.try_send_server_msg(&RoomServerMsg::Error {
                    message: "Only the room owner can modify settings or start the race".into(),
                });
                return true;
            }
            if room.phase == RoomPhase::Loading
                || (room.phase == RoomPhase::Racing
                    && room.active_racer_count() > 0
                    && room.members.len() > 1)
            {
                owner_tx.try_send_server_msg(&RoomServerMsg::Error {
                    message: "A race is already in progress in this room".into(),
                });
                return true;
            }
            let unlicensed: Vec<String> = room
                .members
                .iter()
                .filter_map(|m| {
                    (!can_enter_speed_channel(
                        m.auth_license_level,
                        m.auth_unlock_all,
                        room.settings.speed_type,
                    ))
                    .then(|| m.member.name.clone())
                })
                .collect();
            if !unlicensed.is_empty() {
                let req = required_license_name_en(room.settings.speed_type);
                let ch = speed_channel_name_en(room.settings.speed_type);
                owner_tx.try_send_server_msg(&RoomServerMsg::Error {
                    message: format!(
                        "Cannot start {ch} race: {} require {req} license",
                        unlicensed.join(", ")
                    ),
                });
                return true;
            }
            let unready: Vec<String> = room
                .members
                .iter()
                .filter(|m| m.member.slot != room.owner_slot && !m.member.ready)
                .map(|m| m.member.name.clone())
                .collect();
            if !unready.is_empty() {
                let total_guests = room.members.len().saturating_sub(1);
                let ready_guests = total_guests.saturating_sub(unready.len());
                owner_tx.try_send_server_msg(&RoomServerMsg::Error {
                    message: format!(
                        "All players must press READY before starting ({ready_guests}/{total_guests} ready; waiting on {})",
                        unready.join(", ")
                    ),
                });
                return true;
            }
            let now_us = registry.now_us();
            let now_ms = (now_us / 1000).min(u32::MAX as u64) as u32;
            let is_random = room.settings.track_id.trim().eq_ignore_ascii_case("random")
                || room
                    .lobby_track_id
                    .as_deref()
                    .is_some_and(|t| t.trim().eq_ignore_ascii_case("random"));
            if is_random {
                let picked =
                    registry.pick_random_track(&room.settings.mode, room.last_random_track.as_deref());
                room.lobby_track_id = Some("random".into());
                room.last_random_track = Some(picked.clone());
                room.settings.track_id = picked;
            }
            room.phase = RoomPhase::Loading;
            room.race_id = room.race_id.saturating_add(1);
            room.loading_started_ms = now_ms;
            room.race_start_server_us = 0;
            room.finish_countdown_end_us = 0;
            room.all_finished_return_us = None;
            room.relay_filter.reset();
            room.winner_slot = None;
            for entry in &mut room.members {
                entry.member.in_race = true;
                entry.member.loaded = false;
                entry.member.finished = false;
                entry.member.finish_time_ms = None;
            }
            let total = room.active_racer_count();
            room.notice = Some(if total <= 1 {
                "Loading track & audio...".into()
            } else {
                format!("Loading track & audio (0/{total} ready)...")
            });
            room.sync_hz = registry
                .update_room_listing(&room.code, room.instance_id, room.listing())
                .await;
            room.broadcast_snapshot(now_us);
            true
        }
        RoomCmdMsg::ReportLoaded { cid, slot, race_id } => {
            if room.phase == RoomPhase::Loading && room.race_id == race_id {
                let mut changed = false;
                if let Some(entry) = room.members.iter_mut().find(|m| {
                    m.cid == cid && m.member.slot == slot && m.member.in_race
                }) {
                    if !entry.member.loaded {
                        entry.member.loaded = true;
                        changed = true;
                    }
                }
                if changed {
                    let now_us = registry.now_us();
                    let loaded = room.loaded_count();
                    let total = room.active_racer_count();
                    if room.all_members_loaded() {
                        room.phase = RoomPhase::Racing;
                        room.race_start_server_us = now_us.saturating_add(SYNC_COUNTDOWN_LEAD_US);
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
                    room.sync_hz = registry
                        .update_room_listing(&room.code, room.instance_id, room.listing())
                        .await;
                    room.broadcast_snapshot(now_us);
                }
            }
            true
        }
        RoomCmdMsg::ReportFinished {
            cid,
            slot,
            race_id,
            finish_time_ms,
        } => {
            if room.phase == RoomPhase::Racing && room.race_id == race_id {
                let mut finisher_name = String::new();
                let mut changed = false;
                if let Some(entry) = room.members.iter_mut().find(|m| {
                    m.cid == cid && m.member.slot == slot && m.member.in_race
                }) {
                    if !entry.member.finished {
                        entry.member.finished = true;
                        entry.member.finish_time_ms = Some(finish_time_ms);
                        finisher_name = entry.member.name.clone();
                        changed = true;
                    }
                }
                if changed {
                    let now_us = registry.now_us();
                    if room.finish_countdown_end_us == 0 {
                        room.finish_countdown_end_us = now_us.saturating_add(FINISH_RETURN_WAIT_US);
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
                            .filter(|m| m.member.in_race)
                            .all(|m| m.member.finish_time_ms.is_some_and(|t| t < u32::MAX));
                        room.notice = Some(if all_crossed {
                            format!(
                                "All {} racer(s) finished! Returning to room...",
                                room.active_racer_count()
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
                    room.broadcast_snapshot(now_us);
                    registry
                        .update_room_listing(&room.code, room.instance_id, room.listing())
                        .await;
                }
            }
            true
        }
        RoomCmdMsg::ReturnToLobby { cid, slot } => {
            let Some(owner_tx) = room
                .members
                .iter()
                .find(|m| m.cid == cid && m.member.slot == slot)
                .map(|m| m.sender.clone())
            else {
                return true;
            };
            if room.owner_slot != slot {
                owner_tx.try_send_server_msg(&RoomServerMsg::Error {
                    message: "Only the room owner can modify settings or start the race".into(),
                });
                return true;
            }
            room.phase = RoomPhase::Lobby;
            if let Some(orig_track) = room.lobby_track_id.take() {
                room.settings.track_id = orig_track;
            }
            room.loading_started_ms = 0;
            room.race_start_server_us = 0;
            room.finish_countdown_end_us = 0;
            room.all_finished_return_us = None;
            room.relay_filter.reset();
            for entry in &mut room.members {
                let was_waiting = !entry.member.in_race;
                entry.member.in_race = false;
                entry.member.ready = if entry.member.is_owner {
                    true
                } else if was_waiting {
                    entry.member.ready
                } else {
                    false
                };
                entry.member.loaded = false;
                entry.member.finished = false;
                entry.member.finish_time_ms = None;
            }
            room.notice = Some("Returned to room lobby".into());
            room.sync_hz = registry
                .update_room_listing(&room.code, room.instance_id, room.listing())
                .await;
            room.broadcast_snapshot(registry.now_us());
            true
        }
        RoomCmdMsg::Chat { cid, slot, text } => {
            let sender_name = room
                .members
                .iter()
                .find(|m| m.cid == cid && m.member.slot == slot)
                .map(|m| m.member.name.clone())
                .unwrap_or_else(|| "Racer".to_string());
            let json = RoomServerMsg::Chat {
                slot,
                name: sender_name,
                text,
            }
            .to_json();
            let wire = Arc::new(encode_server_ws_frame(0x1, json.as_bytes()));
            for entry in &room.members {
                entry.sender.try_send_preencoded_ctrl(Arc::clone(&wire));
            }
            true
        }
        RoomCmdMsg::UpdateMemberProgress {
            cid,
            rp,
            license_level,
            unlock_all,
        } => {
            let mut changed = false;
            if let Some(entry) = room.members.iter_mut().find(|m| m.cid == cid) {
                if entry.member.rp != rp {
                    entry.member.rp = rp;
                    changed = true;
                }
                if let Some(lvl) = license_level {
                    entry.auth_license_level = lvl;
                    if entry.member.license_level != lvl {
                        entry.member.license_level = lvl;
                        changed = true;
                    }
                }
                if let Some(ua) = unlock_all {
                    entry.auth_unlock_all = ua;
                }
            }
            if changed {
                room.broadcast_snapshot(registry.now_us());
            }
            true
        }
    }
}

struct LoadingLease {
    claim_id: String,
    expires_at: TokioInstant,
}

struct ClientRecord {
    sender: ClientSender,
    active_room: Arc<RwLock<Option<ActiveRoom>>>,
    auth_username: Option<String>,
    auth_rp: u32,
    auth_license_level: u8,
    auth_unlock_all: bool,
    claim_id: Option<String>,
    user_key: Option<String>,
    room: Option<ActiveRoom>,
}

struct RoomDirEntry {
    handle: RoomHandle,
    listing: RoomListing,
}

struct RegistryState {
    clients: HashMap<u64, ClientRecord>,
    loading_leases: HashMap<String, LoadingLease>,
    rooms: HashMap<String, RoomDirEntry>,
    next_client_id: u64,
    next_room_seq: u32,
    next_room_instance_id: u64,
}

impl RegistryState {
    fn reap_expired_leases(&mut self, now: TokioInstant) {
        self.loading_leases.retain(|_, l| now < l.expires_at);
    }

    fn find_live_user_conflict(&self, exclude_cid: Option<u64>, user_key: &str) -> Option<u64> {
        if user_key.is_empty() {
            return None;
        }
        self.clients.iter().find_map(|(&cid, c)| {
            (Some(cid) != exclude_cid && c.user_key.as_deref() == Some(user_key)).then_some(cid)
        })
    }

    fn build_room_list_frame(&self) -> Arc<Vec<u8>> {
        let mut rooms: Vec<RoomListing> = self.rooms.values().map(|e| e.listing.clone()).collect();
        rooms.sort_by(|a, b| a.room_code.cmp(&b.room_code));
        let json = RoomServerMsg::RoomList { rooms }.to_json();
        Arc::new(encode_server_ws_frame(0x1, json.as_bytes()))
    }

    fn broadcast_room_list_to_lobby(&self) {
        let frame = self.build_room_list_frame();
        for c in self.clients.values() {
            if c.room.is_none() {
                c.sender.try_send_preencoded_ctrl(Arc::clone(&frame));
            }
        }
    }

    fn probe_existing_ws_dead(&self, existing_cid: u64, now_us: u64) -> bool {
        let Some(ec) = self.clients.get(&existing_cid) else {
            return true;
        };
        if ec.sender.is_closed() {
            return true;
        }
        let idle_us = now_us.saturating_sub(ec.sender.last_activity_us());
        if idle_us >= WS_DEAD_TIMEOUT_SECS * 1_000_000 {
            true
        } else if idle_us >= WS_IDLE_PING_SECS * 1_000_000 {
            !ec.sender.try_send_ping(b"kr")
        } else {
            false
        }
    }

    fn detach_client_for_eviction(&mut self, cid: u64) -> Option<(ClientSender, Option<RoomHandle>)> {
        let rec = self.clients.remove(&cid)?;
        if let Ok(mut guard) = rec.active_room.write() {
            *guard = None;
        }
        Some((rec.sender, rec.room.map(|r| r.handle)))
    }
}

/// Lightweight global coordinator for single-session account leases, WebSocket session directory,
/// and room actor directory. Never touched on the 60 Hz race packet relay hot path (except for a
/// lock-free `AtomicU8` read of `target_sync_hz`).
pub(crate) struct ServerRegistry {
    start: TokioInstant,
    inner: AsyncMutex<RegistryState>,
    speed_tracks: Vec<String>,
    item_tracks: Vec<String>,
    random_seq: AtomicU64,
    /// Load-aware server telemetry ceiling (Hz), updated whenever room phase/membership changes.
    target_sync_hz: AtomicU8,
}

impl ServerRegistry {
    #[allow(dead_code)]
    pub(crate) fn new() -> Self {
        Self::with_vfs(None)
    }

    pub(crate) fn with_vfs(vfs: Option<&kr_rho::Vfs>) -> Self {
        let mut speed_tracks = Vec::new();
        let mut item_tracks = Vec::new();
        if let Some(v) = vfs {
            let catalog = kr_game::TrackCatalog::load(v);
            for tid in catalog.picker_track_ids(Some(v), false) {
                let is_item = catalog
                    .get(&tid)
                    .is_some_and(|m| m.game_type.eq_ignore_ascii_case("item"));
                if is_item {
                    item_tracks.push(tid);
                } else {
                    speed_tracks.push(tid);
                }
            }
        }
        if speed_tracks.is_empty() {
            speed_tracks = vec![
                "village_R01".into(),
                "village_R02".into(),
                "forest_R01".into(),
                "ice_R01".into(),
                "desert_R01".into(),
            ];
        }
        if item_tracks.is_empty() {
            item_tracks = vec![
                "village_I01".into(),
                "village_I02".into(),
                "forest_I01".into(),
                "ice_I01".into(),
                "desert_I01".into(),
            ];
        }
        Self {
            start: TokioInstant::now(),
            inner: AsyncMutex::new(RegistryState {
                clients: HashMap::new(),
                loading_leases: HashMap::new(),
                rooms: HashMap::new(),
                next_client_id: 1,
                next_room_seq: 1,
                next_room_instance_id: 1,
            }),
            speed_tracks,
            item_tracks,
            random_seq: AtomicU64::new(1),
            target_sync_hz: AtomicU8::new(SYNC_MAX_HZ),
        }
    }

    /// Lock-free read of the current server-wide telemetry sync ceiling (Hz), always bounded in
    /// `[SYNC_MIN_CLOSE_HZ, SYNC_MAX_HZ]`.
    pub(crate) fn target_sync_hz(&self) -> u8 {
        self.target_sync_hz
            .load(Ordering::Relaxed)
            .clamp(SYNC_MIN_CLOSE_HZ, SYNC_MAX_HZ)
    }

    fn refresh_target_sync_hz(&self, st: &RegistryState) -> u8 {
        let mut active_racing_rooms = 0usize;
        let mut active_racing_streams = 0usize;
        for entry in st.rooms.values() {
            if entry.listing.phase == RoomPhase::Racing && entry.listing.player_count > 1 {
                active_racing_rooms += 1;
                let n = entry.listing.player_count;
                active_racing_streams += n.saturating_mul(n.saturating_sub(1));
            }
        }
        let hz = load_aware_sync_hz(active_racing_rooms, active_racing_streams);
        self.target_sync_hz.store(hz, Ordering::Relaxed);
        self.target_sync_hz()
    }

    /// Authoritatively picks a fresh valid random track matching `mode` (`item`/`itemteam` vs speed),
    /// avoiding immediate back-to-back repeats when more than one candidate exists.
    pub(crate) fn pick_random_track(&self, mode: &str, exclude: Option<&str>) -> String {
        let low = mode.trim().to_ascii_lowercase();
        let want_item = matches!(low.as_str(), "item" | "itemindi" | "item_indi" | "itemteam" | "item_team");
        let base = if want_item {
            &self.item_tracks
        } else {
            &self.speed_tracks
        };
        let mut pool: Vec<&str> = base.iter().map(String::as_str).collect();
        if pool.len() > 1 {
            if let Some(prev) = exclude {
                pool.retain(|id| !id.eq_ignore_ascii_case(prev));
            }
        }
        if pool.is_empty() {
            return if want_item {
                "village_I01".into()
            } else {
                "village_R01".into()
            };
        }
        let seq = self.random_seq.fetch_add(1, Ordering::Relaxed);
        let time_ns = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let mut z = time_ns
            .wrapping_add(seq.wrapping_mul(0x9E37_79B9_7F4A_7C15))
            .wrapping_add((pool.len() as u64) << 17);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        pool[(z as usize) % pool.len()].to_string()
    }

    pub(crate) fn now_us(&self) -> u64 {
        self.start.elapsed().as_micros().min(i64::MAX as u128) as u64
    }

    pub(crate) fn now_ms(&self) -> u32 {
        (self.now_us() / 1000).min(u32::MAX as u64) as u32
    }

    pub(crate) fn normalize_user_key(name: &str) -> Option<String> {
        let trimmed: String = name.trim().chars().take(16).collect();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_ascii_lowercase())
        }
    }

    fn active_conflict_reason(display_name: &str) -> String {
        format!(
            "Account '{display_name}' is already active in another tab or device. Close the other session first."
        )
    }

    /// Acquires or refreshes a loading lease for HTTP login / `/api/session/claim` / `/api/profile`.
    pub(crate) async fn acquire_user_session(
        &self,
        display_name: &str,
        claim_id: Option<String>,
    ) -> Result<(), String> {
        let Some(user_key) = Self::normalize_user_key(display_name) else {
            return Ok(());
        };
        let display_clean = display_name.trim().to_string();
        let now = TokioInstant::now();
        let now_us = self.now_us();
        let mut evicted: Option<(u64, ClientSender, Option<RoomHandle>)> = None;

        let result = {
            let mut st = self.inner.lock().await;
            st.reap_expired_leases(now);
            let mut blocked: Option<String> = None;

            if let Some(existing_cid) = st.find_live_user_conflict(None, &user_key) {
                let same_claim = claim_id.is_some()
                    && st
                        .clients
                        .get(&existing_cid)
                        .and_then(|c| c.claim_id.as_deref())
                        == claim_id.as_deref();
                if !same_claim {
                    if st.probe_existing_ws_dead(existing_cid, now_us) {
                        if let Some((tx, room_h)) = st.detach_client_for_eviction(existing_cid) {
                            evicted = Some((existing_cid, tx, room_h));
                        }
                    } else {
                        blocked = Some(Self::active_conflict_reason(&display_clean));
                    }
                }
            }
            if blocked.is_none() {
                if let Some(lease) = st.loading_leases.get(&user_key) {
                    if now < lease.expires_at
                        && claim_id.as_deref() != Some(lease.claim_id.as_str())
                    {
                        blocked = Some(Self::active_conflict_reason(&display_clean));
                    }
                }
            }
            if let Some(reason) = blocked {
                Err(reason)
            } else {
                if let Some(cid) = claim_id {
                    st.loading_leases.insert(
                        user_key,
                        LoadingLease {
                            claim_id: cid,
                            expires_at: now + Duration::from_secs(LOADING_LEASE_TTL_SECS),
                        },
                    );
                }
                Ok(())
            }
        };

        if let Some((ev_cid, tx, room_h)) = evicted {
            tx.send_close_and_disconnect();
            if let Some(h) = room_h {
                let (ack_tx, ack_rx) = oneshot::channel();
                if h.cmd_tx
                    .send(RoomCmdMsg::Leave {
                        cid: ev_cid,
                        reply: Some(ack_tx),
                    })
                    .await
                    .is_ok()
                {
                    let _ = tokio::time::timeout(Duration::from_secs(1), ack_rx).await;
                }
            }
        }
        result
    }

    /// Releases a loading lease and/or live WS session owned by `(user_key, claim_id)`.
    pub(crate) async fn release_user_session(&self, user_key: &str, claim_id: Option<&str>) {
        let mut to_evict: Vec<(u64, ClientSender, Option<RoomHandle>)> = Vec::new();
        {
            let mut st = self.inner.lock().await;
            let should_drop_lease = st.loading_leases.get(user_key).is_some_and(|l| {
                claim_id.is_none() || claim_id == Some(l.claim_id.as_str())
            });
            if should_drop_lease {
                st.loading_leases.remove(user_key);
            }
            let matching: Vec<u64> = st
                .clients
                .iter()
                .filter_map(|(&cid, c)| {
                    let same_user = c.user_key.as_deref() == Some(user_key);
                    let claim_ok = match claim_id {
                        None => true,
                        Some(req_cid) => c.claim_id.as_deref() == Some(req_cid),
                    };
                    (same_user && claim_ok).then_some(cid)
                })
                .collect();
            for cid in matching {
                if let Some((tx, room_h)) = st.detach_client_for_eviction(cid) {
                    to_evict.push((cid, tx, room_h));
                }
            }
        }
        for (cid, tx, room_h) in to_evict {
            tx.send_close_and_disconnect();
            if let Some(h) = room_h {
                let (ack_tx, ack_rx) = oneshot::channel();
                if h.cmd_tx
                    .send(RoomCmdMsg::Leave {
                        cid,
                        reply: Some(ack_tx),
                    })
                    .await
                    .is_ok()
                {
                    let _ = tokio::time::timeout(Duration::from_secs(1), ack_rx).await;
                }
            }
        }
    }

    /// Propagates updated RP / Driver License level from HTTP API routes to live WS sessions & rooms.
    pub(crate) async fn update_user_progress(
        &self,
        user_key: &str,
        rp: u32,
        license_level: Option<u8>,
        unlock_all: Option<bool>,
    ) {
        let mut forwards: Vec<(u64, RoomHandle)> = Vec::new();
        {
            let mut st = self.inner.lock().await;
            for (&cid, c) in &mut st.clients {
                if c.user_key.as_deref() == Some(user_key) {
                    c.auth_rp = rp;
                    if let Some(lvl) = license_level {
                        c.auth_license_level = lvl;
                    }
                    if let Some(ua) = unlock_all {
                        c.auth_unlock_all = ua;
                    }
                    if let Some(ref active) = c.room {
                        forwards.push((cid, active.handle.clone()));
                    }
                }
            }
        }
        for (cid, handle) in forwards {
            let _ = handle
                .cmd_tx
                .send(RoomCmdMsg::UpdateMemberProgress {
                    cid,
                    rp,
                    license_level,
                    unlock_all,
                })
                .await;
        }
    }

    async fn register_ws_client(
        &self,
        auth: WsAuthInfo,
        sender: ClientSender,
        active_room: Arc<RwLock<Option<ActiveRoom>>>,
    ) -> Result<u64, String> {
        let now = TokioInstant::now();
        let now_us = self.now_us();
        let user_key = auth
            .auth_username
            .as_deref()
            .and_then(Self::normalize_user_key);
        let mut evicted: Option<(u64, ClientSender, Option<RoomHandle>)> = None;

        let res = {
            let mut st = self.inner.lock().await;
            st.reap_expired_leases(now);
            if let (Some(uname), Some(key)) = (auth.auth_username.as_deref(), user_key.as_deref()) {
                if let Some(existing_cid) = st.find_live_user_conflict(None, key) {
                    let same_claim = auth.claim_id.is_some()
                        && st
                            .clients
                            .get(&existing_cid)
                            .and_then(|c| c.claim_id.as_deref())
                            == auth.claim_id.as_deref();
                    if same_claim || st.probe_existing_ws_dead(existing_cid, now_us) {
                        if let Some((tx, room_h)) = st.detach_client_for_eviction(existing_cid) {
                            evicted = Some((existing_cid, tx, room_h));
                        }
                    } else {
                        return Err(Self::active_conflict_reason(uname));
                    }
                }
                if let Some(lease) = st.loading_leases.get(key) {
                    if now < lease.expires_at
                        && auth.claim_id.as_deref() != Some(lease.claim_id.as_str())
                    {
                        return Err(Self::active_conflict_reason(uname));
                    }
                }
                // Seamlessly promote any matching loading lease into this live WS session!
                st.loading_leases.remove(key);
            }
            let cid = st.next_client_id;
            st.next_client_id += 1;
            st.clients.insert(
                cid,
                ClientRecord {
                    sender,
                    active_room,
                    auth_username: auth.auth_username,
                    auth_rp: auth.auth_rp,
                    auth_license_level: auth.auth_license_level,
                    auth_unlock_all: auth.auth_unlock_all,
                    claim_id: auth.claim_id,
                    user_key,
                    room: None,
                },
            );
            Ok(cid)
        };

        if let Some((ev_cid, tx, room_h)) = evicted {
            tx.send_close_and_disconnect();
            if let Some(h) = room_h {
                let (ack_tx, ack_rx) = oneshot::channel();
                if h.cmd_tx
                    .send(RoomCmdMsg::Leave {
                        cid: ev_cid,
                        reply: Some(ack_tx),
                    })
                    .await
                    .is_ok()
                {
                    let _ = tokio::time::timeout(Duration::from_secs(1), ack_rx).await;
                }
            }
        }
        res
    }

    async fn unregister_ws_client(&self, cid: u64) {
        let detached = {
            let mut st = self.inner.lock().await;
            st.detach_client_for_eviction(cid)
        };
        if let Some((tx, room_h)) = detached {
            tx.send_close_and_disconnect();
            if let Some(h) = room_h {
                let (ack_tx, ack_rx) = oneshot::channel();
                if h.cmd_tx
                    .send(RoomCmdMsg::Leave {
                        cid,
                        reply: Some(ack_tx),
                    })
                    .await
                    .is_ok()
                {
                    let _ = tokio::time::timeout(Duration::from_secs(1), ack_rx).await;
                }
            }
        }
    }

    async fn send_room_list(&self, sender: &ClientSender) {
        let frame = {
            let st = self.inner.lock().await;
            st.build_room_list_frame()
        };
        sender.try_send_preencoded_ctrl(frame);
    }

    async fn leave_current_room(&self, cid: u64) {
        let old_room = {
            let mut st = self.inner.lock().await;
            let Some(c) = st.clients.get_mut(&cid) else {
                return;
            };
            if let Ok(mut guard) = c.active_room.write() {
                *guard = None;
            }
            c.room.take().map(|r| r.handle)
        };
        if let Some(handle) = old_room {
            let (ack_tx, ack_rx) = oneshot::channel();
            if handle
                .cmd_tx
                .send(RoomCmdMsg::Leave {
                    cid,
                    reply: Some(ack_tx),
                })
                .await
                .is_ok()
            {
                let _ = tokio::time::timeout(Duration::from_secs(2), ack_rx).await;
            }
        }
    }

    async fn create_or_join_room(
        self: &Arc<Self>,
        cid: u64,
        room_code: Option<String>,
        name: String,
        kart_id: i16,
        kart_folder: String,
        char_name: String,
        room_name: Option<String>,
        password: Option<String>,
    ) {
        // 1) Leave any existing room first so host migration completes cleanly.
        self.leave_current_room(cid).await;

        let clean_room_name = room_name
            .as_deref()
            .map(normalize_room_name)
            .unwrap_or_default();
        let clean_password = password.as_deref().and_then(normalize_room_password);

        let clean_folder = if kart_folder.trim().is_empty() {
            "practice0".to_string()
        } else {
            kart_folder.trim().to_string()
        };
        let clean_char = if char_name.trim().is_empty() {
            "dao".to_string()
        } else {
            char_name.trim().to_string()
        };

        // 2) Validate duplicate account conflict & pull client identity under lock.
        let (clean_name, member_rp, member_lic, member_unlock_all, sender, active_room) = {
            let mut st = self.inner.lock().await;
            let Some(c) = st.clients.get(&cid) else {
                return;
            };
            let clean_name: String = if let Some(ref uname) = c.auth_username {
                uname.trim().chars().take(16).collect()
            } else if name.trim().is_empty() {
                format!("Racer{}", cid % 100)
            } else {
                name.trim().chars().take(16).collect()
            };
            if let Some(user_key) = Self::normalize_user_key(&clean_name) {
                if st.find_live_user_conflict(Some(cid), &user_key).is_some() {
                    if let Some((dup_tx, _)) = st.detach_client_for_eviction(cid) {
                        dup_tx.try_send_server_msg(&RoomServerMsg::Kicked {
                            reason: Self::active_conflict_reason(&clean_name),
                        });
                        dup_tx.send_close_and_disconnect();
                    }
                    return;
                }
                if let Some(c_mut) = st.clients.get_mut(&cid) {
                    c_mut.user_key = Some(user_key);
                }
            }
            let c = st.clients.get(&cid).unwrap();
            (
                clean_name,
                c.auth_rp,
                c.auth_license_level,
                c.auth_unlock_all,
                c.sender.clone(),
                Arc::clone(&c.active_room),
            )
        };

        // 3) Resolve target room code and either join an existing RoomActor or spawn a fresh one!
        //    Loop handles the rare edge case where an existing actor closes between lookup and send.
        for _attempt in 0..4 {
            let maybe_existing: Option<(String, RoomHandle)> = {
                let mut st = self.inner.lock().await;
                let mut code = room_code
                    .as_deref()
                    .map(normalize_room_code)
                    .unwrap_or_default();
                if code.is_empty() {
                    loop {
                        let cand = format!("KR{:04}", 1000 + (st.next_room_seq % 9000));
                        st.next_room_seq += 1;
                        if !st.rooms.contains_key(&cand) {
                            code = cand;
                            break;
                        }
                    }
                }
                if let Some(entry) = st.rooms.get(&code) {
                    Some((code, entry.handle.clone()))
                } else {
                    // Create and spawn a brand-new independent RoomActor for `code`!
                    let instance_id = st.next_room_instance_id;
                    st.next_room_instance_id += 1;
                    let (cmd_tx, cmd_rx) = mpsc::channel(ROOM_CMD_QUEUE_CAP);
                    let (relay_tx, relay_rx) = mpsc::channel(ROOM_RELAY_QUEUE_CAP);
                    let handle = RoomHandle {
                        instance_id,
                        cmd_tx,
                        relay_tx,
                    };
                    let active = ActiveRoom {
                        code: code.clone(),
                        slot: 0,
                        handle: handle.clone(),
                    };
                    if let Ok(mut guard) = active_room.write() {
                        *guard = Some(active.clone());
                    }
                    let mut initial_settings = RoomSettings::default();
                    initial_settings.speed_type =
                        default_speed_channel_for_license(member_lic, member_unlock_all);
                    let room_state = RoomState {
                        code: code.clone(),
                        room_name: clean_room_name.clone(),
                        password: clean_password.clone(),
                        instance_id,
                        owner_slot: 0,
                        phase: RoomPhase::Lobby,
                        race_id: 0,
                        loading_started_ms: 0,
                        race_start_server_us: 0,
                        finish_countdown_end_us: 0,
                        all_finished_return_us: None,
                        sync_hz: self.target_sync_hz(),
                        last_sync_hz_broadcast_us: 0,
                        relay_filter: RoomRelayFilter::default(),
                        winner_slot: None,
                        settings: initial_settings,
                        lobby_track_id: None,
                        last_random_track: None,
                        members: vec![RoomActorMember {
                            cid,
                            sender: sender.clone(),
                            active_room: Arc::clone(&active_room),
                            auth_license_level: member_lic,
                            auth_unlock_all: member_unlock_all,
                            member: RoomMember {
                                slot: 0,
                                name: clean_name.clone(),
                                rp: member_rp,
                                license_level: member_lic,
                                team: 0,
                                kart_id,
                                kart_folder: clean_folder.clone(),
                                char_name: clean_char.clone(),
                                ready: true,
                                loaded: false,
                                is_owner: true,
                                finished: false,
                                finish_time_ms: None,
                                in_race: false,
                            },
                        }],
                        notice: Some(format!("{clean_name} opened room {code}")),
                    };
                    let listing = room_state.listing();
                    st.rooms.insert(
                        code.clone(),
                        RoomDirEntry {
                            handle: handle.clone(),
                            listing,
                        },
                    );
                    if let Some(c) = st.clients.get_mut(&cid) {
                        c.room = Some(active);
                    }
                    let reg = Arc::clone(self);
                    tokio::spawn(async move {
                        run_room_actor(room_state, handle, cmd_rx, relay_rx, reg).await;
                    });
                    return;
                }
            };

            if let Some((code, handle)) = maybe_existing {
                let (reply_tx, reply_rx) = oneshot::channel();
                let sent = handle
                    .cmd_tx
                    .send(RoomCmdMsg::Join {
                        cid,
                        name: clean_name.clone(),
                        rp: member_rp,
                        kart_id,
                        kart_folder: clean_folder.clone(),
                        char_name: clean_char.clone(),
                        password: clean_password.clone(),
                        auth_license_level: member_lic,
                        auth_unlock_all: member_unlock_all,
                        sender: sender.clone(),
                        active_room: Arc::clone(&active_room),
                        reply: reply_tx,
                    })
                    .await;
                if sent.is_err() {
                    self.remove_room_if_instance(&code, handle.instance_id).await;
                    continue;
                }
                match reply_rx.await {
                    Ok(JoinRoomResult::Joined) => return,
                    Ok(JoinRoomResult::Rejected(msg)) => {
                        sender.try_send_server_msg(&RoomServerMsg::Error { message: msg });
                        return;
                    }
                    Ok(JoinRoomResult::RoomClosed) | Err(_) => {
                        self.remove_room_if_instance(&code, handle.instance_id).await;
                        continue;
                    }
                }
            }
        }
    }

    async fn try_reserve_guest_rename(&self, cid: u64, requested_name: &str) -> Result<Option<String>, String> {
        let mut st = self.inner.lock().await;
        let Some(c) = st.clients.get(&cid) else {
            return Ok(None);
        };
        if c.auth_username.is_some() {
            return Ok(None);
        }
        let candidate: String = requested_name.trim().chars().take(16).collect();
        let Some(key) = Self::normalize_user_key(&candidate) else {
            return Ok(None);
        };
        if st.find_live_user_conflict(Some(cid), &key).is_some() {
            return Err(format!(
                "Account '{candidate}' is already active in another session"
            ));
        }
        if let Some(c_mut) = st.clients.get_mut(&cid) {
            c_mut.user_key = Some(key);
        }
        Ok(Some(candidate))
    }

    async fn set_client_room_and_listing(
        &self,
        cid: u64,
        room: Option<ActiveRoom>,
        code: &str,
        instance_id: u64,
        listing: RoomListing,
    ) -> u8 {
        let mut st = self.inner.lock().await;
        if let Some(c) = st.clients.get_mut(&cid) {
            c.room = room;
        }
        if let Some(entry) = st.rooms.get_mut(code) {
            if entry.handle.instance_id == instance_id {
                entry.listing = listing;
            }
        }
        let hz = self.refresh_target_sync_hz(&st);
        st.broadcast_room_list_to_lobby();
        hz
    }

    async fn update_room_listing(&self, code: &str, instance_id: u64, listing: RoomListing) -> u8 {
        let mut st = self.inner.lock().await;
        if let Some(entry) = st.rooms.get_mut(code) {
            if entry.handle.instance_id == instance_id {
                entry.listing = listing;
                st.broadcast_room_list_to_lobby();
            }
        }
        self.refresh_target_sync_hz(&st)
    }

    async fn clear_client_room_if(&self, cid: u64, code: &str, instance_id: u64) {
        let mut st = self.inner.lock().await;
        if let Some(c) = st.clients.get_mut(&cid) {
            if c.room
                .as_ref()
                .is_some_and(|r| r.code == code && r.handle.instance_id == instance_id)
            {
                c.room = None;
            }
        }
    }

    async fn remove_room_if_instance(&self, code: &str, instance_id: u64) {
        let mut st = self.inner.lock().await;
        let matches = st
            .rooms
            .get(code)
            .is_some_and(|e| e.handle.instance_id == instance_id);
        if matches {
            st.rooms.remove(code);
            self.refresh_target_sync_hz(&st);
            st.broadcast_room_list_to_lobby();
        }
    }
}

/// Drives a single upgraded WebSocket connection asynchronously:
/// - Validates single-active-session policy via `ServerRegistry`
/// - Spawns a dedicated writer task fed by prioritized control + droppable relay bounded queues
/// - Handles `TimeSyncUsReq` / `TimeSyncReq` directly with sub-50µs latency
/// - Routes binary kart telemetry directly to the client's `RoomActor` with zero global locks!
pub(crate) async fn run_ws_connection(
    registry: Arc<ServerRegistry>,
    mut read_half: OwnedReadHalf,
    mut write_half: OwnedWriteHalf,
    preloaded: Vec<u8>,
    auth: WsAuthInfo,
) {
    let now_us = registry.now_us();
    let (ctrl_tx, ctrl_rx) = mpsc::channel(CLIENT_CTRL_QUEUE_CAP);
    let (relay_tx, relay_rx) = mpsc::channel(CLIENT_RELAY_QUEUE_CAP);
    let sender = ClientSender::new(ctrl_tx, relay_tx, now_us);
    let active_room: Arc<RwLock<Option<ActiveRoom>>> = Arc::new(RwLock::new(None));

    let cid = match registry
        .register_ws_client(auth, sender.clone(), Arc::clone(&active_room))
        .await
    {
        Ok(id) => id,
        Err(reason) => {
            let kicked = RoomServerMsg::Kicked { reason }.to_json();
            let kicked_frame = encode_server_ws_frame(0x1, kicked.as_bytes());
            let close_frame = encode_server_ws_frame(0x8, &[]);
            let _ = tokio::time::timeout(Duration::from_secs(2), async {
                write_half.write_all(&kicked_frame).await?;
                write_half.write_all(&close_frame).await?;
                write_half.flush().await?;
                write_half.shutdown().await
            })
            .await;
            return;
        }
    };

    let writer_closed_flag = Arc::clone(&sender.closed_flag);
    let writer_closed_notify = Arc::clone(&sender.closed_notify);
    tokio::spawn(async move {
        run_ws_writer_task(
            write_half,
            ctrl_rx,
            relay_rx,
            writer_closed_flag,
            writer_closed_notify,
        )
        .await;
    });

    let mut rx_buf = preloaded;
    let mut tmp = [0u8; 8192];
    let mut ping_ticker = tokio::time::interval(Duration::from_secs(1));
    ping_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_ping_us = now_us;

    'conn: loop {
        // First drain any already-buffered complete WebSocket frames (e.g. preloaded bytes from upgrade).
        loop {
            match decode_one_frame(&rx_buf, true) {
                Ok(Some((consumed, msg))) => {
                    rx_buf.drain(..consumed);
                    let cur_us = registry.now_us();
                    sender.note_activity(cur_us);
                    if !handle_ws_message(cid, msg, &sender, &active_room, &registry).await {
                        break 'conn;
                    }
                }
                Ok(None) => break,
                Err(_) => break 'conn,
            }
        }

        if sender.is_closed() {
            break 'conn;
        }

        tokio::select! {
            biased;
            () = sender.closed_notify.notified() => {
                if sender.is_closed() {
                    break 'conn;
                }
            }
            read_res = read_half.read(&mut tmp) => {
                match read_res {
                    Ok(0) => break 'conn,
                    Ok(n) => {
                        rx_buf.extend_from_slice(&tmp[..n]);
                        if rx_buf.len() > MAX_WS_RX_BUF {
                            break 'conn;
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break 'conn,
                }
            }
            _ = ping_ticker.tick() => {
                let cur_us = registry.now_us();
                let idle_us = cur_us.saturating_sub(sender.last_activity_us());
                if idle_us >= WS_DEAD_TIMEOUT_SECS * 1_000_000 {
                    break 'conn;
                }
                if idle_us >= WS_IDLE_PING_SECS * 1_000_000
                    && cur_us.saturating_sub(last_ping_us) >= WS_IDLE_PING_SECS * 1_000_000
                {
                    last_ping_us = cur_us;
                    if !sender.try_send_ping(b"kr") {
                        break 'conn;
                    }
                }
            }
        }
    }

    registry.unregister_ws_client(cid).await;
}

async fn handle_ws_message(
    cid: u64,
    msg: WsMessage,
    sender: &ClientSender,
    active_room: &Arc<RwLock<Option<ActiveRoom>>>,
    registry: &Arc<ServerRegistry>,
) -> bool {
    match msg {
        WsMessage::Text(txt) => {
            let Some(cmd) = RoomCmd::from_json(&txt) else {
                sender.try_send_server_msg(&RoomServerMsg::Error {
                    message: "Invalid room command JSON".into(),
                });
                return true;
            };
            handle_room_ws_cmd(cid, cmd, sender, active_room, registry).await;
            true
        }
        WsMessage::Binary(bin) => {
            // 1) Fast-path clock sync directly on the client's reader task (zero hop!).
            if let Some(pkt) = NetPacket::decode_datagram(&bin) {
                match pkt {
                    NetPacket::TimeSyncUsReq(req) => {
                        let resp = UdpTimeSyncUsResp {
                            client_send_us: req.client_send_us,
                            server_time_us: registry.now_us(),
                        }
                        .encode();
                        let frame = pack_relay_frame(SERVER_SENDER_SLOT, &resp);
                        sender.try_send_binary_ctrl(&frame);
                        return true;
                    }
                    NetPacket::TimeSyncReq(req) => {
                        let resp = UdpTimeSyncResp {
                            client_send_ms: req.client_send_ms,
                            server_time_ms: registry.now_ms(),
                        }
                        .encode();
                        let frame = pack_relay_frame(SERVER_SENDER_SLOT, &resp);
                        sender.try_send_binary_ctrl(&frame);
                        return true;
                    }
                    _ => {}
                }
            }
            // 2) Lock-free per-client room fast path: forward straight to this room's independent
            //    RoomActor non-blockingly (never touches ServerRegistry!).
            let room_opt = active_room.read().ok().and_then(|g| g.clone());
            if let Some(room) = room_opt {
                let _ = room.handle.relay_tx.try_send(RoomRelayMsg {
                    sender_cid: cid,
                    sender_slot: room.slot,
                    payload: bin,
                });
            }
            true
        }
        WsMessage::Ping(p) => {
            sender.try_send_pong(&p);
            true
        }
        WsMessage::Pong(_) => true,
        WsMessage::Close => false,
    }
}

async fn handle_room_ws_cmd(
    cid: u64,
    cmd: RoomCmd,
    sender: &ClientSender,
    active_room: &Arc<RwLock<Option<ActiveRoom>>>,
    registry: &Arc<ServerRegistry>,
) {
    match cmd {
        RoomCmd::ListRooms => {
            registry.send_room_list(sender).await;
        }
        RoomCmd::LeaveRoom => {
            registry.leave_current_room(cid).await;
            registry.send_room_list(sender).await;
        }
        RoomCmd::CreateOrJoin {
            room_code,
            name,
            kart_id,
            kart_folder,
            char_name,
            room_name,
            password,
        } => {
            registry
                .create_or_join_room(
                    cid,
                    room_code,
                    name,
                    kart_id,
                    kart_folder,
                    char_name,
                    room_name,
                    password,
                )
                .await;
        }
        RoomCmd::UpdateMember {
            name,
            kart_id,
            kart_folder,
            char_name,
            ready,
            team,
        } => {
            let Some(room) = active_room.read().ok().and_then(|g| g.clone()) else {
                return;
            };
            let rename_to = if let Some(n) = name.as_deref() {
                match registry.try_reserve_guest_rename(cid, n).await {
                    Ok(r) => r,
                    Err(msg) => {
                        sender.try_send_server_msg(&RoomServerMsg::Error { message: msg });
                        None
                    }
                }
            } else {
                None
            };
            let _ = room
                .handle
                .cmd_tx
                .send(RoomCmdMsg::UpdateMember {
                    cid,
                    slot: room.slot,
                    rename_to,
                    kart_id,
                    kart_folder,
                    char_name,
                    ready,
                    team,
                })
                .await;
        }
        RoomCmd::UpdateSettings(settings) => {
            if let Some(room) = active_room.read().ok().and_then(|g| g.clone()) {
                let _ = room
                    .handle
                    .cmd_tx
                    .send(RoomCmdMsg::UpdateSettings {
                        cid,
                        slot: room.slot,
                        settings,
                    })
                    .await;
            }
        }
        RoomCmd::UpdateRoomMeta {
            room_name,
            password,
        } => {
            if let Some(room) = active_room.read().ok().and_then(|g| g.clone()) {
                let _ = room
                    .handle
                    .cmd_tx
                    .send(RoomCmdMsg::UpdateRoomMeta {
                        cid,
                        slot: room.slot,
                        room_name,
                        password,
                    })
                    .await;
            }
        }
        RoomCmd::TransferOwner { target_slot } => {
            if let Some(room) = active_room.read().ok().and_then(|g| g.clone()) {
                let _ = room
                    .handle
                    .cmd_tx
                    .send(RoomCmdMsg::TransferOwner {
                        cid,
                        slot: room.slot,
                        target_slot,
                    })
                    .await;
            }
        }
        RoomCmd::KickMember { target_slot } => {
            if let Some(room) = active_room.read().ok().and_then(|g| g.clone()) {
                let _ = room
                    .handle
                    .cmd_tx
                    .send(RoomCmdMsg::KickMember {
                        cid,
                        slot: room.slot,
                        target_slot,
                    })
                    .await;
            }
        }
        RoomCmd::StartRace => {
            if let Some(room) = active_room.read().ok().and_then(|g| g.clone()) {
                let _ = room
                    .handle
                    .cmd_tx
                    .send(RoomCmdMsg::StartRace {
                        cid,
                        slot: room.slot,
                    })
                    .await;
            }
        }
        RoomCmd::ReportLoaded { race_id } => {
            if let Some(room) = active_room.read().ok().and_then(|g| g.clone()) {
                let _ = room
                    .handle
                    .cmd_tx
                    .send(RoomCmdMsg::ReportLoaded {
                        cid,
                        slot: room.slot,
                        race_id,
                    })
                    .await;
            }
        }
        RoomCmd::ReportFinished {
            race_id,
            finish_time_ms,
        } => {
            if let Some(room) = active_room.read().ok().and_then(|g| g.clone()) {
                let _ = room
                    .handle
                    .cmd_tx
                    .send(RoomCmdMsg::ReportFinished {
                        cid,
                        slot: room.slot,
                        race_id,
                        finish_time_ms,
                    })
                    .await;
            }
        }
        RoomCmd::ReturnToLobby => {
            if let Some(room) = active_room.read().ok().and_then(|g| g.clone()) {
                let _ = room
                    .handle
                    .cmd_tx
                    .send(RoomCmdMsg::ReturnToLobby {
                        cid,
                        slot: room.slot,
                    })
                    .await;
            }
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
            if let Some(room) = active_room.read().ok().and_then(|g| g.clone()) {
                let _ = room
                    .handle
                    .cmd_tx
                    .send(RoomCmdMsg::Chat {
                        cid,
                        slot: room.slot,
                        text: clean,
                    })
                    .await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_sender_bounded_relay_queue_drops_stale_packets_without_blocking() {
        let (ctrl_tx, mut ctrl_rx) = mpsc::channel(CLIENT_CTRL_QUEUE_CAP);
        let (relay_tx, mut relay_rx) = mpsc::channel(CLIENT_RELAY_QUEUE_CAP);
        let sender = ClientSender::new(ctrl_tx, relay_tx, 0);

        let sample = Arc::new(encode_server_ws_frame(0x2, &[0x42; 64]));
        // Enqueue 4x the bounded relay capacity without draining — must never block,
        // accepting exactly CLIENT_RELAY_QUEUE_CAP and dropping the rest.
        let total = CLIENT_RELAY_QUEUE_CAP * 4;
        let mut accepted = 0usize;
        for _ in 0..total {
            if sender.try_send_relay(Arc::clone(&sample)) {
                accepted += 1;
            }
        }
        assert_eq!(accepted, CLIENT_RELAY_QUEUE_CAP);
        assert_eq!(
            sender.dropped_relay_count(),
            (total - CLIENT_RELAY_QUEUE_CAP) as u64
        );
        // Meanwhile, the independent reliable control lane must remain completely open and
        // non-blocked even when the relay queue is 100% saturated!
        assert!(sender.try_send_server_msg(&RoomServerMsg::Chat {
            slot: 0,
            name: "Host".into(),
            text: "priority control".into(),
        }));
        assert!(ctrl_rx.try_recv().is_ok());

        // Once the lagging consumer drains one relay frame, fresh relay packets flow again.
        assert!(relay_rx.try_recv().is_ok());
        assert!(sender.try_send_relay(Arc::clone(&sample)));
    }

    #[tokio::test]
    async fn server_registry_load_aware_sync_hz_tracks_active_racing_load() {
        let reg = ServerRegistry::new();
        assert_eq!(reg.target_sync_hz(), SYNC_MAX_HZ);

        let make_entry = |id: u64, players: usize, phase: RoomPhase| {
            let (cmd_tx, _cmd_rx) = mpsc::channel(4);
            let (relay_tx, _relay_rx) = mpsc::channel(4);
            RoomDirEntry {
                handle: RoomHandle {
                    instance_id: id,
                    cmd_tx,
                    relay_tx,
                },
                listing: RoomListing {
                    room_code: format!("R{id:03}"),
                    room_name: String::new(),
                    has_password: false,
                    owner_name: "Host".into(),
                    track_id: "village_R01".into(),
                    mode: "speed".into(),
                    speed_type: SPEED_CHANNEL_ROOKIE,
                    player_count: players,
                    max_players: MAX_ROOM_SLOTS,
                    phase,
                },
            }
        };

        // 5 full 8-player racing rooms -> 5 * 56 = 280 streams -> still 60 Hz peak.
        {
            let mut st = reg.inner.lock().await;
            for i in 1..=5u64 {
                st.rooms.insert(format!("R{i:03}"), make_entry(i, 8, RoomPhase::Racing));
            }
            // Lobby rooms & solo racing rooms must NOT drag down sync rate!
            for i in 100..130u64 {
                st.rooms.insert(format!("L{i:03}"), make_entry(i, 8, RoomPhase::Lobby));
            }
            st.rooms.insert("SOLO".into(), make_entry(999, 1, RoomPhase::Racing));
            assert_eq!(reg.refresh_target_sync_hz(&st), 60);
        }
        assert_eq!(reg.target_sync_hz(), 60);

        // 6 full 8-player racing rooms -> 336 streams -> steps down to 45 Hz.
        {
            let mut st = reg.inner.lock().await;
            st.rooms.insert("R006".into(), make_entry(6, 8, RoomPhase::Racing));
            assert_eq!(reg.refresh_target_sync_hz(&st), 45);
        }
        assert_eq!(reg.target_sync_hz(), 45);

        // 14 full 8-player racing rooms -> 784 streams -> steps down to 30 Hz.
        {
            let mut st = reg.inner.lock().await;
            for i in 7..=14u64 {
                st.rooms.insert(format!("R{i:03}"), make_entry(i, 8, RoomPhase::Racing));
            }
            assert_eq!(reg.refresh_target_sync_hz(&st), 30);
        }
        assert_eq!(reg.target_sync_hz(), 30);

        // 30 full 8-player racing rooms -> 1,680 streams -> hits hard lower bound 20 Hz.
        {
            let mut st = reg.inner.lock().await;
            for i in 15..=30u64 {
                st.rooms.insert(format!("R{i:03}"), make_entry(i, 8, RoomPhase::Racing));
            }
            assert_eq!(reg.refresh_target_sync_hz(&st), SYNC_MIN_CLOSE_HZ);
        }
        assert_eq!(reg.target_sync_hz(), SYNC_MIN_CLOSE_HZ);

        // Once races finish and return to Lobby, ceiling recovers back to 60 Hz.
        {
            let mut st = reg.inner.lock().await;
            for e in st.rooms.values_mut() {
                e.listing.phase = RoomPhase::Lobby;
            }
            assert_eq!(reg.refresh_target_sync_hz(&st), 60);
        }
        assert_eq!(reg.target_sync_hz(), 60);
    }
}

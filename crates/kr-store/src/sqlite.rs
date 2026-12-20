//! Native SQLite WAL (`libSQL` / Turso-compatible SQL dialect) persistence backend behind a
//! swappable `PlayerStore` trait. Links macOS/Linux system `libsqlite3` with zero external crates.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::ptr;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::models::{
    LicenseCompleteResp, LicenseProgressRow, PlayerProfile, PlayerTrackBest, RaceRunRecord,
    STARTER_CHARS, STARTER_KART_IDS, STARTER_LUCCI, StoryCompleteResp, StoryProgressRow,
    SubmitRunReq, SubmitRunResp, TrackLeaderboard, TrackLeaderboardEntry, canonical_speed_type,
    char_shop_price, compute_race_rewards, kart_shop_price,
};
use crate::{hash_password, sha256, to_hex, verify_password};

// ---------------------------------------------------------------------------
// Minimal safe RAII FFI bindings to standard SQLite3 C API
// ---------------------------------------------------------------------------

#[repr(C)]
struct Sqlite3 {
    _private: [u8; 0],
}

#[repr(C)]
struct Sqlite3Stmt {
    _private: [u8; 0],
}

const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_DONE: c_int = 101;
const SQLITE_NULL: c_int = 5;
const SQLITE_OPEN_READWRITE: c_int = 0x0000_0002;
const SQLITE_OPEN_CREATE: c_int = 0x0000_0004;
const SQLITE_OPEN_FULLMUTEX: c_int = 0x0001_0000;

#[link(name = "sqlite3")]
unsafe extern "C" {
    fn sqlite3_open_v2(
        filename: *const c_char,
        pp_db: *mut *mut Sqlite3,
        flags: c_int,
        z_vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_close_v2(db: *mut Sqlite3) -> c_int;
    fn sqlite3_errmsg(db: *mut Sqlite3) -> *const c_char;
    fn sqlite3_exec(
        db: *mut Sqlite3,
        sql: *const c_char,
        cb: Option<extern "C" fn(*mut c_void, c_int, *mut *mut c_char, *mut *mut c_char) -> c_int>,
        arg: *mut c_void,
        errmsg: *mut *mut c_char,
    ) -> c_int;
    fn sqlite3_free(ptr: *mut c_void);
    fn sqlite3_prepare_v2(
        db: *mut Sqlite3,
        z_sql: *const c_char,
        n_byte: c_int,
        pp_stmt: *mut *mut Sqlite3Stmt,
        pz_tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_finalize(stmt: *mut Sqlite3Stmt) -> c_int;
    fn sqlite3_step(stmt: *mut Sqlite3Stmt) -> c_int;
    fn sqlite3_bind_int64(stmt: *mut Sqlite3Stmt, idx: c_int, val: i64) -> c_int;
    fn sqlite3_bind_text(
        stmt: *mut Sqlite3Stmt,
        idx: c_int,
        val: *const c_char,
        n: c_int,
        dtor: isize,
    ) -> c_int;
    fn sqlite3_bind_blob(
        stmt: *mut Sqlite3Stmt,
        idx: c_int,
        val: *const c_void,
        n: c_int,
        dtor: isize,
    ) -> c_int;
    fn sqlite3_bind_null(stmt: *mut Sqlite3Stmt, idx: c_int) -> c_int;
    fn sqlite3_column_type(stmt: *mut Sqlite3Stmt, col: c_int) -> c_int;
    fn sqlite3_column_int64(stmt: *mut Sqlite3Stmt, col: c_int) -> i64;
    fn sqlite3_column_text(stmt: *mut Sqlite3Stmt, col: c_int) -> *const u8;
    fn sqlite3_column_blob(stmt: *mut Sqlite3Stmt, col: c_int) -> *const u8;
    fn sqlite3_column_bytes(stmt: *mut Sqlite3Stmt, col: c_int) -> c_int;
    fn sqlite3_last_insert_rowid(db: *mut Sqlite3) -> i64;
}

const SQLITE_TRANSIENT: isize = -1;

struct RawDb {
    ptr: *mut Sqlite3,
}

// SAFETY: Every access to `RawDb` is serialized inside a `Mutex<RawDb>`, and SQLite is opened with
// `SQLITE_OPEN_FULLMUTEX`.
unsafe impl Send for RawDb {}

impl Drop for RawDb {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                sqlite3_close_v2(self.ptr);
            }
            self.ptr = ptr::null_mut();
        }
    }
}

impl RawDb {
    fn open(path: &str) -> Result<Self, String> {
        let cpath = CString::new(path).map_err(|_| "invalid db path (nul byte)".to_string())?;
        let mut db = ptr::null_mut();
        let rc = unsafe {
            sqlite3_open_v2(
                cpath.as_ptr(),
                &mut db,
                SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_FULLMUTEX,
                ptr::null(),
            )
        };
        if rc != SQLITE_OK {
            let msg = if db.is_null() {
                format!("sqlite3_open_v2 failed (rc={rc})")
            } else {
                let err = unsafe { CStr::from_ptr(sqlite3_errmsg(db)).to_string_lossy().into_owned() };
                unsafe { sqlite3_close_v2(db) };
                format!("sqlite3_open_v2({path}): {err}")
            };
            return Err(msg);
        }
        Ok(Self { ptr: db })
    }

    fn last_err(&self) -> String {
        unsafe {
            CStr::from_ptr(sqlite3_errmsg(self.ptr))
                .to_string_lossy()
                .into_owned()
        }
    }

    fn exec(&self, sql: &str) -> Result<(), String> {
        let csql = CString::new(sql).map_err(|_| "sql contains nul byte".to_string())?;
        let mut err_ptr: *mut c_char = ptr::null_mut();
        let rc = unsafe { sqlite3_exec(self.ptr, csql.as_ptr(), None, ptr::null_mut(), &mut err_ptr) };
        if rc != SQLITE_OK {
            let msg = if !err_ptr.is_null() {
                let s = unsafe { CStr::from_ptr(err_ptr).to_string_lossy().into_owned() };
                unsafe { sqlite3_free(err_ptr as *mut c_void) };
                s
            } else {
                self.last_err()
            };
            return Err(format!("sqlite exec failed: {msg}"));
        }
        Ok(())
    }

    fn prepare<'a>(&'a self, sql: &str) -> Result<Stmt<'a>, String> {
        let csql = CString::new(sql).map_err(|_| "sql contains nul byte".to_string())?;
        let mut stmt = ptr::null_mut();
        let rc = unsafe { sqlite3_prepare_v2(self.ptr, csql.as_ptr(), -1, &mut stmt, ptr::null_mut()) };
        if rc != SQLITE_OK || stmt.is_null() {
            return Err(format!("sqlite prepare failed ({sql}): {}", self.last_err()));
        }
        Ok(Stmt { db: self, ptr: stmt })
    }

    fn last_insert_rowid(&self) -> i64 {
        unsafe { sqlite3_last_insert_rowid(self.ptr) }
    }
}

struct Stmt<'a> {
    db: &'a RawDb,
    ptr: *mut Sqlite3Stmt,
}

impl Drop for Stmt<'_> {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                sqlite3_finalize(self.ptr);
            }
            self.ptr = ptr::null_mut();
        }
    }
}

impl Stmt<'_> {
    fn bind_i64(&mut self, idx: i32, val: i64) -> Result<(), String> {
        let rc = unsafe { sqlite3_bind_int64(self.ptr, idx, val) };
        if rc != SQLITE_OK {
            return Err(format!("bind_i64({idx}): {}", self.db.last_err()));
        }
        Ok(())
    }

    fn bind_str(&mut self, idx: i32, val: &str) -> Result<(), String> {
        let rc = unsafe {
            sqlite3_bind_text(
                self.ptr,
                idx,
                val.as_ptr() as *const c_char,
                val.len() as c_int,
                SQLITE_TRANSIENT,
            )
        };
        if rc != SQLITE_OK {
            return Err(format!("bind_str({idx}): {}", self.db.last_err()));
        }
        Ok(())
    }

    fn bind_opt_str(&mut self, idx: i32, val: Option<&str>) -> Result<(), String> {
        match val {
            Some(s) => self.bind_str(idx, s),
            None => self.bind_null(idx),
        }
    }

    fn bind_opt_blob(&mut self, idx: i32, val: Option<&[u8]>) -> Result<(), String> {
        match val {
            Some(b) if !b.is_empty() => {
                let rc = unsafe {
                    sqlite3_bind_blob(
                        self.ptr,
                        idx,
                        b.as_ptr() as *const c_void,
                        b.len() as c_int,
                        SQLITE_TRANSIENT,
                    )
                };
                if rc != SQLITE_OK {
                    return Err(format!("bind_blob({idx}): {}", self.db.last_err()));
                }
                Ok(())
            }
            _ => self.bind_null(idx),
        }
    }

    fn bind_null(&mut self, idx: i32) -> Result<(), String> {
        let rc = unsafe { sqlite3_bind_null(self.ptr, idx) };
        if rc != SQLITE_OK {
            return Err(format!("bind_null({idx}): {}", self.db.last_err()));
        }
        Ok(())
    }

    fn step_row(&mut self) -> Result<bool, String> {
        match unsafe { sqlite3_step(self.ptr) } {
            SQLITE_ROW => Ok(true),
            SQLITE_DONE => Ok(false),
            _ => Err(format!("sqlite step: {}", self.db.last_err())),
        }
    }

    fn exec_done(&mut self) -> Result<(), String> {
        match unsafe { sqlite3_step(self.ptr) } {
            SQLITE_DONE | SQLITE_ROW => Ok(()),
            _ => Err(format!("sqlite exec_done: {}", self.db.last_err())),
        }
    }

    fn col_i64(&self, col: i32) -> i64 {
        unsafe { sqlite3_column_int64(self.ptr, col) }
    }

    fn col_str(&self, col: i32) -> String {
        unsafe {
            if sqlite3_column_type(self.ptr, col) == SQLITE_NULL {
                return String::new();
            }
            let ptr = sqlite3_column_text(self.ptr, col);
            let len = sqlite3_column_bytes(self.ptr, col).max(0) as usize;
            if ptr.is_null() || len == 0 {
                return String::new();
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            String::from_utf8_lossy(slice).into_owned()
        }
    }

    fn col_opt_str(&self, col: i32) -> Option<String> {
        unsafe {
            if sqlite3_column_type(self.ptr, col) == SQLITE_NULL {
                return None;
            }
        }
        Some(self.col_str(col))
    }

    fn col_opt_blob(&self, col: i32) -> Option<Vec<u8>> {
        unsafe {
            if sqlite3_column_type(self.ptr, col) == SQLITE_NULL {
                return None;
            }
            let ptr = sqlite3_column_blob(self.ptr, col);
            let len = sqlite3_column_bytes(self.ptr, col).max(0) as usize;
            if ptr.is_null() || len == 0 {
                return None;
            }
            Some(std::slice::from_raw_parts(ptr, len).to_vec())
        }
    }
}

// ---------------------------------------------------------------------------
// High-level PlayerStore trait & SQLite WAL implementation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct LoginOutcome {
    pub token: String,
    pub is_new_account: bool,
    pub profile: PlayerProfile,
}

/// Control-plane storage abstraction (implemented by `SqliteStore`; drop-in ready for Turso/libSQL or Postgres).
pub trait PlayerStore: Send + Sync {
    fn login_or_register(&self, username: &str, password: Option<&str>) -> Result<LoginOutcome, String>;
    fn resolve_session(&self, token: &str) -> Result<Option<PlayerProfile>, String>;
    /// Revokes a session token on explicit Sign Out and returns the owning username (if valid).
    fn logout_session(&self, token: &str) -> Result<Option<String>, String>;
    fn equip_loadout(
        &self,
        token: &str,
        kart_id: Option<i16>,
        kart_folder: Option<&str>,
        char_name: Option<&str>,
    ) -> Result<PlayerProfile, String>;
    fn buy_item(
        &self,
        token: &str,
        item_kind: &str,
        item_key: &str,
        kart_folder_hint: Option<&str>,
    ) -> Result<PlayerProfile, String>;
    fn submit_run(&self, token: &str, req: SubmitRunReq) -> Result<SubmitRunResp, String>;
    fn track_leaderboard(
        &self,
        viewer_token: Option<&str>,
        track_id: &str,
        speed_type: u8,
        limit: usize,
    ) -> Result<TrackLeaderboard, String>;
    fn load_ghost_by_run_id(&self, run_id: i64) -> Result<Option<Vec<u8>>, String>;
    fn load_track_ghost(
        &self,
        viewer_token: Option<&str>,
        track_id: &str,
        speed_type: u8,
        target: &str,
    ) -> Result<Option<(i64, Vec<u8>)>, String>;
    fn list_license_progress(&self, token: &str) -> Result<Vec<LicenseProgressRow>, String>;
    #[allow(clippy::too_many_arguments)]
    fn record_license_result(
        &self,
        token: &str,
        exam_id: &str,
        passed: bool,
        time_ms: u32,
        grant_license_level: u8,
        reward_lucci: u32,
        reward_rp: u32,
        reward_kart_id: Option<i16>,
    ) -> Result<LicenseCompleteResp, String>;
    fn list_story_progress(&self, token: &str) -> Result<Vec<StoryProgressRow>, String>;
    #[allow(clippy::too_many_arguments)]
    fn record_story_result(
        &self,
        token: &str,
        chapter_id: u8,
        step_id: u8,
        chapter_total_steps: u8,
        cleared: bool,
        time_ms: u32,
        reward_lucci: u32,
        reward_rp: u32,
    ) -> Result<StoryCompleteResp, String>;
}

// Native and web clients send speed/item. Older clients also used explicit solo aliases.
const SOLO_MODES: &[&str] = &[
    "speed", "speedindi", "speed_indi", "item", "itemindi", "item_indi",
    "time", "timeattack", "time_attack",
];

pub struct SqliteStore {
    db: Mutex<RawDb>,
    unlock_all: bool,
}

impl SqliteStore {
    pub fn open(path: &Path, unlock_all: bool) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        let path_str = path.to_string_lossy().into_owned();
        Self::open_raw(&path_str, unlock_all)
    }

    pub fn open_in_memory(unlock_all: bool) -> Result<Self, String> {
        Self::open_raw(":memory:", unlock_all)
    }

    fn open_raw(path_str: &str, unlock_all: bool) -> Result<Self, String> {
        let db = RawDb::open(path_str)?;
        db.exec(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;

             CREATE TABLE IF NOT EXISTS players (
                 id                   INTEGER PRIMARY KEY AUTOINCREMENT,
                 username             TEXT NOT NULL UNIQUE COLLATE NOCASE,
                 pass_hash            TEXT,
                 lucci                INTEGER NOT NULL DEFAULT 0,
                 rp                   INTEGER NOT NULL DEFAULT 0,
                 equipped_kart_id     INTEGER NOT NULL DEFAULT 0,
                 equipped_kart_folder TEXT NOT NULL DEFAULT 'practice0',
                 equipped_char        TEXT NOT NULL DEFAULT 'dao',
                 created_at           INTEGER NOT NULL,
                 last_seen_at         INTEGER NOT NULL
             );

             CREATE TABLE IF NOT EXISTS sessions (
                 token      TEXT PRIMARY KEY,
                 player_id  INTEGER NOT NULL REFERENCES players(id) ON DELETE CASCADE,
                 created_at INTEGER NOT NULL
             );

             CREATE TABLE IF NOT EXISTS player_inventory (
                 player_id   INTEGER NOT NULL REFERENCES players(id) ON DELETE CASCADE,
                 item_kind   TEXT NOT NULL,
                 item_key    TEXT NOT NULL,
                 acquired_at INTEGER NOT NULL,
                 PRIMARY KEY (player_id, item_kind, item_key)
             );

             CREATE TABLE IF NOT EXISTS race_runs (
                 id              INTEGER PRIMARY KEY AUTOINCREMENT,
                 player_id       INTEGER NOT NULL REFERENCES players(id) ON DELETE CASCADE,
                 track_id        TEXT NOT NULL,
                 mode            TEXT NOT NULL,
                 speed_type      INTEGER NOT NULL,
                 kart_id         INTEGER NOT NULL,
                 kart_folder     TEXT NOT NULL,
                 char_name       TEXT NOT NULL,
                 finish_time_ms  INTEGER NOT NULL,
                 lap_splits_json TEXT NOT NULL,
                 rank            INTEGER NOT NULL,
                 lucci_earned    INTEGER NOT NULL,
                 rp_earned       INTEGER NOT NULL,
                 is_pb           INTEGER NOT NULL DEFAULT 0,
                 created_at      INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_runs_track ON race_runs(track_id, speed_type, created_at DESC);

             CREATE TABLE IF NOT EXISTS track_records (
                 player_id    INTEGER NOT NULL REFERENCES players(id) ON DELETE CASCADE,
                 track_id     TEXT NOT NULL,
                 speed_type   INTEGER NOT NULL,
                 best_time_ms INTEGER NOT NULL,
                 best_run_id  INTEGER NOT NULL REFERENCES race_runs(id) ON DELETE CASCADE,
                 kart_id      INTEGER NOT NULL,
                 kart_folder  TEXT NOT NULL,
                 char_name    TEXT NOT NULL,
                 ghost_blob   BLOB,
                 updated_at   INTEGER NOT NULL,
                 PRIMARY KEY (player_id, track_id, speed_type)
             );
             CREATE INDEX IF NOT EXISTS idx_records_board ON track_records(track_id, speed_type, best_time_ms ASC);

             CREATE TABLE IF NOT EXISTS license_progress (
                 player_id        INTEGER NOT NULL REFERENCES players(id) ON DELETE CASCADE,
                 exam_id          TEXT NOT NULL,
                 passed           INTEGER NOT NULL DEFAULT 0,
                 best_time_ms     INTEGER,
                 attempts         INTEGER NOT NULL DEFAULT 0,
                 first_cleared_at INTEGER,
                 updated_at       INTEGER NOT NULL,
                 PRIMARY KEY (player_id, exam_id)
             );

             CREATE TABLE IF NOT EXISTS story_progress (
                 player_id        INTEGER NOT NULL REFERENCES players(id) ON DELETE CASCADE,
                 chapter_id       INTEGER NOT NULL,
                 step_id          INTEGER NOT NULL,
                 cleared          INTEGER NOT NULL DEFAULT 0,
                 best_time_ms     INTEGER,
                 attempts         INTEGER NOT NULL DEFAULT 0,
                 first_cleared_at INTEGER,
                 updated_at       INTEGER NOT NULL,
                 PRIMARY KEY (player_id, chapter_id, step_id)
             );",
        )?;
        // Non-destructive column migration for existing DBs: add `players.license_level`.
        let mut has_license_col = false;
        {
            let mut pr = db.prepare("PRAGMA table_info(players)")?;
            while pr.step_row()? {
                if pr.col_str(1).eq_ignore_ascii_case("license_level") {
                    has_license_col = true;
                    break;
                }
            }
        }
        if !has_license_col {
            db.exec("ALTER TABLE players ADD COLUMN license_level INTEGER NOT NULL DEFAULT 0;")?;
        }
        db.exec(
            "CREATE TABLE IF NOT EXISTS schema_meta (
                 key TEXT PRIMARY KEY,
                 val TEXT NOT NULL
             );",
        )?;
        // One-time migration: switch all existing accounts that received free legacy starter karts
        // (`114/cotton7`, etc. granted at registration) over to the classic Practice Kart (`0/practice0`),
        // while preserving any kart legitimately purchased later (`acquired_at > players.created_at`).
        let already_migrated = {
            let mut st = db.prepare(
                "SELECT val FROM schema_meta WHERE key = 'migrated_starter_practice_kart_v1'",
            )?;
            st.step_row()?
        };
        if !already_migrated {
            db.exec(
                "BEGIN IMMEDIATE;
                 DELETE FROM player_inventory
                  WHERE item_kind = 'kart'
                    AND item_key IN ('114', '221', '82', '1', '17', '264', '263')
                    AND acquired_at = (SELECT p.created_at FROM players p WHERE p.id = player_inventory.player_id);
                 INSERT OR IGNORE INTO player_inventory (player_id, item_kind, item_key, acquired_at)
                  SELECT id, 'kart', '0', created_at FROM players;
                 UPDATE players
                    SET equipped_kart_id = 0,
                        equipped_kart_folder = 'practice0'
                  WHERE NOT EXISTS (
                      SELECT 1 FROM player_inventory inv
                       WHERE inv.player_id = players.id
                         AND inv.item_kind = 'kart'
                         AND inv.item_key = CAST(players.equipped_kart_id AS TEXT)
                  );
                 INSERT OR REPLACE INTO schema_meta (key, val)
                  VALUES ('migrated_starter_practice_kart_v1', '1');
                 COMMIT;",
            )?;
        }
        // One-time migration: normalize legacy alias speed_type rows (`1->0` Rookie, `4->3` L2,
        // `2->5` L1) so track records, recent runs, and ghosts are cleanly partitioned by level.
        let migrated_speed_records = {
            let mut st = db.prepare(
                "SELECT val FROM schema_meta WHERE key = 'migrated_canonical_speed_records_v1'",
            )?;
            st.step_row()?
        };
        if !migrated_speed_records {
            db.exec("BEGIN IMMEDIATE;")?;
            let mig_res = (|| -> Result<(), String> {
                for (alias, canon) in [(1, 0), (4, 3), (2, 5)] {
                    db.exec(&format!(
                        "INSERT INTO track_records (player_id, track_id, speed_type, best_time_ms, best_run_id, kart_id, kart_folder, char_name, ghost_blob, updated_at)
                         SELECT player_id, track_id, {canon}, best_time_ms, best_run_id, kart_id, kart_folder, char_name, ghost_blob, updated_at
                           FROM track_records WHERE speed_type = {alias}
                         ON CONFLICT(player_id, track_id, speed_type) DO UPDATE SET
                           best_time_ms = CASE WHEN excluded.best_time_ms < track_records.best_time_ms THEN excluded.best_time_ms ELSE track_records.best_time_ms END,
                           best_run_id  = CASE WHEN excluded.best_time_ms < track_records.best_time_ms THEN excluded.best_run_id  ELSE track_records.best_run_id  END,
                           kart_id      = CASE WHEN excluded.best_time_ms < track_records.best_time_ms THEN excluded.kart_id      ELSE track_records.kart_id      END,
                           kart_folder  = CASE WHEN excluded.best_time_ms < track_records.best_time_ms THEN excluded.kart_folder  ELSE track_records.kart_folder  END,
                           char_name    = CASE WHEN excluded.best_time_ms < track_records.best_time_ms THEN excluded.char_name    ELSE track_records.char_name    END,
                           ghost_blob   = CASE WHEN excluded.best_time_ms < track_records.best_time_ms THEN COALESCE(excluded.ghost_blob, track_records.ghost_blob) ELSE COALESCE(track_records.ghost_blob, excluded.ghost_blob) END,
                           updated_at   = CASE WHEN excluded.best_time_ms < track_records.best_time_ms THEN excluded.updated_at   ELSE track_records.updated_at   END;
                         DELETE FROM track_records WHERE speed_type = {alias};
                         UPDATE race_runs SET speed_type = {canon} WHERE speed_type = {alias};"
                    ))?;
                }
                db.exec(
                    "INSERT OR REPLACE INTO schema_meta (key, val)
                     VALUES ('migrated_canonical_speed_records_v1', '1');",
                )?;
                Ok(())
            })();
            match mig_res {
                Ok(()) => db.exec("COMMIT;")?,
                Err(e) => {
                    let _ = db.exec("ROLLBACK;");
                    return Err(e);
                }
            }
        }
        // One-time cleanup: purge pre-lap-fix corrupted `village_R01` (城镇高速公路) records from
        // `yo` and `twcc` (recorded before the lap double-counting fix) without touching future runs.
        let cleaned_village_r01 = {
            let mut st = db.prepare(
                "SELECT val FROM schema_meta WHERE key = 'cleanup_village_r01_yo_twcc_v1'",
            )?;
            st.step_row()?
        };
        if !cleaned_village_r01 {
            db.exec(
                "BEGIN IMMEDIATE;
                 DELETE FROM track_records
                  WHERE lower(track_id) = 'village_r01'
                    AND best_time_ms < 115000
                    AND player_id IN (SELECT id FROM players WHERE lower(username) IN ('yo', 'twcc'));
                 DELETE FROM race_runs
                  WHERE lower(track_id) = 'village_r01'
                    AND finish_time_ms < 115000
                    AND player_id IN (SELECT id FROM players WHERE lower(username) IN ('yo', 'twcc'));
                 INSERT OR IGNORE INTO track_records
                   (player_id, track_id, speed_type, best_time_ms, best_run_id, kart_id, kart_folder, char_name, ghost_blob, updated_at)
                 SELECT r.player_id, r.track_id, r.speed_type, r.finish_time_ms, r.id, r.kart_id, r.kart_folder, r.char_name, NULL, r.created_at
                 FROM race_runs r
                 WHERE lower(r.track_id) = 'village_r01'
                   AND r.player_id IN (SELECT id FROM players WHERE lower(username) IN ('yo', 'twcc'))
                   AND r.id = (
                     SELECT r2.id FROM race_runs r2
                     WHERE r2.player_id = r.player_id
                       AND lower(r2.track_id) = lower(r.track_id)
                       AND r2.speed_type = r.speed_type
                     ORDER BY r2.finish_time_ms ASC, r2.id ASC
                     LIMIT 1
                   );
                 INSERT OR REPLACE INTO schema_meta (key, val)
                  VALUES ('cleanup_village_r01_yo_twcc_v1', '1');
                 COMMIT;",
            )?;
        }
        // Team N2O makes times incomparable. Keep history and payouts, but rebuild
        // record flags and standings from solo finishes. Only current PBs store ghosts.
        let solo_migrated = {
            let mut st = db.prepare("SELECT 1 FROM schema_meta WHERE key = 'solo_records_v1'")?;
            st.step_row()?
        };
        if !solo_migrated {
            let modes = SOLO_MODES.join("', '");
            db.exec(&format!(
                "BEGIN IMMEDIATE;
                 CREATE TEMP TABLE solo_results AS
                 SELECT id,
                        ROW_NUMBER() OVER (PARTITION BY player_id, lower(track_id), speed_type
                                           ORDER BY finish_time_ms, id) AS place,
                        MIN(finish_time_ms) OVER (PARTITION BY player_id, lower(track_id), speed_type
                                                  ORDER BY id ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING) AS prior_best
                 FROM race_runs WHERE lower(trim(mode)) IN ('{modes}');
                 UPDATE race_runs SET is_pb = id IN (
                     SELECT r.id FROM race_runs r JOIN solo_results s ON s.id = r.id
                     WHERE s.prior_best IS NULL OR r.finish_time_ms < s.prior_best
                 );
                 DELETE FROM track_records
                 WHERE best_run_id NOT IN (SELECT id FROM solo_results WHERE place = 1);
                 INSERT OR IGNORE INTO track_records
                   (player_id, track_id, speed_type, best_time_ms, best_run_id, kart_id, kart_folder, char_name, ghost_blob, updated_at)
                 SELECT r.player_id, r.track_id, r.speed_type, r.finish_time_ms, r.id,
                        r.kart_id, r.kart_folder, r.char_name, NULL, r.created_at
                 FROM race_runs r JOIN solo_results s ON s.id = r.id WHERE s.place = 1;
                 DROP TABLE solo_results;
                 INSERT OR REPLACE INTO schema_meta (key, val) VALUES ('solo_records_v1', '1');
                 COMMIT;"
            ))?;
        }
        Ok(Self {
            db: Mutex::new(db),
            unlock_all,
        })
    }

    fn load_profile_locked(&self, db: &RawDb, player_id: i64) -> Result<PlayerProfile, String> {
        let mut st = db.prepare(
            "SELECT id, username, pass_hash, lucci, rp, equipped_kart_id, equipped_kart_folder, equipped_char, license_level
             FROM players WHERE id = ?1",
        )?;
        st.bind_i64(1, player_id)?;
        if !st.step_row()? {
            return Err("player not found".into());
        }
        let id = st.col_i64(0);
        let username = st.col_str(1);
        let has_password = st.col_opt_str(2).is_some();
        let lucci = st.col_i64(3).max(0) as u32;
        let rp = st.col_i64(4).max(0) as u32;
        let equipped_kart_id = st.col_i64(5) as i16;
        let equipped_kart_folder = st.col_str(6);
        let equipped_char = st.col_str(7);
        let license_level = st.col_i64(8).clamp(0, 7) as u8;
        drop(st);

        let license_exams_cleared = {
            let mut cnt = db.prepare(
                "SELECT COUNT(*) FROM license_progress WHERE player_id = ?1 AND passed != 0",
            )?;
            cnt.bind_i64(1, player_id)?;
            if cnt.step_row()? {
                cnt.col_i64(0).max(0) as u32
            } else {
                0
            }
        };
        let story_steps_cleared = {
            let mut cnt = db.prepare(
                "SELECT COUNT(*) FROM story_progress WHERE player_id = ?1 AND cleared != 0",
            )?;
            cnt.bind_i64(1, player_id)?;
            if cnt.step_row()? {
                cnt.col_i64(0).max(0) as u32
            } else {
                0
            }
        };

        let mut owned_karts: Vec<i16> = STARTER_KART_IDS.to_vec();
        let mut owned_chars: Vec<String> = STARTER_CHARS.iter().map(|s| (*s).to_string()).collect();
        {
            let mut inv = db.prepare(
                "SELECT item_kind, item_key FROM player_inventory WHERE player_id = ?1 ORDER BY acquired_at ASC",
            )?;
            inv.bind_i64(1, player_id)?;
            while inv.step_row()? {
                let kind = inv.col_str(0);
                let key = inv.col_str(1);
                if kind == "kart" {
                    if let Ok(kid) = key.parse::<i16>() {
                        if !owned_karts.contains(&kid) {
                            owned_karts.push(kid);
                        }
                    }
                } else if kind == "char" {
                    let lower = key.to_ascii_lowercase();
                    if !owned_chars.iter().any(|c| c.eq_ignore_ascii_case(&lower)) {
                        owned_chars.push(lower);
                    }
                }
            }
        }

        let mut records = Vec::new();
        {
            let mut rec = db.prepare(
                "SELECT track_id, speed_type, best_time_ms, kart_id, kart_folder, char_name, best_run_id,
                        (ghost_blob IS NOT NULL AND length(ghost_blob) > 0)
                 FROM track_records WHERE player_id = ?1 ORDER BY track_id ASC, speed_type ASC",
            )?;
            rec.bind_i64(1, player_id)?;
            while rec.step_row()? {
                records.push(PlayerTrackBest {
                    track_id: rec.col_str(0),
                    speed_type: rec.col_i64(1) as u8,
                    best_time_ms: rec.col_i64(2).max(0) as u32,
                    kart_id: rec.col_i64(3) as i16,
                    kart_folder: rec.col_str(4),
                    char_name: rec.col_str(5),
                    run_id: rec.col_i64(6),
                    has_ghost: rec.col_i64(7) != 0,
                });
            }
        }

        Ok(PlayerProfile {
            id,
            username,
            has_password,
            lucci,
            rp,
            license_level,
            license_exams_cleared,
            story_steps_cleared,
            equipped_kart_id,
            equipped_kart_folder,
            equipped_char,
            owned_karts,
            owned_chars,
            unlock_all: self.unlock_all,
            records,
        })
    }

    fn resolve_player_id_locked(&self, db: &RawDb, token: &str) -> Result<Option<i64>, String> {
        let t = token.trim();
        if t.is_empty() {
            return Ok(None);
        }
        let mut st = db.prepare("SELECT player_id FROM sessions WHERE token = ?1")?;
        st.bind_str(1, t)?;
        if st.step_row()? {
            Ok(Some(st.col_i64(0)))
        } else {
            Ok(None)
        }
    }

    fn issue_session_locked(&self, db: &RawDb, player_id: i64, username: &str) -> Result<String, String> {
        let now = unix_now_secs();
        let token = generate_token(player_id, username);
        let mut ins = db.prepare(
            "INSERT INTO sessions (token, player_id, created_at) VALUES (?1, ?2, ?3)",
        )?;
        ins.bind_str(1, &token)?;
        ins.bind_i64(2, player_id)?;
        ins.bind_i64(3, now)?;
        ins.exec_done()?;
        Ok(token)
    }
}

impl PlayerStore for SqliteStore {
    fn login_or_register(&self, username: &str, password: Option<&str>) -> Result<LoginOutcome, String> {
        let clean = normalize_username(username)?;
        let pw = password.map(str::trim).filter(|s| !s.is_empty());
        let db = self.db.lock().map_err(|_| "store lock poisoned".to_string())?;
        let now = unix_now_secs();

        let existing = {
            let mut st = db.prepare("SELECT id, pass_hash FROM players WHERE username = ?1")?;
            st.bind_str(1, &clean)?;
            if st.step_row()? {
                Some((st.col_i64(0), st.col_opt_str(1)))
            } else {
                None
            }
        };

        let (player_id, is_new) = if let Some((pid, pass_hash)) = existing {
            if let Some(stored) = pass_hash {
                let supplied = pw.ok_or_else(|| "This username is password-protected".to_string())?;
                if !verify_password(supplied, &stored) {
                    return Err("Incorrect password for this username".to_string());
                }
            }
            let mut upd = db.prepare("UPDATE players SET last_seen_at = ?1 WHERE id = ?2")?;
            upd.bind_i64(1, now)?;
            upd.bind_i64(2, pid)?;
            upd.exec_done()?;
            (pid, false)
        } else {
            let pass_hash = pw.map(|p| {
                let salt = generate_salt(&clean);
                hash_password(p, &salt)
            });
            db.exec("BEGIN IMMEDIATE")?;
            let res = (|| -> Result<i64, String> {
                let mut ins = db.prepare(
                    "INSERT INTO players (username, pass_hash, lucci, rp, equipped_kart_id, equipped_kart_folder, equipped_char, created_at, last_seen_at)
                     VALUES (?1, ?2, ?3, 0, 0, 'practice0', 'dao', ?4, ?4)",
                )?;
                ins.bind_str(1, &clean)?;
                ins.bind_opt_str(2, pass_hash.as_deref())?;
                ins.bind_i64(3, STARTER_LUCCI as i64)?;
                ins.bind_i64(4, now)?;
                ins.exec_done()?;
                let pid = db.last_insert_rowid();

                for &kid in STARTER_KART_IDS {
                    let mut st = db.prepare(
                        "INSERT OR IGNORE INTO player_inventory (player_id, item_kind, item_key, acquired_at) VALUES (?1, 'kart', ?2, ?3)",
                    )?;
                    st.bind_i64(1, pid)?;
                    st.bind_str(2, &kid.to_string())?;
                    st.bind_i64(3, now)?;
                    st.exec_done()?;
                }
                for &ch in STARTER_CHARS {
                    let mut st = db.prepare(
                        "INSERT OR IGNORE INTO player_inventory (player_id, item_kind, item_key, acquired_at) VALUES (?1, 'char', ?2, ?3)",
                    )?;
                    st.bind_i64(1, pid)?;
                    st.bind_str(2, ch)?;
                    st.bind_i64(3, now)?;
                    st.exec_done()?;
                }
                Ok(pid)
            })();
            match res {
                Ok(pid) => {
                    db.exec("COMMIT")?;
                    (pid, true)
                }
                Err(e) => {
                    let _ = db.exec("ROLLBACK");
                    return Err(e);
                }
            }
        };

        let token = self.issue_session_locked(&db, player_id, &clean)?;
        let profile = self.load_profile_locked(&db, player_id)?;
        Ok(LoginOutcome {
            token,
            is_new_account: is_new,
            profile,
        })
    }

    fn resolve_session(&self, token: &str) -> Result<Option<PlayerProfile>, String> {
        let db = self.db.lock().map_err(|_| "store lock poisoned".to_string())?;
        let Some(pid) = self.resolve_player_id_locked(&db, token)? else {
            return Ok(None);
        };
        Ok(Some(self.load_profile_locked(&db, pid)?))
    }

    fn logout_session(&self, token: &str) -> Result<Option<String>, String> {
        let t = token.trim();
        if t.is_empty() {
            return Ok(None);
        }
        let db = self.db.lock().map_err(|_| "store lock poisoned".to_string())?;
        let username = {
            let mut st = db.prepare(
                "SELECT p.username FROM sessions s JOIN players p ON p.id = s.player_id WHERE s.token = ?1",
            )?;
            st.bind_str(1, t)?;
            if st.step_row()? {
                Some(st.col_str(0))
            } else {
                None
            }
        };
        let mut del = db.prepare("DELETE FROM sessions WHERE token = ?1")?;
        del.bind_str(1, t)?;
        del.exec_done()?;
        Ok(username)
    }

    fn equip_loadout(
        &self,
        token: &str,
        kart_id: Option<i16>,
        kart_folder: Option<&str>,
        char_name: Option<&str>,
    ) -> Result<PlayerProfile, String> {
        let db = self.db.lock().map_err(|_| "store lock poisoned".to_string())?;
        let pid = self
            .resolve_player_id_locked(&db, token)?
            .ok_or_else(|| "unauthorized".to_string())?;
        let cur = self.load_profile_locked(&db, pid)?;

        let next_kart_id = kart_id.unwrap_or(cur.equipped_kart_id);
        let next_kart_folder = kart_folder
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(cur.equipped_kart_folder.as_str())
            .to_string();
        let next_char = char_name
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .unwrap_or(cur.equipped_char.clone());

        if kart_id.is_some() && !cur.owns_kart(next_kart_id) {
            return Err("You do not own this kart yet — buy it in My Garage Shop first".into());
        }
        if char_name.is_some() && !cur.owns_char(&next_char) {
            return Err("You do not own this character yet — buy it in Shop first".into());
        }

        let mut upd = db.prepare(
            "UPDATE players SET equipped_kart_id = ?1, equipped_kart_folder = ?2, equipped_char = ?3, last_seen_at = ?4 WHERE id = ?5",
        )?;
        upd.bind_i64(1, next_kart_id as i64)?;
        upd.bind_str(2, &next_kart_folder)?;
        upd.bind_str(3, &next_char)?;
        upd.bind_i64(4, unix_now_secs())?;
        upd.bind_i64(5, pid)?;
        upd.exec_done()?;

        self.load_profile_locked(&db, pid)
    }

    fn buy_item(
        &self,
        token: &str,
        item_kind: &str,
        item_key: &str,
        kart_folder_hint: Option<&str>,
    ) -> Result<PlayerProfile, String> {
        let kind = item_kind.trim().to_ascii_lowercase();
        if kind != "kart" && kind != "char" {
            return Err("item_kind must be 'kart' or 'char'".into());
        }
        let key_clean = if kind == "char" {
            item_key.trim().to_ascii_lowercase()
        } else {
            item_key
                .trim()
                .parse::<i16>()
                .map_err(|_| "invalid kart id".to_string())?
                .to_string()
        };

        let db = self.db.lock().map_err(|_| "store lock poisoned".to_string())?;
        let pid = self
            .resolve_player_id_locked(&db, token)?
            .ok_or_else(|| "unauthorized".to_string())?;
        let cur = self.load_profile_locked(&db, pid)?;

        let (already_owned, price) = if kind == "kart" {
            let kid: i16 = key_clean.parse().unwrap_or(0);
            (
                cur.owns_kart(kid),
                kart_shop_price(kid, kart_folder_hint.unwrap_or("")),
            )
        } else {
            (cur.owns_char(&key_clean), char_shop_price(&key_clean))
        };

        if already_owned {
            return Ok(cur);
        }
        if cur.lucci < price {
            return Err(format!(
                "Not enough Lucci (need {price}, you have {})",
                cur.lucci
            ));
        }

        let now = unix_now_secs();
        db.exec("BEGIN IMMEDIATE")?;
        let tx = (|| -> Result<(), String> {
            let mut upd = db.prepare("UPDATE players SET lucci = lucci - ?1, last_seen_at = ?2 WHERE id = ?3")?;
            upd.bind_i64(1, price as i64)?;
            upd.bind_i64(2, now)?;
            upd.bind_i64(3, pid)?;
            upd.exec_done()?;

            let mut ins = db.prepare(
                "INSERT OR IGNORE INTO player_inventory (player_id, item_kind, item_key, acquired_at) VALUES (?1, ?2, ?3, ?4)",
            )?;
            ins.bind_i64(1, pid)?;
            ins.bind_str(2, &kind)?;
            ins.bind_str(3, &key_clean)?;
            ins.bind_i64(4, now)?;
            ins.exec_done()?;

            // Auto-equip newly purchased item!
            if kind == "kart" {
                let kid: i16 = key_clean.parse().unwrap_or(cur.equipped_kart_id);
                let folder = kart_folder_hint
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(cur.equipped_kart_folder.as_str());
                let mut eq = db.prepare(
                    "UPDATE players SET equipped_kart_id = ?1, equipped_kart_folder = ?2 WHERE id = ?3",
                )?;
                eq.bind_i64(1, kid as i64)?;
                eq.bind_str(2, folder)?;
                eq.bind_i64(3, pid)?;
                eq.exec_done()?;
            } else {
                let mut eq = db.prepare("UPDATE players SET equipped_char = ?1 WHERE id = ?2")?;
                eq.bind_str(1, &key_clean)?;
                eq.bind_i64(2, pid)?;
                eq.exec_done()?;
            }
            Ok(())
        })();
        match tx {
            Ok(()) => db.exec("COMMIT")?,
            Err(e) => {
                let _ = db.exec("ROLLBACK");
                return Err(e);
            }
        }

        self.load_profile_locked(&db, pid)
    }

    fn submit_run(&self, token: &str, req: SubmitRunReq) -> Result<SubmitRunResp, String> {
        if req.finish_time_ms < 2_000 || req.finish_time_ms > 3_600_000 {
            return Err("invalid finish_time_ms".into());
        }
        let track_id = req.track_id.trim().to_string();
        if track_id.is_empty() || track_id.len() > 64 {
            return Err("invalid track_id".into());
        }
        let db = self.db.lock().map_err(|_| "store lock poisoned".to_string())?;
        let pid = self
            .resolve_player_id_locked(&db, token)?
            .ok_or_else(|| "unauthorized".to_string())?;
        let now = unix_now_secs();
        let speed_type = canonical_speed_type(req.speed_type);

        db.exec("BEGIN IMMEDIATE")?;
        let res = (|| -> Result<(i64, bool, bool, u32, u32), String> {
            let prev_pb: Option<u32> = {
                let mut st = db.prepare(
                    "SELECT best_time_ms FROM track_records WHERE player_id = ?1 AND lower(track_id) = lower(?2) AND speed_type = ?3",
                )?;
                st.bind_i64(1, pid)?;
                st.bind_str(2, &track_id)?;
                st.bind_i64(3, speed_type as i64)?;
                if st.step_row()? {
                    Some(st.col_i64(0).max(0) as u32)
                } else {
                    None
                }
            };
            let prev_wr: Option<u32> = {
                let mut st = db.prepare(
                    "SELECT MIN(best_time_ms) FROM track_records WHERE lower(track_id) = lower(?1) AND speed_type = ?2",
                )?;
                st.bind_str(1, &track_id)?;
                st.bind_i64(2, speed_type as i64)?;
                if st.step_row()? {
                    let v = st.col_i64(0);
                    if v > 0 { Some(v as u32) } else { None }
                } else {
                    None
                }
            };

            let solo = SOLO_MODES.contains(&req.mode.trim().to_ascii_lowercase().as_str());
            let is_pb = solo && prev_pb.map(|b| req.finish_time_ms < b).unwrap_or(true);
            let is_server_record = solo && prev_wr.map(|w| req.finish_time_ms < w).unwrap_or(true);
            let (lucci_earned, rp_earned) =
                compute_race_rewards(&req.mode, req.rank.max(1), is_pb, is_server_record);

            let splits_json = format!(
                "[{}]",
                req.lap_splits_ms
                    .iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            );

            let mut ins = db.prepare(
                "INSERT INTO race_runs
                 (player_id, track_id, mode, speed_type, kart_id, kart_folder, char_name, finish_time_ms, lap_splits_json, rank, lucci_earned, rp_earned, is_pb, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            )?;
            ins.bind_i64(1, pid)?;
            ins.bind_str(2, &track_id)?;
            ins.bind_str(3, &req.mode)?;
            ins.bind_i64(4, speed_type as i64)?;
            ins.bind_i64(5, req.kart_id as i64)?;
            ins.bind_str(6, &req.kart_folder)?;
            ins.bind_str(7, &req.char_name)?;
            ins.bind_i64(8, req.finish_time_ms as i64)?;
            ins.bind_str(9, &splits_json)?;
            ins.bind_i64(10, req.rank.max(1) as i64)?;
            ins.bind_i64(11, lucci_earned as i64)?;
            ins.bind_i64(12, rp_earned as i64)?;
            ins.bind_i64(13, if is_pb { 1 } else { 0 })?;
            ins.bind_i64(14, now)?;
            ins.exec_done()?;
            let run_id = db.last_insert_rowid();

            if is_pb {
                let mut up = db.prepare(
                    "INSERT INTO track_records (player_id, track_id, speed_type, best_time_ms, best_run_id, kart_id, kart_folder, char_name, ghost_blob, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                     ON CONFLICT(player_id, track_id, speed_type) DO UPDATE SET
                        best_time_ms = excluded.best_time_ms,
                        best_run_id  = excluded.best_run_id,
                        kart_id      = excluded.kart_id,
                        kart_folder  = excluded.kart_folder,
                        char_name    = excluded.char_name,
                        ghost_blob   = COALESCE(excluded.ghost_blob, track_records.ghost_blob),
                        updated_at   = excluded.updated_at",
                )?;
                up.bind_i64(1, pid)?;
                up.bind_str(2, &track_id)?;
                up.bind_i64(3, speed_type as i64)?;
                up.bind_i64(4, req.finish_time_ms as i64)?;
                up.bind_i64(5, run_id)?;
                up.bind_i64(6, req.kart_id as i64)?;
                up.bind_str(7, &req.kart_folder)?;
                up.bind_str(8, &req.char_name)?;
                up.bind_opt_blob(9, req.ghost_bytes.as_deref())?;
                up.bind_i64(10, now)?;
                up.exec_done()?;
            }

            let mut pay = db.prepare(
                "UPDATE players SET lucci = lucci + ?1, rp = rp + ?2, last_seen_at = ?3 WHERE id = ?4",
            )?;
            pay.bind_i64(1, lucci_earned as i64)?;
            pay.bind_i64(2, rp_earned as i64)?;
            pay.bind_i64(3, now)?;
            pay.bind_i64(4, pid)?;
            pay.exec_done()?;

            Ok((run_id, is_pb, is_server_record, lucci_earned, rp_earned))
        })();

        let (run_id, is_pb, is_server_record, lucci_earned, rp_earned) = match res {
            Ok(v) => {
                db.exec("COMMIT")?;
                v
            }
            Err(e) => {
                let _ = db.exec("ROLLBACK");
                return Err(e);
            }
        };

        let profile = self.load_profile_locked(&db, pid)?;
        Ok(SubmitRunResp {
            run_id,
            is_pb,
            is_server_record,
            lucci_earned,
            rp_earned,
            profile,
        })
    }

    fn track_leaderboard(
        &self,
        viewer_token: Option<&str>,
        track_id: &str,
        speed_type: u8,
        limit: usize,
    ) -> Result<TrackLeaderboard, String> {
        let speed_type = canonical_speed_type(speed_type);
        let db = self.db.lock().map_err(|_| "store lock poisoned".to_string())?;
        let viewer_pid = match viewer_token {
            Some(tok) => self.resolve_player_id_locked(&db, tok)?,
            None => None,
        };

        let personal_best = if let Some(pid) = viewer_pid {
            let mut st = db.prepare(
                "SELECT track_id, speed_type, best_time_ms, kart_id, kart_folder, char_name, best_run_id,
                        (ghost_blob IS NOT NULL AND length(ghost_blob) > 0)
                 FROM track_records WHERE player_id = ?1 AND lower(track_id) = lower(?2) AND speed_type = ?3",
            )?;
            st.bind_i64(1, pid)?;
            st.bind_str(2, track_id)?;
            st.bind_i64(3, speed_type as i64)?;
            if st.step_row()? {
                Some(PlayerTrackBest {
                    track_id: st.col_str(0),
                    speed_type: st.col_i64(1) as u8,
                    best_time_ms: st.col_i64(2).max(0) as u32,
                    kart_id: st.col_i64(3) as i16,
                    kart_folder: st.col_str(4),
                    char_name: st.col_str(5),
                    run_id: st.col_i64(6),
                    has_ghost: st.col_i64(7) != 0,
                })
            } else {
                None
            }
        } else {
            None
        };

        let mut top_records = Vec::new();
        {
            let mut st = db.prepare(
                "SELECT p.username, r.best_time_ms, r.kart_id, r.kart_folder, r.char_name, r.best_run_id,
                        (r.ghost_blob IS NOT NULL AND length(r.ghost_blob) > 0), r.updated_at
                 FROM track_records r
                 JOIN players p ON p.id = r.player_id
                 WHERE lower(r.track_id) = lower(?1) AND r.speed_type = ?2
                 ORDER BY r.best_time_ms ASC, r.updated_at ASC
                 LIMIT ?3",
            )?;
            st.bind_str(1, track_id)?;
            st.bind_i64(2, speed_type as i64)?;
            st.bind_i64(3, limit.clamp(1, 50) as i64)?;
            let mut rank = 1u32;
            while st.step_row()? {
                top_records.push(TrackLeaderboardEntry {
                    rank,
                    username: st.col_str(0),
                    best_time_ms: st.col_i64(1).max(0) as u32,
                    kart_id: st.col_i64(2) as i16,
                    kart_folder: st.col_str(3),
                    char_name: st.col_str(4),
                    run_id: st.col_i64(5),
                    has_ghost: st.col_i64(6) != 0,
                    updated_at: st.col_i64(7),
                });
                rank += 1;
            }
        }

        let mut recent_runs = Vec::new();
        if let Some(pid) = viewer_pid {
            let mut st = db.prepare(
                "SELECT rr.id, p.username, rr.track_id, rr.mode, rr.speed_type, rr.kart_id, rr.kart_folder,
                        rr.char_name, rr.finish_time_ms, rr.lap_splits_json, rr.rank, rr.lucci_earned, rr.rp_earned, rr.is_pb, rr.created_at
                 FROM race_runs rr
                 JOIN players p ON p.id = rr.player_id
                 WHERE rr.player_id = ?1 AND lower(rr.track_id) = lower(?2) AND rr.speed_type = ?3
                 ORDER BY rr.created_at DESC, rr.id DESC
                 LIMIT 10",
            )?;
            st.bind_i64(1, pid)?;
            st.bind_str(2, track_id)?;
            st.bind_i64(3, speed_type as i64)?;
            while st.step_row()? {
                let splits_raw = st.col_str(9);
                let lap_splits_ms = splits_raw
                    .trim_matches(|c| c == '[' || c == ']')
                    .split(',')
                    .filter_map(|p| p.trim().parse::<u32>().ok())
                    .collect();
                recent_runs.push(RaceRunRecord {
                    run_id: st.col_i64(0),
                    username: st.col_str(1),
                    track_id: st.col_str(2),
                    mode: st.col_str(3),
                    speed_type: st.col_i64(4) as u8,
                    kart_id: st.col_i64(5) as i16,
                    kart_folder: st.col_str(6),
                    char_name: st.col_str(7),
                    finish_time_ms: st.col_i64(8).max(0) as u32,
                    lap_splits_ms,
                    rank: st.col_i64(10).max(1) as u8,
                    lucci_earned: st.col_i64(11).max(0) as u32,
                    rp_earned: st.col_i64(12).max(0) as u32,
                    is_pb: st.col_i64(13) != 0,
                    created_at: st.col_i64(14),
                });
            }
        }

        Ok(TrackLeaderboard {
            track_id: track_id.to_string(),
            speed_type,
            personal_best,
            top_records,
            recent_runs,
        })
    }

    fn load_ghost_by_run_id(&self, run_id: i64) -> Result<Option<Vec<u8>>, String> {
        let db = self.db.lock().map_err(|_| "store lock poisoned".to_string())?;
        let mut st = db.prepare("SELECT ghost_blob FROM track_records WHERE best_run_id = ?1 LIMIT 1")?;
        st.bind_i64(1, run_id)?;
        if st.step_row()? {
            Ok(st.col_opt_blob(0))
        } else {
            Ok(None)
        }
    }

    fn load_track_ghost(
        &self,
        viewer_token: Option<&str>,
        track_id: &str,
        speed_type: u8,
        target: &str,
    ) -> Result<Option<(i64, Vec<u8>)>, String> {
        let speed_type = canonical_speed_type(speed_type);
        let db = self.db.lock().map_err(|_| "store lock poisoned".to_string())?;
        if let Some(run_id_str) = target
            .strip_prefix("run:")
            .or_else(|| target.strip_prefix("run%3A"))
            .or_else(|| target.strip_prefix("run%3a"))
        {
            let Ok(run_id) = run_id_str.trim().parse::<i64>() else {
                return Ok(None);
            };
            let mut st = db.prepare(
                "SELECT best_run_id, ghost_blob FROM track_records
                 WHERE best_run_id = ?1
                   AND lower(track_id) = lower(?2)
                   AND speed_type = ?3
                   AND ghost_blob IS NOT NULL AND length(ghost_blob) > 0
                 LIMIT 1",
            )?;
            st.bind_i64(1, run_id)?;
            st.bind_str(2, track_id)?;
            st.bind_i64(3, speed_type as i64)?;
            if st.step_row()? {
                if let Some(blob) = st.col_opt_blob(1) {
                    return Ok(Some((st.col_i64(0), blob)));
                }
            }
            return Ok(None);
        }
        if target.eq_ignore_ascii_case("pb") {
            let Some(tok) = viewer_token else {
                return Ok(None);
            };
            let Some(pid) = self.resolve_player_id_locked(&db, tok)? else {
                return Ok(None);
            };
            let mut st = db.prepare(
                "SELECT best_run_id, ghost_blob FROM track_records
                 WHERE player_id = ?1 AND lower(track_id) = lower(?2) AND speed_type = ?3
                   AND ghost_blob IS NOT NULL AND length(ghost_blob) > 0
                 LIMIT 1",
            )?;
            st.bind_i64(1, pid)?;
            st.bind_str(2, track_id)?;
            st.bind_i64(3, speed_type as i64)?;
            if st.step_row()? {
                if let Some(blob) = st.col_opt_blob(1) {
                    return Ok(Some((st.col_i64(0), blob)));
                }
            }
            return Ok(None);
        }
        if !target.eq_ignore_ascii_case("wr") && !target.eq_ignore_ascii_case("top") {
            return Ok(None);
        }

        // Explicit `"wr"` / `"top"`: fastest ghost on the server for `(track_id, speed_type)`.
        let mut st = db.prepare(
            "SELECT best_run_id, ghost_blob FROM track_records
             WHERE lower(track_id) = lower(?1) AND speed_type = ?2
               AND ghost_blob IS NOT NULL AND length(ghost_blob) > 0
             ORDER BY best_time_ms ASC
             LIMIT 1",
        )?;
        st.bind_str(1, track_id)?;
        st.bind_i64(2, speed_type as i64)?;
        if st.step_row()? {
            if let Some(blob) = st.col_opt_blob(1) {
                return Ok(Some((st.col_i64(0), blob)));
            }
        }
        Ok(None)
    }

    fn list_license_progress(&self, token: &str) -> Result<Vec<LicenseProgressRow>, String> {
        let db = self.db.lock().map_err(|_| "db lock poisoned".to_string())?;
        let Some(pid) = self.resolve_player_id_locked(&db, token)? else {
            return Ok(Vec::new());
        };
        let mut st = db.prepare(
            "SELECT exam_id, passed, best_time_ms, attempts FROM license_progress WHERE player_id = ?1",
        )?;
        st.bind_i64(1, pid)?;
        let mut out = Vec::new();
        while st.step_row()? {
            let best_time_ms = unsafe {
                if sqlite3_column_type(st.ptr, 2) == SQLITE_NULL {
                    None
                } else {
                    Some(st.col_i64(2).max(0) as u32)
                }
            };
            out.push(LicenseProgressRow {
                exam_id: st.col_str(0),
                passed: st.col_i64(1) != 0,
                best_time_ms,
                attempts: st.col_i64(3).max(0) as u32,
            });
        }
        Ok(out)
    }

    fn record_license_result(
        &self,
        token: &str,
        exam_id: &str,
        passed: bool,
        time_ms: u32,
        grant_license_level: u8,
        reward_lucci: u32,
        reward_rp: u32,
        reward_kart_id: Option<i16>,
    ) -> Result<LicenseCompleteResp, String> {
        let db = self.db.lock().map_err(|_| "db lock poisoned".to_string())?;
        let pid = self
            .resolve_player_id_locked(&db, token)?
            .ok_or_else(|| "unauthorized session".to_string())?;
        let now = unix_now_secs();
        let exam_key = exam_id.trim().to_ascii_lowercase();

        let (prev_passed, prev_best, prev_attempts): (bool, Option<u32>, u32) = {
            let mut st = db.prepare(
                "SELECT passed, best_time_ms, attempts FROM license_progress WHERE player_id = ?1 AND exam_id = ?2",
            )?;
            st.bind_i64(1, pid)?;
            st.bind_str(2, &exam_key)?;
            if st.step_row()? {
                let best = unsafe {
                    if sqlite3_column_type(st.ptr, 1) == SQLITE_NULL {
                        None
                    } else {
                        Some(st.col_i64(1).max(0) as u32)
                    }
                };
                (st.col_i64(0) != 0, best, st.col_i64(2).max(0) as u32)
            } else {
                (false, None, 0)
            }
        };

        let first_clear = passed && !prev_passed;
        let new_passed = prev_passed || passed;
        let (new_best, is_new_best) = if passed && time_ms > 0 {
            match prev_best {
                Some(old) if time_ms < old => (Some(time_ms), true),
                Some(old) => (Some(old), false),
                None => (Some(time_ms), true),
            }
        } else {
            (prev_best, false)
        };
        let new_attempts = prev_attempts.saturating_add(1);

        {
            let mut up = db.prepare(
                "INSERT INTO license_progress (player_id, exam_id, passed, best_time_ms, attempts, first_cleared_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(player_id, exam_id) DO UPDATE SET
                    passed = CASE WHEN excluded.passed != 0 THEN 1 ELSE license_progress.passed END,
                    best_time_ms = COALESCE(excluded.best_time_ms, license_progress.best_time_ms),
                    attempts = excluded.attempts,
                    first_cleared_at = COALESCE(license_progress.first_cleared_at, excluded.first_cleared_at),
                    updated_at = excluded.updated_at",
            )?;
            up.bind_i64(1, pid)?;
            up.bind_str(2, &exam_key)?;
            up.bind_i64(3, if new_passed { 1 } else { 0 })?;
            match new_best {
                Some(b) => up.bind_i64(4, b as i64)?,
                None => up.bind_null(4)?,
            }
            up.bind_i64(5, new_attempts as i64)?;
            if first_clear {
                up.bind_i64(6, now)?;
            } else {
                up.bind_null(6)?;
            }
            up.bind_i64(7, now)?;
            up.exec_done()?;
        }

        // First clear grants full authentic reward; repeat clears grant modest practice bonus.
        let lucci_delta = if first_clear {
            reward_lucci
        } else if passed {
            (reward_lucci / 5).max(50)
        } else {
            0
        };
        let rp_delta = if first_clear {
            reward_rp
        } else if passed {
            (reward_rp / 4).max(15)
        } else {
            0
        };

        let old_license: u8 = {
            let mut st = db.prepare("SELECT license_level FROM players WHERE id = ?1")?;
            st.bind_i64(1, pid)?;
            if st.step_row()? {
                st.col_i64(0).clamp(0, 7) as u8
            } else {
                0
            }
        };
        let new_license_level = if passed && grant_license_level > old_license {
            grant_license_level.min(7)
        } else {
            old_license
        };
        let license_promoted = new_license_level > old_license;

        if lucci_delta > 0 || rp_delta > 0 || license_promoted {
            let mut upd = db.prepare(
                "UPDATE players SET lucci = lucci + ?1, rp = rp + ?2, license_level = ?3, last_seen_at = ?4 WHERE id = ?5",
            )?;
            upd.bind_i64(1, lucci_delta as i64)?;
            upd.bind_i64(2, rp_delta as i64)?;
            upd.bind_i64(3, new_license_level as i64)?;
            upd.bind_i64(4, now)?;
            upd.bind_i64(5, pid)?;
            upd.exec_done()?;
        }

        let mut reward_kart_granted = None;
        if first_clear {
            if let Some(kid) = reward_kart_id {
                let mut ins = db.prepare(
                    "INSERT OR IGNORE INTO player_inventory (player_id, item_kind, item_key, acquired_at)
                     VALUES (?1, 'kart', ?2, ?3)",
                )?;
                ins.bind_i64(1, pid)?;
                ins.bind_str(2, &kid.to_string())?;
                ins.bind_i64(3, now)?;
                ins.exec_done()?;
                reward_kart_granted = Some(kid);
            }
        }

        let profile = self.load_profile_locked(&db, pid)?;
        Ok(LicenseCompleteResp {
            first_clear,
            passed,
            license_promoted,
            new_license_level,
            lucci_delta,
            rp_delta,
            best_time_ms: new_best,
            is_new_best,
            reward_kart_granted,
            profile,
        })
    }

    fn list_story_progress(&self, token: &str) -> Result<Vec<StoryProgressRow>, String> {
        let db = self.db.lock().map_err(|_| "db lock poisoned".to_string())?;
        let Some(pid) = self.resolve_player_id_locked(&db, token)? else {
            return Ok(Vec::new());
        };
        let mut st = db.prepare(
            "SELECT chapter_id, step_id, cleared, best_time_ms, attempts FROM story_progress WHERE player_id = ?1",
        )?;
        st.bind_i64(1, pid)?;
        let mut out = Vec::new();
        while st.step_row()? {
            let best_time_ms = unsafe {
                if sqlite3_column_type(st.ptr, 3) == SQLITE_NULL {
                    None
                } else {
                    Some(st.col_i64(3).max(0) as u32)
                }
            };
            out.push(StoryProgressRow {
                chapter_id: st.col_i64(0).clamp(0, 255) as u8,
                step_id: st.col_i64(1).clamp(0, 255) as u8,
                cleared: st.col_i64(2) != 0,
                best_time_ms,
                attempts: st.col_i64(4).max(0) as u32,
            });
        }
        Ok(out)
    }

    fn record_story_result(
        &self,
        token: &str,
        chapter_id: u8,
        step_id: u8,
        chapter_total_steps: u8,
        cleared: bool,
        time_ms: u32,
        reward_lucci: u32,
        reward_rp: u32,
    ) -> Result<StoryCompleteResp, String> {
        let db = self.db.lock().map_err(|_| "db lock poisoned".to_string())?;
        let pid = self
            .resolve_player_id_locked(&db, token)?
            .ok_or_else(|| "unauthorized session".to_string())?;
        let now = unix_now_secs();

        let (prev_cleared, prev_best, prev_attempts): (bool, Option<u32>, u32) = {
            let mut st = db.prepare(
                "SELECT cleared, best_time_ms, attempts FROM story_progress WHERE player_id = ?1 AND chapter_id = ?2 AND step_id = ?3",
            )?;
            st.bind_i64(1, pid)?;
            st.bind_i64(2, chapter_id as i64)?;
            st.bind_i64(3, step_id as i64)?;
            if st.step_row()? {
                let best = unsafe {
                    if sqlite3_column_type(st.ptr, 1) == SQLITE_NULL {
                        None
                    } else {
                        Some(st.col_i64(1).max(0) as u32)
                    }
                };
                (st.col_i64(0) != 0, best, st.col_i64(2).max(0) as u32)
            } else {
                (false, None, 0)
            }
        };

        let prev_chapter_clears: u8 = {
            let mut st = db.prepare(
                "SELECT COUNT(*) FROM story_progress WHERE player_id = ?1 AND chapter_id = ?2 AND cleared != 0",
            )?;
            st.bind_i64(1, pid)?;
            st.bind_i64(2, chapter_id as i64)?;
            if st.step_row()? {
                st.col_i64(0).clamp(0, 255) as u8
            } else {
                0
            }
        };

        let first_clear = cleared && !prev_cleared;
        let new_cleared = prev_cleared || cleared;
        let (new_best, is_new_best) = if cleared && time_ms > 0 {
            match prev_best {
                Some(old) if time_ms < old => (Some(time_ms), true),
                Some(old) => (Some(old), false),
                None => (Some(time_ms), true),
            }
        } else {
            (prev_best, false)
        };
        let new_attempts = prev_attempts.saturating_add(1);

        {
            let mut up = db.prepare(
                "INSERT INTO story_progress (player_id, chapter_id, step_id, cleared, best_time_ms, attempts, first_cleared_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(player_id, chapter_id, step_id) DO UPDATE SET
                    cleared = CASE WHEN excluded.cleared != 0 THEN 1 ELSE story_progress.cleared END,
                    best_time_ms = COALESCE(excluded.best_time_ms, story_progress.best_time_ms),
                    attempts = excluded.attempts,
                    first_cleared_at = COALESCE(story_progress.first_cleared_at, excluded.first_cleared_at),
                    updated_at = excluded.updated_at",
            )?;
            up.bind_i64(1, pid)?;
            up.bind_i64(2, chapter_id as i64)?;
            up.bind_i64(3, step_id as i64)?;
            up.bind_i64(4, if new_cleared { 1 } else { 0 })?;
            match new_best {
                Some(b) => up.bind_i64(5, b as i64)?,
                None => up.bind_null(5)?,
            }
            up.bind_i64(6, new_attempts as i64)?;
            if first_clear {
                up.bind_i64(7, now)?;
            } else {
                up.bind_null(7)?;
            }
            up.bind_i64(8, now)?;
            up.exec_done()?;
        }

        let new_chapter_clears = prev_chapter_clears.saturating_add(if first_clear { 1 } else { 0 });
        let chapter_newly_cleared = first_clear
            && chapter_total_steps > 0
            && prev_chapter_clears < chapter_total_steps
            && new_chapter_clears >= chapter_total_steps;

        let mut lucci_delta = if first_clear {
            reward_lucci
        } else if cleared {
            (reward_lucci / 4).max(60)
        } else {
            0
        };
        let mut rp_delta = if first_clear {
            reward_rp
        } else if cleared {
            (reward_rp / 4).max(20)
        } else {
            0
        };
        if chapter_newly_cleared {
            lucci_delta = lucci_delta.saturating_add(2_000);
            rp_delta = rp_delta.saturating_add(300);
        }

        if lucci_delta > 0 || rp_delta > 0 {
            let mut upd = db.prepare(
                "UPDATE players SET lucci = lucci + ?1, rp = rp + ?2, last_seen_at = ?3 WHERE id = ?4",
            )?;
            upd.bind_i64(1, lucci_delta as i64)?;
            upd.bind_i64(2, rp_delta as i64)?;
            upd.bind_i64(3, now)?;
            upd.bind_i64(4, pid)?;
            upd.exec_done()?;
        }

        let profile = self.load_profile_locked(&db, pid)?;
        Ok(StoryCompleteResp {
            first_clear,
            cleared,
            chapter_newly_cleared,
            lucci_delta,
            rp_delta,
            best_time_ms: new_best,
            is_new_best,
            profile,
        })
    }
}

fn normalize_username(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Username cannot be empty".into());
    }
    // Unicode-aware: accepts letters/digits in any script (中文, 한글, かな, カナ, Cyrillic, …)
    // plus the classic `_ - .` separators. `is_alphanumeric()` is Unicode Alphabetic + Numeric.
    let clean: String = trimmed
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
        .take(16)
        .collect();
    if clean.chars().count() < 2 {
        return Err("Username must be 2-16 letters/digits (_ - . allowed)".into());
    }
    Ok(clean)
}

fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn read_entropy() -> [u8; 32] {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let mut seed = Vec::with_capacity(64);
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        use std::io::Read;
        let mut buf = [0u8; 32];
        if f.read_exact(&mut buf).is_ok() {
            seed.extend_from_slice(&buf);
        }
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    seed.extend_from_slice(&nanos.to_le_bytes());
    seed.extend_from_slice(&std::process::id().to_le_bytes());
    seed.extend_from_slice(&COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    sha256(&seed)
}

fn generate_salt(username: &str) -> String {
    let mut buf = read_entropy().to_vec();
    buf.extend_from_slice(username.as_bytes());
    to_hex(&sha256(&buf)[..16])
}

fn generate_token(player_id: i64, username: &str) -> String {
    let mut buf = read_entropy().to_vec();
    buf.extend_from_slice(&player_id.to_le_bytes());
    buf.extend_from_slice(username.as_bytes());
    format!("kr_{}", to_hex(&sha256(&buf)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GHOST_FLAG_GROUNDED, GhostSample, GhostTrack};

    #[test]
    fn sqlite_wal_auth_shop_records_and_ghost_roundtrip() {
        let store = SqliteStore::open_in_memory(false).expect("open sqlite");

        // 1) New account starts at 0 Lucci, 0 RP (Yellow 5-Finger Glove), and Practice Kart (`0`/`practice0`).
        let alice = store.login_or_register("Alice", None).expect("register alice");
        assert!(alice.is_new_account);
        assert_eq!(alice.profile.lucci, 0);
        assert_eq!(alice.profile.rp, 0);
        assert_eq!(alice.profile.equipped_kart_id, 0);
        assert_eq!(alice.profile.equipped_kart_folder, "practice0");
        assert!(alice.profile.owns_kart(0));
        assert!(!alice.profile.owns_kart(114));
        assert!(alice.profile.owns_char("dao"));
        assert!(!alice.profile.owns_char("marid"));

        // 2) Optional password-protected friend account rejects wrong password.
        let bob = store
            .login_or_register("Bob", Some("turbo99"))
            .expect("register bob");
        assert!(bob.profile.has_password);
        assert!(store.login_or_register("Bob", None).is_err());
        assert!(store.login_or_register("Bob", Some("wrong")).is_err());
        let bob2 = store
            .login_or_register("Bob", Some("turbo99"))
            .expect("re-login bob");
        assert!(!bob2.is_new_account);

        // 3) Before earning Lucci, purchasing a 2000-Lucci character fails cleanly.
        assert!(store.buy_item(&alice.token, "char", "marid", None).is_err());

        // 4) Submit a Time Attack run with compressed GhostTrack!
        let ghost = GhostTrack {
            track_id: "northeu_R01".into(),
            speed_type: 3,
            kart_id: 114,
            kart_folder: "cotton7".into(),
            char_name: "dao".into(),
            rider_name: "Alice".into(),
            finish_time_ms: 95_420,
            samples: vec![
                GhostSample {
                    t_ms: 0,
                    pos: [0.0, 0.0, 10.0],
                    quat: [0.0, 0.0, 0.0, 1.0],
                    speed_kmh: 0.0,
                    steer: 0.0,
                    flags: GHOST_FLAG_GROUNDED,
                    lap: 1,
                    ..Default::default()
                },
                GhostSample {
                    t_ms: 50,
                    pos: [1.0, 2.0, 10.0],
                    quat: [0.0, 0.0, 0.0, 1.0],
                    speed_kmh: 180.0,
                    steer: 0.1,
                    flags: GHOST_FLAG_GROUNDED,
                    lap: 1,
                    ..Default::default()
                },
            ],
        };
        let blob = ghost.encode_compressed().unwrap();
        let sub = store
            .submit_run(
                &alice.token,
                SubmitRunReq {
                    track_id: "northeu_R01".into(),
                    mode: "time".into(),
                    speed_type: 3,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                    finish_time_ms: 95_420,
                    lap_splits_ms: vec![95_420],
                    rank: 1,
                    ghost_bytes: Some(blob.clone()),
                },
            )
            .expect("submit alice run");
        assert!(sub.is_pb);
        assert!(sub.is_server_record);
        assert!(sub.lucci_earned >= 2000);
        assert!(sub.profile.rp > 0);

        // 5) Now that Alice earned Lucci, buy `marid` (2000 Lucci) & equip automatically.
        let lucci_before = sub.profile.lucci;
        let alice_prof = store
            .buy_item(&alice.token, "char", "marid", None)
            .expect("buy marid");
        assert_eq!(alice_prof.lucci, lucci_before - 2_000);
        assert!(alice_prof.owns_char("marid"));
        assert_eq!(alice_prof.equipped_char, "marid");

        // Bob sets an even faster time (92_100 ms) -> becomes #1 Server Record!
        let sub_bob = store
            .submit_run(
                &bob.token,
                SubmitRunReq {
                    track_id: "northeu_R01".into(),
                    mode: "time".into(),
                    speed_type: 3,
                    kart_id: 221,
                    kart_folder: "saber7".into(),
                    char_name: "bazzi".into(),
                    finish_time_ms: 92_100,
                    lap_splits_ms: vec![92_100],
                    rank: 1,
                    ghost_bytes: Some(blob),
                },
            )
            .expect("submit bob run");
        assert!(sub_bob.is_server_record);

        let lb = store
            .track_leaderboard(Some(&alice.token), "northeu_R01", 3, 10)
            .expect("leaderboard");
        assert_eq!(lb.top_records.len(), 2);
        assert_eq!(lb.top_records[0].username, "Bob");
        assert_eq!(lb.top_records[0].best_time_ms, 92_100);
        assert_eq!(lb.top_records[1].username, "Alice");
        assert_eq!(lb.personal_best.as_ref().unwrap().best_time_ms, 95_420);

        // Fetch both Alice's PB ghost and Server WR (#1) ghost!
        let (pb_id, pb_blob) = store
            .load_track_ghost(Some(&alice.token), "northeu_R01", 3, "pb")
            .unwrap()
            .expect("pb ghost");
        let (wr_id, wr_blob) = store
            .load_track_ghost(Some(&alice.token), "northeu_R01", 3, "wr")
            .unwrap()
            .expect("wr ghost");
        assert_eq!(pb_id, sub.run_id);
        assert_eq!(wr_id, sub_bob.run_id);
        assert_eq!(GhostTrack::decode_compressed(&pb_blob).unwrap().samples.len(), 2);
        assert_eq!(GhostTrack::decode_compressed(&wr_blob).unwrap().samples.len(), 2);
    }

    #[test]
    fn license_and_story_persistence_and_idempotent_rewards() {
        let store = SqliteStore::open_in_memory(false).expect("open mem db");
        let dao = store.login_or_register("DaoPro", None).expect("login");
        assert_eq!(dao.profile.license_level, 0);
        assert_eq!(dao.profile.license_exams_cleared, 0);
        assert_eq!(dao.profile.story_steps_cleared, 0);

        // Failed exam records attempt but awards 0 Lucci and does not promote license.
        let f1 = store
            .record_license_result(&dao.token, "0x05", false, 0, 1, 1050, 200, None)
            .expect("record fail");
        assert!(!f1.passed);
        assert!(!f1.first_clear);
        assert!(!f1.license_promoted);
        assert_eq!(f1.lucci_delta, 0);
        assert_eq!(f1.profile.license_level, 0);

        // Passing 0x05 promotes license 0 -> 1 (Novice) and awards full reward.
        let p1 = store
            .record_license_result(&dao.token, "0x05", true, 54_200, 1, 1050, 200, Some(2))
            .expect("record pass");
        assert!(p1.first_clear);
        assert!(p1.license_promoted);
        assert_eq!(p1.new_license_level, 1);
        assert_eq!(p1.lucci_delta, 1050);
        assert_eq!(p1.best_time_ms, Some(54_200));
        assert!(p1.is_new_best);
        assert_eq!(p1.reward_kart_granted, Some(2));
        assert!(p1.profile.owned_karts.contains(&2));
        assert_eq!(p1.profile.license_level, 1);
        assert_eq!(p1.profile.license_exams_cleared, 1);

        // Repeat faster pass is idempotent (small practice bonus, beats best_time_ms, no double promotion).
        let p2 = store
            .record_license_result(&dao.token, "0x05", true, 51_800, 1, 1050, 200, Some(2))
            .expect("record repeat");
        assert!(!p2.first_clear);
        assert!(!p2.license_promoted);
        assert!(p2.is_new_best);
        assert_eq!(p2.best_time_ms, Some(51_800));
        assert_eq!(p2.lucci_delta, 210);
        assert_eq!(p2.reward_kart_granted, None);

        // Story episode clear & chapter completion bonus!
        let s1 = store
            .record_story_result(&dao.token, 1, 1, 2, true, 72_500, 350, 75)
            .expect("story 1-1");
        assert!(s1.first_clear);
        assert!(!s1.chapter_newly_cleared);
        assert_eq!(s1.lucci_delta, 350);
        assert_eq!(s1.profile.story_steps_cleared, 1);

        let s2 = store
            .record_story_result(&dao.token, 1, 2, 2, true, 68_100, 400, 80)
            .expect("story 1-2");
        assert!(s2.first_clear);
        assert!(s2.chapter_newly_cleared);
        assert_eq!(s2.lucci_delta, 2_400, "chapter clear awards +2000 bonus Lucci");
        assert_eq!(s2.rp_delta, 380, "chapter clear awards +300 bonus RP");
        assert_eq!(s2.profile.story_steps_cleared, 2);

        // Passing PRO final exam 0x55 promotes license -> 7 (PRO) without clamping down to 6.
        let pro = store
            .record_license_result(&dao.token, "0x55", true, 148_500, 7, 4500, 800, None)
            .expect("record pro pass");
        assert!(pro.license_promoted);
        assert_eq!(pro.new_license_level, 7);
        assert_eq!(pro.profile.license_level, 7);
        let rt_pro = PlayerProfile::from_json(&pro.profile.to_json()).expect("pro roundtrip");
        assert_eq!(rt_pro.license_level, 7);

        // Profile JSON roundtrip preserves licenseLevel & campaign clear counts.
        let rt = PlayerProfile::from_json(&s2.profile.to_json()).expect("roundtrip");
        assert_eq!(rt.license_level, 1);
        assert_eq!(rt.license_exams_cleared, 1);
        assert_eq!(rt.story_steps_cleared, 2);
    }

    #[test]
    fn practice_starter_and_rare_cotton_srx9_pricing_and_legacy_migration() {
        // 1) Pricing: practice0 is free; Cotton SRX-9 (`114`/`cotton7`) is 50,000 Lucci regardless of folder spoof.
        assert_eq!(crate::kart_shop_price(0, "practice0"), 0);
        assert_eq!(crate::kart_shop_price(114, "cotton7"), 50_000);
        assert_eq!(crate::kart_shop_price(114, "burst1"), 50_000);
        assert_eq!(crate::kart_shop_price(999, "cotton7"), 50_000);
        assert_eq!(crate::kart_shop_price(221, "saber7"), 5_000);

        let store = SqliteStore::open_in_memory(false).expect("open mem db");
        let racer = store.login_or_register("Rookie", None).expect("register rookie");
        assert_eq!(racer.profile.equipped_kart_id, 0);
        assert_eq!(racer.profile.equipped_kart_folder, "practice0");
        assert_eq!(racer.profile.owned_karts, vec![0]);

        // Cannot buy Cotton SRX-9 with 49,999 Lucci.
        {
            let db = store.db.lock().unwrap();
            db.exec("UPDATE players SET lucci = 49999 WHERE username = 'Rookie';")
                .expect("set lucci 49999");
        }
        assert!(
            store
                .buy_item(&racer.token, "kart", "114", Some("cotton7"))
                .is_err()
        );

        // At 50,000 Lucci, buying Cotton SRX-9 succeeds and deducts 50,000 Lucci.
        {
            let db = store.db.lock().unwrap();
            db.exec("UPDATE players SET lucci = 50000 WHERE username = 'Rookie';")
                .expect("set lucci 50000");
        }
        let bought = store
            .buy_item(&racer.token, "kart", "114", Some("cotton7"))
            .expect("buy cotton7 at 50000");
        assert_eq!(bought.lucci, 0);
        assert!(bought.owns_kart(114));
        assert!(bought.owns_kart(0));
        assert_eq!(bought.equipped_kart_id, 114);
        assert_eq!(bought.equipped_kart_folder, "cotton7");

        // 2) Legacy DB migration switches free signup starter grants to `0/practice0`
        //    while preserving karts purchased after account creation (`acquired_at > created_at`).
        let mut db_path = std::env::temp_dir();
        db_path.push(format!(
            "kr_store_legacy_migration_{}_{}.sqlite3",
            std::process::id(),
            unix_now_secs()
        ));
        let _ = std::fs::remove_file(&db_path);
        {
            let raw = RawDb::open(&db_path.to_string_lossy()).expect("open legacy raw db");
            raw.exec(
                "CREATE TABLE players (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     username TEXT NOT NULL UNIQUE COLLATE NOCASE,
                     pass_hash TEXT,
                     lucci INTEGER NOT NULL DEFAULT 0,
                     rp INTEGER NOT NULL DEFAULT 0,
                     equipped_kart_id INTEGER NOT NULL DEFAULT 114,
                     equipped_kart_folder TEXT NOT NULL DEFAULT 'cotton7',
                     equipped_char TEXT NOT NULL DEFAULT 'dao',
                     license_level INTEGER NOT NULL DEFAULT 0,
                     created_at INTEGER NOT NULL,
                     last_seen_at INTEGER NOT NULL
                 );
                 CREATE TABLE player_inventory (
                     player_id INTEGER NOT NULL,
                     item_kind TEXT NOT NULL,
                     item_key TEXT NOT NULL,
                     acquired_at INTEGER NOT NULL,
                     PRIMARY KEY (player_id, item_kind, item_key)
                 );
                 INSERT INTO players (id, username, pass_hash, lucci, rp, equipped_kart_id, equipped_kart_folder, equipped_char, license_level, created_at, last_seen_at)
                  VALUES (1, 'LegacyStarter', NULL, 500, 0, 114, 'cotton7', 'dao', 0, 1000, 1000),
                         (2, 'EarnedCotton',  NULL, 500, 0, 114, 'cotton7', 'dao', 0, 1000, 2000);
                 INSERT INTO player_inventory (player_id, item_kind, item_key, acquired_at)
                  VALUES (1, 'kart', '114', 1000),
                         (1, 'kart', '221', 1000),
                         (1, 'char', 'dao', 1000),
                         (2, 'kart', '114', 2000),
                         (2, 'kart', '221', 1000),
                         (2, 'char', 'dao', 1000);",
            )
            .expect("seed legacy db");
        }

        let migrated = SqliteStore::open(&db_path, false).expect("migrate legacy db");
        let p_legacy = migrated
            .login_or_register("LegacyStarter", None)
            .expect("login legacy")
            .profile;
        assert_eq!(p_legacy.equipped_kart_id, 0);
        assert_eq!(p_legacy.equipped_kart_folder, "practice0");
        assert!(p_legacy.owns_kart(0));
        assert!(!p_legacy.owns_kart(114));
        assert!(!p_legacy.owns_kart(221));

        let p_earned = migrated
            .login_or_register("EarnedCotton", None)
            .expect("login earned")
            .profile;
        assert_eq!(p_earned.equipped_kart_id, 114);
        assert_eq!(p_earned.equipped_kart_folder, "cotton7");
        assert!(p_earned.owns_kart(114));
        assert!(p_earned.owns_kart(0));
        assert!(!p_earned.owns_kart(221));
        drop(migrated);

        // Re-opening is idempotent.
        let reopened = SqliteStore::open(&db_path, false).expect("reopen migrated db");
        let p_legacy2 = reopened
            .login_or_register("LegacyStarter", None)
            .expect("relogin legacy")
            .profile;
        assert_eq!(p_legacy2.equipped_kart_id, 0);
        assert_eq!(p_legacy2.equipped_kart_folder, "practice0");
        drop(reopened);

        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_file(format!("{}-wal", db_path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", db_path.display()));
    }

    #[test]
    fn records_and_ghosts_are_strictly_isolated_per_speed_level() {
        let mut db_path = std::env::temp_dir();
        db_path.push(format!("kr_store_level_iso_{}.db", std::process::id()));
        let _ = std::fs::remove_file(&db_path);

        let store = SqliteStore::open(&db_path, true).expect("open store");
        let racer = store
            .login_or_register("LevelTester", None)
            .expect("register");

        let make_ghost = |speed: u8, ms: u32| -> Vec<u8> {
            GhostTrack {
                track_id: "village_R01".into(),
                speed_type: speed,
                kart_id: 114,
                kart_folder: "cotton7".into(),
                char_name: "dao".into(),
                rider_name: "LevelTester".into(),
                finish_time_ms: ms,
                samples: vec![GhostSample {
                    t_ms: 0,
                    pos: [1.0, 2.0, 3.0],
                    quat: [0.0, 0.0, 0.0, 1.0],
                    speed_kmh: 0.0,
                    steer: 0.0,
                    flags: GHOST_FLAG_GROUNDED,
                    lap: 1,
                    ..Default::default()
                }],
            }
            .encode_compressed()
            .expect("encode ghost")
        };

        // Submit L1 (`5`, plus alias `2` test) and L2 (`3`), leaving Rookie (`0`) empty!
        let l1 = store
            .submit_run(
                &racer.token,
                SubmitRunReq {
                    track_id: "village_R01".into(),
                    mode: "speed".into(),
                    speed_type: 5,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                    finish_time_ms: 78_500,
                    lap_splits_ms: vec![78_500],
                    rank: 1,
                    ghost_bytes: Some(make_ghost(5, 78_500)),
                },
            )
            .expect("submit L1");
        assert!(l1.is_pb);

        let l2 = store
            .submit_run(
                &racer.token,
                SubmitRunReq {
                    track_id: "village_R01".into(),
                    mode: "speed".into(),
                    speed_type: 3,
                    kart_id: 114,
                    kart_folder: "cotton7".into(),
                    char_name: "dao".into(),
                    finish_time_ms: 86_200,
                    lap_splits_ms: vec![86_200],
                    rank: 1,
                    ghost_bytes: Some(make_ghost(3, 86_200)),
                },
            )
            .expect("submit L2");
        assert!(l2.is_pb);

        // `best_for_track` must NEVER bleed L1/L2 into Rookie (`0`), and aliases (`2->5`, `4->3`) resolve cleanly!
        let prof = &l2.profile;
        assert_eq!(prof.best_for_track("village_R01", 5).unwrap().best_time_ms, 78_500);
        assert_eq!(prof.best_for_track("village_R01", 2).unwrap().best_time_ms, 78_500);
        assert_eq!(prof.best_for_track("village_R01", 3).unwrap().best_time_ms, 86_200);
        assert_eq!(prof.best_for_track("village_R01", 4).unwrap().best_time_ms, 86_200);
        assert!(
            prof.best_for_track("village_R01", 0).is_none(),
            "Rookie must have NO PB when only L1 & L2 were raced"
        );
        assert!(prof.best_for_track("village_R01", 1).is_none());

        // Leaderboards (including `recent_runs`) and ghosts are strictly isolated per level!
        let lb_l1 = store
            .track_leaderboard(Some(&racer.token), "village_R01", 5, 10)
            .expect("lb L1");
        let lb_l2 = store
            .track_leaderboard(Some(&racer.token), "village_R01", 3, 10)
            .expect("lb L2");
        let lb_s1 = store
            .track_leaderboard(Some(&racer.token), "village_R01", 0, 10)
            .expect("lb S1");
        assert_eq!(lb_l1.personal_best.as_ref().unwrap().best_time_ms, 78_500);
        assert_eq!(lb_l1.recent_runs.len(), 1);
        assert_eq!(lb_l1.recent_runs[0].speed_type, 5);
        assert_eq!(lb_l2.personal_best.as_ref().unwrap().best_time_ms, 86_200);
        assert_eq!(lb_l2.recent_runs.len(), 1);
        assert_eq!(lb_l2.recent_runs[0].speed_type, 3);
        assert!(lb_s1.personal_best.is_none());
        assert!(lb_s1.top_records.is_empty());
        assert!(lb_s1.recent_runs.is_empty());

        let (_, g_l1) = store
            .load_track_ghost(Some(&racer.token), "village_R01", 2, "pb")
            .expect("load L1 ghost")
            .expect("L1 ghost exists via alias 2");
        assert_eq!(GhostTrack::decode_compressed(&g_l1).unwrap().finish_time_ms, 78_500);
        let (_, g_l2) = store
            .load_track_ghost(Some(&racer.token), "village_R01", 4, "pb")
            .expect("load L2 ghost")
            .expect("L2 ghost exists via alias 4");
        assert_eq!(GhostTrack::decode_compressed(&g_l2).unwrap().finish_time_ms, 86_200);
        assert!(
            store
                .load_track_ghost(Some(&racer.token), "village_R01", 0, "pb")
                .expect("load S1 pb")
                .is_none()
        );
        assert!(
            store
                .load_track_ghost(Some(&racer.token), "village_R01", 0, "wr")
                .expect("load S1 wr")
                .is_none()
        );

        // Selecting a specific leaderboard entry via `run:<run_id>` must match track & level strictly!
        let l1_run_id = lb_l1.top_records[0].run_id;
        let l2_run_id = lb_l2.top_records[0].run_id;
        assert!(lb_l1.top_records[0].updated_at > 0);
        let (rid, blob_l1) = store
            .load_track_ghost(None, "village_R01", 5, &format!("run:{l1_run_id}"))
            .expect("run target L1")
            .expect("L1 run ghost exists");
        assert_eq!(rid, l1_run_id);
        assert_eq!(GhostTrack::decode_compressed(&blob_l1).unwrap().finish_time_ms, 78_500);
        // Querying the L1 run under L2 or Rookie must return None (strict level isolation!).
        assert!(
            store
                .load_track_ghost(None, "village_R01", 3, &format!("run:{l1_run_id}"))
                .expect("cross-level run query")
                .is_none()
        );
        let (rid2, blob_l2) = store
            .load_track_ghost(None, "village_R01", 3, &format!("run:{l2_run_id}"))
            .expect("run target L2")
            .expect("L2 run ghost exists");
        assert_eq!(rid2, l2_run_id);
        assert_eq!(GhostTrack::decode_compressed(&blob_l2).unwrap().finish_time_ms, 86_200);
        // Percent-encoded `run%3A<id>` also resolves cleanly, while unknown targets never fall back to WR.
        let (rid2_enc, blob_l2_enc) = store
            .load_track_ghost(None, "village_R01", 3, &format!("run%3A{l2_run_id}"))
            .expect("encoded run target L2")
            .expect("encoded L2 run ghost exists");
        assert_eq!(rid2_enc, l2_run_id);
        assert_eq!(GhostTrack::decode_compressed(&blob_l2_enc).unwrap().finish_time_ms, 86_200);
        assert!(
            store
                .load_track_ghost(None, "village_R01", 3, "invalid_target")
                .expect("invalid target")
                .is_none()
        );

        drop(store);
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_file(format!("{}-wal", db_path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", db_path.display()));
    }

    #[test]
    fn only_solo_runs_set_records_and_legacy_team_bests_are_replaced() {
        let path = std::env::temp_dir().join(format!("kr_solo_{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let store = SqliteStore::open(&path, false).unwrap();
        let player = store.login_or_register("solo", Some("pass1234")).unwrap();
        let submit = |mode: &str, finish_time_ms| {
            store.submit_run(&player.token, SubmitRunReq {
                track_id: "village_R01".into(),
                mode: mode.into(),
                speed_type: 3,
                kart_id: 23,
                kart_folder: "cottonE2".into(),
                char_name: "dao".into(),
                finish_time_ms,
                lap_splits_ms: vec![finish_time_ms],
                rank: 1,
                ghost_bytes: Some(vec![1, 2]),
            }).unwrap()
        };
        let solo = submit("speed", 120_000);
        assert!(solo.is_pb && solo.is_server_record);
        for mode in ["speedteam", "itemteam", "speed_team", "item_team", "", "unknown"] {
            let run = submit(mode, 90_000);
            assert!(!run.is_pb && !run.is_server_record);
            assert!(run.lucci_earned > 0);
        }
        let board = store.track_leaderboard(Some(&player.token), "village_R01", 3, 10).unwrap();
        assert_eq!(board.top_records[0].best_time_ms, 120_000);
        assert_eq!(board.recent_runs.len(), 7);
        assert_eq!(store.load_ghost_by_run_id(solo.run_id).unwrap(), Some(vec![1, 2]));

        // Simulate an old team PB followed by a slower solo run.
        store.db.lock().unwrap().exec(
            "UPDATE race_runs SET mode = 'speedteam' WHERE is_pb = 1;
             DELETE FROM schema_meta WHERE key = 'solo_records_v1';"
        ).unwrap();
        assert!(!submit("time_attack", 130_000).is_pb);
        drop(store);
        let store = SqliteStore::open(&path, false).unwrap();
        let board = store.track_leaderboard(Some(&player.token), "village_R01", 3, 10).unwrap();
        assert_eq!(board.top_records.len(), 1);
        assert_eq!(board.top_records[0].best_time_ms, 130_000);
        assert!(board.recent_runs[0].is_pb);
        assert!(board.recent_runs[1..].iter().all(|run| !run.is_pb));
        assert!(store.load_ghost_by_run_id(solo.run_id).unwrap().is_none());
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn village_r01_cleanup_migration_removes_corrupted_yo_twcc_once() {
        let mut db_path = std::env::temp_dir();
        db_path.push(format!(
            "kr_store_village_cleanup_{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_file(format!("{}-wal", db_path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", db_path.display()));

        let store = SqliteStore::open(&db_path, false).expect("open store");
        let yo = store
            .login_or_register("yo", Some("pass1234"))
            .expect("register yo");
        let twcc = store
            .login_or_register("twcc", Some("pass1234"))
            .expect("register twcc");
        let alice = store
            .login_or_register("alice", Some("pass1234"))
            .expect("register alice");

        // Insert corrupted pre-lap-fix runs (`yo` 81.9s, `twcc` 92.3s) plus legitimate runs.
        store
            .submit_run(
                &yo.token,
                SubmitRunReq {
                    track_id: "village_R01".into(),
                    mode: "speed_indi".into(),
                    speed_type: 3,
                    kart_id: 23,
                    kart_folder: "cottonE2".into(),
                    char_name: "dao".into(),
                    finish_time_ms: 81_983,
                    lap_splits_ms: vec![40_000, 81_983],
                    rank: 1,
                    ghost_bytes: None,
                },
            )
            .expect("submit yo bad");
        store
            .submit_run(
                &twcc.token,
                SubmitRunReq {
                    track_id: "village_R01".into(),
                    mode: "speed_indi".into(),
                    speed_type: 3,
                    kart_id: 23,
                    kart_folder: "cottonE2".into(),
                    char_name: "dao".into(),
                    finish_time_ms: 132_500,
                    lap_splits_ms: vec![44_000, 88_000, 132_500],
                    rank: 1,
                    ghost_bytes: None,
                },
            )
            .expect("submit twcc valid L2");
        store
            .submit_run(
                &twcc.token,
                SubmitRunReq {
                    track_id: "village_R01".into(),
                    mode: "speed_indi".into(),
                    speed_type: 3,
                    kart_id: 23,
                    kart_folder: "cottonE2".into(),
                    char_name: "dao".into(),
                    finish_time_ms: 92_358,
                    lap_splits_ms: vec![46_000, 92_358],
                    rank: 1,
                    ghost_bytes: None,
                },
            )
            .expect("submit twcc bad L2");
        store
            .submit_run(
                &twcc.token,
                SubmitRunReq {
                    track_id: "village_R01".into(),
                    mode: "speed_indi".into(),
                    speed_type: 0,
                    kart_id: 0,
                    kart_folder: "practice0".into(),
                    char_name: "dao".into(),
                    finish_time_ms: 141_640,
                    lap_splits_ms: vec![47_000, 94_000, 141_640],
                    rank: 1,
                    ghost_bytes: None,
                },
            )
            .expect("submit twcc valid rookie");
        store
            .submit_run(
                &alice.token,
                SubmitRunReq {
                    track_id: "village_R01".into(),
                    mode: "speed_indi".into(),
                    speed_type: 3,
                    kart_id: 23,
                    kart_folder: "cottonE2".into(),
                    char_name: "bazzi".into(),
                    finish_time_ms: 125_000,
                    lap_splits_ms: vec![41_000, 83_000, 125_000],
                    rank: 1,
                    ghost_bytes: None,
                },
            )
            .expect("submit alice valid L2");

        // Simulate an existing DB created before this migration existed.
        {
            let db = store.db.lock().unwrap();
            db.exec("DELETE FROM schema_meta WHERE key = 'cleanup_village_r01_yo_twcc_v1';")
                .expect("reset migration flag");
        }
        drop(store);

        // Re-opening runs the one-time cleanup migration.
        let store2 = SqliteStore::open(&db_path, false).expect("reopen store");
        let lb_l2 = store2
            .track_leaderboard(None, "village_R01", 3, 10)
            .expect("lb L2");
        assert_eq!(lb_l2.top_records.len(), 2);
        assert_eq!(lb_l2.top_records[0].username, "alice");
        assert_eq!(lb_l2.top_records[0].best_time_ms, 125_000);
        assert_eq!(lb_l2.top_records[1].username, "twcc");
        assert_eq!(lb_l2.top_records[1].best_time_ms, 132_500);
        let lb_s1 = store2
            .track_leaderboard(None, "village_R01", 0, 10)
            .expect("lb S1");
        assert_eq!(lb_s1.top_records.len(), 1);
        assert_eq!(lb_s1.top_records[0].username, "twcc");
        assert_eq!(lb_s1.top_records[0].best_time_ms, 141_640);

        // Future fast runs by `yo` are NOT touched on subsequent reopens (idempotent).
        store2
            .submit_run(
                &yo.token,
                SubmitRunReq {
                    track_id: "village_R01".into(),
                    mode: "speed_indi".into(),
                    speed_type: 3,
                    kart_id: 23,
                    kart_folder: "cottonE2".into(),
                    char_name: "dao".into(),
                    finish_time_ms: 112_000,
                    lap_splits_ms: vec![37_000, 74_000, 112_000],
                    rank: 1,
                    ghost_bytes: None,
                },
            )
            .expect("submit yo future run");
        drop(store2);

        let store3 = SqliteStore::open(&db_path, false).expect("reopen store 3");
        let lb_l2_after = store3
            .track_leaderboard(None, "village_R01", 3, 10)
            .expect("lb L2 after");
        assert_eq!(lb_l2_after.top_records.len(), 3);
        assert_eq!(lb_l2_after.top_records[0].username, "yo");
        assert_eq!(lb_l2_after.top_records[0].best_time_ms, 112_000);

        drop(store3);
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_file(format!("{}-wal", db_path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", db_path.display()));
    }

    #[test]
    fn unicode_nicknames_are_accepted_and_counted_by_characters() {
        let store = SqliteStore::open_in_memory(false).expect("open sqlite");
        for name in ["小明", "홍길동", "さくら", "カタカナ", "Ünïcode", "佐藤太郎"] {
            let out = store
                .login_or_register(name, None)
                .unwrap_or_else(|e| panic!("register {name}: {e}"));
            assert_eq!(out.profile.username, name, "nickname roundtrip");
            assert!(out.is_new_account);
            let again = store.login_or_register(name, None).expect("re-login unicode name");
            assert!(!again.is_new_account);
        }
        // 16 CJK characters fit (counted in chars, not UTF-8 bytes); 17 are truncated.
        let sixteen = "一二三四五六七八九十一二三四五六";
        assert_eq!(sixteen.chars().count(), 16);
        let out = store.login_or_register(sixteen, None).expect("16 cjk");
        assert_eq!(out.profile.username, sixteen);
        let seventeen = "一二三四五六七八九十一二三四五六七";
        let out = store.login_or_register(seventeen, None).expect("17 cjk truncated");
        assert_eq!(out.profile.username, sixteen);

        // single char rejected; emoji are not letters/digits -> rejected.
        assert!(store.login_or_register("明", None).is_err());
        assert!(store.login_or_register("😀😀", None).is_err());
    }
}

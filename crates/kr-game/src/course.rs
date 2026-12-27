//! Track course graph (`GoCourse`), checkpoint portal crossing (`0x779bd0`, `0x779f50`,
//! `0x77a530`, `0x77a830`), wrong-way detection, black-plane reset triggers, and `track.xml` metadata.

use std::collections::{HashMap, HashSet, VecDeque};

use glam::{Mat3, Mat4, Vec3};
use kr_physics::collision::mat3_from_row_major;
use kr_physics::{RailSample, RailSplineSampler};
use kr_rho::reobject::{ReNode, ReObject, ReObjectKind, ReXmlNode, ToRoadSection};
use kr_rho::{BinXmlNode, Vfs};

/// Track entry parsed from `track/common/track.xml` (plus display title from `trackLocale@cn.xml`).
#[derive(Debug, Clone)]
pub struct TrackMeta {
    pub id: String,
    pub folder: String,
    pub display_name: String,
    pub game_type: String,
    pub laps: i32,
    pub difficulty: u32,
    pub lucci: u32,
    /// Additional texture theme packs referenced by `texTheme='a|b'` in modern PopKart `track.xml`.
    pub tex_themes: Vec<String>,
    /// Optional explicit BGM theme subfolder (`bgmTheme='mabi_2'` / `'maple_2'`).
    pub bgm_theme: Option<String>,
    /// Official `trackLocale@cn.xml` `choosable` attribute (defaults to `true`; Running-Man event
    /// clones such as `[奔跑车手]*` mark `choosable='false'`).
    pub choosable: bool,
}

/// Catalog of shipped tracks parsed from `track/common/track.xml` & `trackLocale@cn.xml`.
#[derive(Default)]
pub struct TrackCatalog {
    by_id: HashMap<String, TrackMeta>,
    by_lower: HashMap<String, String>,
}

/// Event/Running-Man tracks officially marked `choosable='false'` in PopKart CN `trackLocale@cn.xml`
/// (kept listed here because the merged P3587 XML strips non-`name` attributes).
const NON_CHOOSABLE_TRACK_IDS: [&str; 6] = [
    "china_i08",
    "desert_i09",
    "factory_i08",
    "village_i12",
    "world_i04",
    "pirate_i05",
];

fn track_picker_sort_key(id: &str, game_type: &str) -> (String, u8, u32, String, String) {
    let low = id.to_ascii_lowercase();
    let (theme, suf) = low.split_once('_').unwrap_or((&low, ""));
    let letter_len = suf
        .bytes()
        .take_while(|b| b.is_ascii_alphabetic())
        .count();
    let letter = &suf[..letter_len];
    let rest = &suf[letter_len..];
    let digit_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    let mut num = rest[..digit_len].parse::<u32>().unwrap_or(999);
    let mut tail = rest[digit_len..].to_string();

    let is_item = game_type.eq_ignore_ascii_case("item");
    let grp = if !is_item {
        if low == "village_i02" {
            // Classic `城镇手指` (`village_I02`, speed) sits naturally right after `village_R01`
            // (`城镇高速公路`) and before `village_R02` (`城镇手指2`).
            num = 1;
            tail = "b".to_string();
            0
        } else if letter == "r" {
            0
        } else if letter == "i" {
            1
        } else {
            2
        }
    } else if letter == "i" {
        0
    } else if letter == "c" {
        1
    } else {
        2
    };

    (theme.to_string(), grp, num, tail, low)
}

impl TrackCatalog {
    pub fn load(vfs: &Vfs) -> Self {
        let mut names = HashMap::new();
        let mut choosable_map = HashMap::new();
        if let Ok(bytes) = vfs.read("track/common/trackLocale@cn.xml") {
            let txt = decode_xml_text(&bytes);
            for line in txt.lines() {
                if let Some(id) = extract_xml_attr(line, "id") {
                    if let Some(name) = extract_xml_attr(line, "name") {
                        names.insert(id.to_string(), name.trim().to_string());
                    }
                    if let Some(chs) = extract_xml_attr(line, "choosable") {
                        choosable_map.insert(
                            id.to_ascii_lowercase(),
                            !chs.eq_ignore_ascii_case("false") && chs != "0",
                        );
                    }
                }
            }
        }
        let mut by_id = HashMap::new();
        let mut by_lower = HashMap::new();
        if let Ok(bytes) = vfs.read("track/common/track.xml") {
            let txt = decode_xml_text(&bytes);
            for line in txt.lines() {
                let Some(id) = extract_xml_attr(line, "id") else {
                    continue;
                };
                if !line.contains("<track ") {
                    continue;
                }
                let folder = extract_xml_attr(line, "folder").unwrap_or(id).to_string();
                let game_type = extract_xml_attr(line, "gameType")
                    .unwrap_or("speed")
                    .to_string();
                let laps = extract_xml_attr(line, "laps")
                    .and_then(|s| s.trim().parse::<i32>().ok())
                    .unwrap_or(3)
                    .max(1);
                let difficulty = extract_xml_attr(line, "difficulty")
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .unwrap_or(2);
                let lucci = extract_xml_attr(line, "lucci")
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .unwrap_or(100);
                let tex_themes: Vec<String> = extract_xml_attr(line, "texTheme")
                    .map(|raw| {
                        raw.split('|')
                            .map(|s| s.trim().to_ascii_lowercase())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let bgm_theme = extract_xml_attr(line, "bgmTheme")
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty());
                let display_name = names
                    .get(id)
                    .cloned()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| id.to_string());
                let id_low = id.to_ascii_lowercase();
                let choosable = choosable_map.get(&id_low).copied().unwrap_or(true);
                by_lower.insert(id_low, id.to_string());
                by_id.insert(
                    id.to_string(),
                    TrackMeta {
                        id: id.to_string(),
                        folder,
                        display_name,
                        game_type,
                        laps,
                        difficulty,
                        lucci,
                        tex_themes,
                        bgm_theme,
                        choosable,
                    },
                );
            }
        }
        Self { by_id, by_lower }
    }

    /// Case-insensitive lookup (`ice_R01` or `ICE_R01`).
    pub fn get(&self, id: &str) -> Option<&TrackMeta> {
        self.by_id.get(id).or_else(|| {
            self.by_lower
                .get(&id.to_ascii_lowercase())
                .and_then(|canon| self.by_id.get(canon))
        })
    }

    /// Returns true when the track's `.1s` geometry (`track.1s` / `track_cn.1s`) is mounted in `vfs`.
    pub fn has_track_assets(&self, vfs: &Vfs, id: &str) -> bool {
        let folder = self.get(id).map(|m| m.folder.as_str()).unwrap_or(id);
        vfs.contains(&format!("track/{folder}/track.1s"))
            || vfs.contains(&format!("track/{folder}/track_cn.1s"))
    }

    /// Returns true when `id` either has mounted `.1s` assets OR a matching `track_<folder>.rho`/`.krp`
    /// archive listed in `aaa.pk` / `extra.pk` (so progressive WebAssembly builds can list tracks before fetch).
    pub fn has_track_pack_in_manifest(&self, vfs: &Vfs, id: &str) -> bool {
        if self.has_track_assets(vfs, id) {
            return true;
        }
        let folder = self.get(id).map(|m| m.folder.as_str()).unwrap_or(id);
        let expected_rho = format!("track_{folder}.rho");
        let expected_krp = format!("track_{folder}.krp");
        let expected_prefix = format!("KartRider/track/{folder}");
        vfs.manifest().archives.iter().any(|a| {
            a.file_name.eq_ignore_ascii_case(&expected_rho)
                || a.file_name.eq_ignore_ascii_case(&expected_krp)
                || a.vfs_prefix.eq_ignore_ascii_case(&expected_prefix)
        })
    }

    /// Returns true when `id` is a legitimate Speed or Item racing circuit for the Room Track Picker.
    /// Excludes non-race arenas (`flag`/`bigBonus`/`bigTrack`/`death`), `deadRacing` (`_A*`) clones,
    /// Running-Man event clones (`choosable='false'` / `[奔跑车手]*`), License tracks (`_L*`), and
    /// Story/Scenario-only duplicates (`_S*`, except the unblocked unique `mine_S02`).
    pub fn is_selectable_in_picker(&self, id: &str) -> bool {
        let Some(m) = self.get(id) else {
            return false;
        };
        if !m.game_type.eq_ignore_ascii_case("speed") && !m.game_type.eq_ignore_ascii_case("item") {
            return false;
        }
        if !m.choosable {
            return false;
        }
        let low = m.id.to_ascii_lowercase();
        if NON_CHOOSABLE_TRACK_IDS.contains(&low.as_str()) {
            return false;
        }
        if m.display_name.starts_with("[奔跑车手]") {
            return false;
        }
        if let Some((_, suf)) = low.split_once('_') {
            if suf.starts_with('s') && low != "mine_s02" {
                return false;
            }
            if suf.starts_with('l') {
                return false;
            }
        }
        true
    }

    /// Returns the deduplicated, naturally ordered list of playable Room Track Picker track IDs.
    ///
    /// Deduplication is scoped by `(folder, game_type)` so classic mode-distinct tracks sharing a
    /// geometry pack (`desert_R05` 5-lap Speed vs `desert_I02` 3-lap Item) are both preserved, while
    /// excluding `deadRacing` (`village_A07`) ensures `village_R07` (`城镇 命运之桥`) is never hidden.
    pub fn picker_track_ids(&self, vfs: Option<&Vfs>, manifest_only: bool) -> Vec<String> {
        let has_track = |id: &str| {
            vfs.is_none_or(|v| {
                if manifest_only {
                    self.has_track_pack_in_manifest(v, id)
                } else {
                    self.has_track_assets(v, id)
                }
            })
        };
        let mut seen: HashSet<(String, String)> = HashSet::new();
        let mut out: Vec<String> = Vec::new();
        // Flagship #1 tracks pinned to the top of `ALL` (each is also the natural #1 of its own theme & mode).
        for id in [
            "village_R01",
            "village_I01",
            "northeu_R01",
            "castle_I01",
            "castle_R01",
            "forest_R02",
            "ice_R01",
            "desert_R01",
            "china_R01",
            "tomb_R01",
        ] {
            if let Some(meta) = self.get(id) {
                let key = (
                    meta.folder.to_ascii_lowercase(),
                    meta.game_type.to_ascii_lowercase(),
                );
                if self.is_selectable_in_picker(id) && has_track(id) && seen.insert(key) {
                    out.push(meta.id.clone());
                }
            }
        }
        // Prefer canonical IDs (`id == folder`) over aliases within the same `(folder, game_type)`.
        let mut remaining: Vec<(&TrackMeta, bool)> = self
            .all_ids()
            .into_iter()
            .filter_map(|id| self.get(id))
            .filter(|m| self.is_selectable_in_picker(&m.id) && has_track(&m.id))
            .map(|m| (m, m.folder.eq_ignore_ascii_case(&m.id)))
            .collect();
        remaining.sort_by(|a, b| {
            b.1.cmp(&a.1).then_with(|| {
                track_picker_sort_key(&a.0.id, &a.0.game_type)
                    .cmp(&track_picker_sort_key(&b.0.id, &b.0.game_type))
            })
        });
        let mut rest: Vec<&TrackMeta> = Vec::new();
        for (meta, _) in remaining {
            let key = (
                meta.folder.to_ascii_lowercase(),
                meta.game_type.to_ascii_lowercase(),
            );
            if seen.insert(key) {
                rest.push(meta);
            }
        }
        // Sort the remaining pool in clean theme + natural numeric order (`R01, R02, R03, R04, ...`).
        rest.sort_by(|a, b| {
            track_picker_sort_key(&a.id, &a.game_type)
                .cmp(&track_picker_sort_key(&b.id, &b.game_type))
        });
        out.extend(rest.into_iter().map(|m| m.id.clone()));
        out
    }

    pub fn all_ids(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = self.by_id.keys().map(String::as_str).collect();
        ids.sort_unstable();
        ids
    }
}

pub fn decode_xml_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xff, 0xfe]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else if bytes.starts_with(b"\xef\xbb\xbf") {
        String::from_utf8_lossy(&bytes[3..]).into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

pub fn extract_xml_attr<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    for quote in ['\'', '"'] {
        let needle = format!("{key}={quote}");
        if let Some(pos) = line.find(&needle) {
            let rest = &line[pos + needle.len()..];
            if let Some(end) = rest.find(quote) {
                return Some(&rest[..end]);
            }
        }
    }
    None
}

/// A single course section built from a `ToRoadSection` (`tris1` entry portal + `vecs2` centerline).
#[derive(Debug, Clone)]
pub struct CourseSection {
    pub id: usize,
    pub road_name: String,
    pub raw_index: usize,
    pub reversed: bool,
    pub name: String,
    /// Native `ToRoadSection.name2` (`[section + 0x30]` in `GoCourse`), e.g. `"rail"`, `"norain"`, `"warpnext"`.
    pub zone_tag: String,
    pub portal_tris: Vec<[Vec3; 3]>,
    pub portal_normal: Vec3,
    pub portal_center: Vec3,
    pub waypoints: Vec<Vec3>,
    pub wp_dirs: Vec<Vec3>,
    pub wp_ups: Vec<Vec3>,
    pub length: f32,
    pub cumulative_dist: f32,
    /// Shortest remaining road distance from this section's entry to the lap finish line
    /// (excluding wrap edges). Used for monotonic fork/shortcut ranking via `rank_progress_at`.
    pub dist_to_finish: f32,
    pub nexts: Vec<usize>,
    pub prevs: Vec<usize>,
    pub finish_targets: Vec<usize>,
    /// True when `<road ... final="<this_section_name>"/>` marks this section's entry portal
    /// as the final-lap finish line (`GoCourse` portal flag `[portal + 0x58] = 1`).
    pub is_final_portal: bool,
    pub boost_ai_duration_ms: Option<u32>,
}

impl CourseSection {
    /// Returns true when `ToRoadSection.name2` marks this section as a high-speed transport rail
    /// (`"rail"`, `"rail, norain"`, or Nexon's `"raiil"` typo).
    #[inline]
    pub fn is_rail(&self) -> bool {
        if self.zone_tag.is_empty() {
            return false;
        }
        self.zone_tag.split(',').any(|tok| {
            let t = tok.trim();
            t.eq_ignore_ascii_case("rail") || t.eq_ignore_ascii_case("raiil")
        })
    }

    /// Returns true when `ToRoadSection.name2` marks this section as a warp / ski-lift portal
    /// (`"warpnext"`, `GameStage::onCourseEvent` `0x82e4f0`).
    #[inline]
    pub fn is_warpnext(&self) -> bool {
        if self.zone_tag.is_empty() {
            return false;
        }
        self.zone_tag
            .split(',')
            .any(|tok| tok.trim().eq_ignore_ascii_case("warpnext"))
    }
}

/// Native `<warp .../>` config parsed from `track/<id>/track.bml` or `track/<id>/track.xml`.
/// When absent (e.g. `ice_R01` 冰山滑雪场), defaults to classic Ski-Lift / Cable-Car mode (`is_fairy = false`).
#[derive(Debug, Clone, Copy)]
pub struct WarpConfig {
    /// `false` = classic 4.0 s ski-lift cutscene (`warpMode = 0`, `ice_R01`),
    /// `true` = instant velocity-preserving fairy portal (`warpMode = 5`, `fairy_R01`, `tomb_I05`, etc.).
    pub is_fairy: bool,
    pub out_time_ms: u32,
    pub out_fov_adjust: bool,
    pub out_fov_base: f32,
}

impl Default for WarpConfig {
    fn default() -> Self {
        Self {
            is_fairy: false,
            out_time_ms: 1300,
            out_fov_adjust: false,
            out_fov_base: 1000.0,
        }
    }
}

/// Static cutscene camera extracted from `ReCamera "warpnextcamera_cam"` inside `track.1s`
/// (`0x83a54a..0x83a61d`, `0x9b247c`).
#[derive(Debug, Clone, Copy)]
pub struct WarpCameraRig {
    pub eye: Vec3,
    pub look_dir: Vec3,
    pub up: Vec3,
    pub fov_deg: f32,
}

/// Out-of-track reset trigger triangle (`ToRoadSection::tris2`, `GoCourse + 0xdc` `0x778d92`).
#[derive(Debug, Clone, Copy)]
pub struct OutOfTrackTri {
    pub verts: [Vec3; 3],
    pub aabb_min: Vec3,
    pub aabb_max: Vec3,
}

/// Respawn black-plane quad (`ToBlackPlane`).
#[derive(Debug, Clone)]
pub struct BlackPlane {
    pub name: String,
    pub tris: [[Vec3; 3]; 2],
}

/// Exact decompiled wrong-way constants from `GoCourse::update` (`0x777e19..0x778086`) and
/// `Stage::update` (`0x4cdc38..0x4cdca6`, `0x5485f7..0x548665`, `0x61fbb9..0x61fc27`, `0x8046ad..0x80471b`).
///
/// - `WRONG_WAY_DOT_THRESHOLD` (`[0x9b0ff8]`): `cos(120°) = -0.5`; both heading AND velocity direction
///   must point more than 120° away from EVERY `(prev_sec, next_sec)` section chord.
/// - `WRONG_WAY_MIN_SPEED_SQ` (`[0x9a26d4]`): `5.0` m²/s² (`|vel| >= sqrt(5.0) ≈ 2.236 m/s ≈ 8.05 km/h`);
///   stationary or slow-turning karts never accumulate wrong-way time.
/// - `WRONG_WAY_CONFIRM_MS` (`0x777fc2` = `0x3e8`): `1000 ms` of continuous raw wrong-way motion before
///   the HUD sign & warning chime activate.
/// - `WRONG_WAY_HYSTERESIS_MS` (`0x777ffe` = `0x1388`): `5000 ms` anti-wiggle memory window; re-entering
///   confirmed wrong-way within 5 s backdates `wrong_way_time_ms` by the prior confirmed duration.
/// - `WRONG_WAY_PLAYER_RESET_MS` (`0x4cdc90` = `0x1388`): `5000 ms` of confirmed wrong-way driving
///   (6.0 s total continuous backward driving) before triggering auto-reset (`0x83a2c0`).
pub const WRONG_WAY_DOT_THRESHOLD: f32 = -0.5;
pub const WRONG_WAY_MIN_SPEED_SQ: f32 = 5.0;
pub const WRONG_WAY_CONFIRM_MS: u32 = 1000;
pub const WRONG_WAY_HYSTERESIS_MS: u32 = 5000;
pub const WRONG_WAY_PLAYER_RESET_MS: u32 = 5000;

/// Complete `GoCourse` track representation for lap counting, progress ranking, and AI splines.
#[derive(Debug, Clone)]
pub struct CourseGraph {
    pub sections: Vec<CourseSection>,
    pub start_section: usize,
    pub primary_loop_length: f32,
    /// Shortest road distance from `start_section` entry to the lap finish line.
    pub finish_loop_length: f32,
    pub total_laps: i32,
    /// `ToBlackPlane` occlusion-culling walls from `track.1s` (fed exclusively into `ReScene+0x27c`
    /// in `KartRider.exe` at `0x5bc355`/`0x5c4df0` for camera visibility culling; NEVER respawn triggers).
    pub black_planes: Vec<BlackPlane>,
    /// Floor-level sample points `(cx, cy, min_z)` of all auxiliary `ToRoad` sections in `track.1s`
    /// not listed in `<course>` XML (e.g. `ice_R01`'s 3-way ice tunnels `RoadObj02/04/08/10/11`),
    /// so off-track auto-recovery never falsely respawns karts driving inside valid tunnels/shortcuts.
    pub aux_road_points: Vec<Vec3>,
    /// Named `ToDummy` anchor positions (`target0..target4`, `iron`, `target_brodi`, `portal0`, etc.)
    /// parsed from `track.1s`, used by License Exam target/flag drills and Story triggers.
    pub dummy_targets: Vec<(String, Vec3)>,
    /// Authentic `ToDummy` world rotation matrices (`mat3_from_row_major(rot_3x3)`, matching
    /// `ChallengeItemStage::spawnTarget` `0x739aa7`) paired with `dummy_targets`.
    pub dummy_target_rots: Vec<(String, Mat3)>,
    /// Native `<warp .../>` config (`ice_R01` ski-lift mode vs `<warp inType='fairy'/>` instant portal).
    pub warp_config: WarpConfig,
    /// Native `ReCamera "warpnextcamera_cam"` scenic camera rig for `warpnext` cutscenes (`ice_R01`).
    pub warp_camera: Option<WarpCameraRig>,
    /// Authentic `ToRoadSection::tris2` out-of-track reset trigger triangles (`GoCourse + 0xdc`, `0x778d92`).
    pub out_of_track_tris: Vec<OutOfTrackTri>,
    /// Precomputed C1-smooth, gap-bridged centerline path for organic, teleport-free AI driving.
    pub ai_path: AiPath,
}

/// A single uniformly-spaced sample along the gap-bridged AI racing centerline.
#[derive(Debug, Clone)]
pub struct AiPathSample {
    pub pos: Vec3,
    pub tangent: Vec3,
    pub cum_s: f32,
    pub section_id: usize,
    pub section_progress: f32,
    pub boost_ai_duration_ms: Option<u32>,
    /// True ONLY when this sample ends at a genuine cross-map/vertical warp portal (e.g. `ice_R01` ski-lift).
    pub is_warp_next: bool,
}

/// Evaluated point on [`AiPath`].
#[derive(Debug, Clone, Copy)]
pub struct AiPathEval {
    pub pos: Vec3,
    pub tangent: Vec3,
    pub section_id: usize,
    pub section_progress: f32,
    pub boost_ai_duration_ms: Option<u32>,
    pub is_warp_next: bool,
}

/// Gap-bridged, overshoot-trimmed, corner-smoothed continuous centerline path for AI karts.
#[derive(Debug, Clone, Default)]
pub struct AiPath {
    pub samples: Vec<AiPathSample>,
    pub total_length: f32,
    pub is_closed_loop: bool,
}

impl AiPath {
    /// Sample point, smooth tangent, and course-section mapping at arc-length `s` along the path.
    pub fn sample_at(&self, s: f32) -> AiPathEval {
        if self.samples.is_empty() {
            return AiPathEval {
                pos: Vec3::ZERO,
                tangent: Vec3::Y,
                section_id: 0,
                section_progress: 0.0,
                boost_ai_duration_ms: None,
                is_warp_next: false,
            };
        }
        if self.samples.len() == 1 || self.total_length <= 1e-4 {
            let a = &self.samples[0];
            return AiPathEval {
                pos: a.pos,
                tangent: a.tangent,
                section_id: a.section_id,
                section_progress: a.section_progress,
                boost_ai_duration_ms: a.boost_ai_duration_ms,
                is_warp_next: a.is_warp_next,
            };
        }
        let s_norm = if self.is_closed_loop {
            s.rem_euclid(self.total_length)
        } else {
            s.clamp(0.0, self.total_length)
        };
        // Binary search last sample with `cum_s <= s_norm`.
        let idx = self
            .samples
            .partition_point(|p| p.cum_s <= s_norm)
            .saturating_sub(1)
            .min(self.samples.len() - 1);
        let a = &self.samples[idx];
        let next_idx = if idx + 1 < self.samples.len() {
            idx + 1
        } else if self.is_closed_loop {
            0
        } else {
            return AiPathEval {
                pos: a.pos,
                tangent: a.tangent,
                section_id: a.section_id,
                section_progress: a.section_progress,
                boost_ai_duration_ms: a.boost_ai_duration_ms,
                is_warp_next: false,
            };
        };
        let b = &self.samples[next_idx];
        if a.is_warp_next {
            return AiPathEval {
                pos: a.pos,
                tangent: a.tangent,
                section_id: a.section_id,
                section_progress: a.section_progress,
                boost_ai_duration_ms: a.boost_ai_duration_ms,
                is_warp_next: true,
            };
        }
        let seg_len = if next_idx == 0 {
            (self.total_length - a.cum_s).max(1e-4)
        } else {
            (b.cum_s - a.cum_s).max(1e-4)
        };
        let t = ((s_norm - a.cum_s) / seg_len).clamp(0.0, 1.0);
        let pos = a.pos.lerp(b.pos, t);
        let tangent = a.tangent.lerp(b.tangent, t).normalize_or(a.tangent);
        let (section_id, section_progress, boost_ai_duration_ms) = if t < 0.5 {
            (a.section_id, a.section_progress, a.boost_ai_duration_ms)
        } else {
            (b.section_id, b.section_progress, b.boost_ai_duration_ms)
        };
        AiPathEval {
            pos,
            tangent,
            section_id,
            section_progress,
            boost_ai_duration_ms,
            is_warp_next: false,
        }
    }

    /// Find the closest arc-length `s` near `hint_s` within `[hint_s - back_m, hint_s + ahead_m]`,
    /// staying strictly on the local branch/deck (never jumping across overlapping figure-8 decks).
    pub fn project_near(&self, pos: Vec3, hint_s: f32, back_m: f32, ahead_m: f32) -> f32 {
        if self.samples.len() < 2 || self.total_length <= 1e-4 {
            return 0.0;
        }
        let step_m = 2.0f32;
        let lo = -back_m.max(0.0);
        let hi = ahead_m.max(0.0);
        let mut best_offset = 0.0f32;
        let mut best_d2 = f32::INFINITY;
        let mut off = lo;
        while off <= hi + 0.01 {
            let s = hint_s + off;
            let ev = self.sample_at(s);
            let dz = pos.z - ev.pos.z;
            // Penalize large Z differences so figure-8 overpasses never steal projection.
            let d2 = (pos.x - ev.pos.x).powi(2) + (pos.y - ev.pos.y).powi(2) + (dz * 3.0).powi(2);
            if d2 < best_d2 {
                best_d2 = d2;
                best_offset = off;
            }
            off += step_m;
        }
        // Fine refinement (+/- 2m in 0.4m steps)
        let ref_lo = (best_offset - step_m).max(lo);
        let ref_hi = (best_offset + step_m).min(hi);
        let mut off2 = ref_lo;
        while off2 <= ref_hi + 0.001 {
            let s = hint_s + off2;
            let ev = self.sample_at(s);
            let dz = pos.z - ev.pos.z;
            let d2 = (pos.x - ev.pos.x).powi(2) + (pos.y - ev.pos.y).powi(2) + (dz * 3.0).powi(2);
            if d2 < best_d2 {
                best_d2 = d2;
                best_offset = off2;
            }
            off2 += 0.4;
        }
        let raw = hint_s + best_offset;
        if self.is_closed_loop {
            raw.rem_euclid(self.total_length)
        } else {
            raw.clamp(0.0, self.total_length)
        }
    }
}

impl CourseGraph {
    /// Build a `CourseGraph` from a parsed `track.1s` root object and lap count (`track.xml`).
    pub fn from_track(root: &ReObject, total_laps: i32) -> Result<Self, String> {
        let ReObjectKind::TrackContainer { scene, objects, .. } = &root.kind else {
            return Err("track root is not a TrackContainer".into());
        };

        let warp_camera = find_warpnext_camera(scene, Mat4::IDENTITY);
        let mut roads: HashMap<String, (u8, Vec<ToRoadSection>)> = HashMap::new();
        let mut course_xml: Option<&ReXmlNode> = None;
        let mut black_planes = Vec::new();
        let mut dummy_targets = Vec::new();
        let mut dummy_target_rots = Vec::new();
        let mut out_of_track_tris = Vec::new();

        for obj in objects {
            match &obj.kind {
                ReObjectKind::ToRoad {
                    name,
                    flag,
                    sections,
                    ..
                } => {
                    // Collect native `ToRoadSection::tris2` out-of-track reset triggers (`0x778d92`).
                    for rs in sections {
                        for tri in &rs.tris2 {
                            if let (Some(&a), Some(&b), Some(&c)) = (
                                rs.vertices.get(tri[0] as usize),
                                rs.vertices.get(tri[1] as usize),
                                rs.vertices.get(tri[2] as usize),
                            ) {
                                let va = Vec3::from_array(a);
                                let vb = Vec3::from_array(b);
                                let vc = Vec3::from_array(c);
                                let aabb_min = va.min(vb).min(vc);
                                let aabb_max = va.max(vb).max(vc);
                                out_of_track_tris.push(OutOfTrackTri {
                                    verts: [va, vb, vc],
                                    aabb_min,
                                    aabb_max,
                                });
                            }
                        }
                    }
                    // Preserve the populated road if a track has an empty duplicate `ToRoad` with the same name.
                    let replace = roads
                        .get(name)
                        .map(|(_, existing)| sections.len() > existing.len())
                        .unwrap_or(true);
                    if replace {
                        roads.insert(name.clone(), (*flag, sections.clone()));
                    }
                }
                ReObjectKind::TrackObject {
                    extra_xml: Some(xml),
                    ..
                } => {
                    if course_xml.is_none() {
                        course_xml = find_rexml(xml, "course");
                    }
                }
                ReObjectKind::ToBlackPlane { name, verts, .. } => {
                    if verts.len() >= 4 {
                        let p0 = Vec3::from_array(verts[0]);
                        let p1 = Vec3::from_array(verts[1]);
                        let p2 = Vec3::from_array(verts[2]);
                        let p3 = Vec3::from_array(verts[3]);
                        black_planes.push(BlackPlane {
                            name: name.clone(),
                            tris: [[p0, p1, p2], [p0, p2, p3]],
                        });
                    }
                }
                ReObjectKind::ToDummy {
                    name,
                    rot_3x3,
                    trans,
                    ..
                } => {
                    if !name.is_empty() {
                        dummy_targets.push((name.clone(), Vec3::from_array(*trans)));
                        dummy_target_rots.push((name.clone(), mat3_from_row_major(rot_3x3)));
                    }
                }
                _ => {}
            }
        }

        let mut sections: Vec<CourseSection> = Vec::new();
        let (top_entries, top_exits) = if let Some(cnode) = course_xml {
            build_course_node(cnode, &roads, &mut sections)
        } else {
            (Vec::new(), Vec::new())
        };

        let (top_entries, top_exits) = if sections.is_empty() {
            // Fallback when a track has no `<course>` XML: pick largest ToRoad with sections.
            if let Some((rname, (_, secs))) = roads.iter().max_by_key(|(_, (_, v))| v.len()) {
                let mut ids = Vec::with_capacity(secs.len());
                for (idx, sec) in secs.iter().enumerate() {
                    let id = sections.len();
                    sections.push(build_section(id, rname, idx, sec, false, false));
                    ids.push(id);
                }
                for w in ids.windows(2) {
                    add_edge(&mut sections, w[0], w[1], false);
                }
                if let (Some(&first), Some(&last)) = (ids.first(), ids.last()) {
                    (vec![first], vec![last])
                } else {
                    (Vec::new(), Vec::new())
                }
            } else {
                (Vec::new(), Vec::new())
            }
        } else {
            (top_entries, top_exits)
        };

        if sections.is_empty() {
            return Err("course has zero sections".into());
        }

        // Connect the last section(s) of `<course>` back to the starting section(s) as wrap edges.
        for &last_id in &top_exits {
            for &first_id in &top_entries {
                add_edge(&mut sections, last_id, first_id, true);
            }
        }

        // Matching `GoCourse::init` (`0x774e19`): the first section of the primary `<course>`
        // defines `[course + 0x60]` (the starting grid section), even if other roads have a `"start"` section.
        let start_section = if course_xml.is_none() {
            sections
                .iter()
                .position(|s| s.name.eq_ignore_ascii_case("start"))
                .unwrap_or(0)
        } else {
            top_entries
                .first()
                .copied()
                .or_else(|| sections.iter().position(|s| s.name.eq_ignore_ascii_case("start")))
                .unwrap_or(0)
        };

        // Compute shortest cumulative distance from start_section via BFS/Dijkstra.
        let mut dists = vec![f32::INFINITY; sections.len()];
        dists[start_section] = 0.0;
        let mut queue = VecDeque::new();
        queue.push_back(start_section);
        while let Some(u) = queue.pop_front() {
            let next_d = dists[u] + sections[u].length;
            for &v in &sections[u].nexts {
                if !sections[u].finish_targets.contains(&v) && next_d + 1e-3 < dists[v] {
                    dists[v] = next_d;
                    queue.push_back(v);
                }
            }
        }
        for (i, d) in dists.iter().enumerate() {
            sections[i].cumulative_dist = if d.is_finite() { *d } else { 0.0 };
        }

        let total_laps = total_laps.max(1);
        let mut loop_len = 0.0f32;
        if total_laps == 1 {
            // For 1-lap point-to-point tracks with `final="..."` (e.g. `northeu_R01`, `forest_R04`,
            // `mine_R01`, `desert_S01`), the race length is the distance to the `final` portal.
            for s in &sections {
                if s.is_final_portal && s.cumulative_dist > 1.0 {
                    loop_len = loop_len.max(s.cumulative_dist);
                }
            }
        }
        if loop_len <= 1.0 {
            for s in &sections {
                for &v in &s.finish_targets {
                    if v == start_section {
                        loop_len = loop_len.max(s.cumulative_dist + s.length);
                    }
                }
            }
        }
        if loop_len <= 1.0 {
            loop_len = sections
                .iter()
                .map(|s| s.cumulative_dist + s.length)
                .fold(0.0f32, f32::max)
                .max(100.0);
        }

        // Compute shortest remaining distance to the lap finish line via reverse SPFA/Dijkstra so
        // merging from a longer main road back onto a shortcut-reachable node never drops progress
        // backwards in live rankings.
        let mut dist_to_end = vec![f32::INFINITY; sections.len()];
        let mut rev_q = VecDeque::new();
        let has_final = total_laps == 1 && sections.iter().any(|s| s.is_final_portal);
        if has_final {
            for (i, s) in sections.iter().enumerate() {
                if s.is_final_portal {
                    dist_to_end[i] = 0.0;
                    rev_q.push_back(i);
                }
            }
        } else {
            for (i, s) in sections.iter().enumerate() {
                if !s.finish_targets.is_empty() {
                    dist_to_end[i] = s.length;
                    rev_q.push_back(i);
                }
            }
        }
        while let Some(u) = rev_q.pop_front() {
            let d_u = dist_to_end[u];
            for &p in &sections[u].prevs {
                if sections[p].finish_targets.contains(&u) {
                    continue;
                }
                let cand = d_u + sections[p].length;
                if cand + 1e-3 < dist_to_end[p] {
                    dist_to_end[p] = cand;
                    rev_q.push_back(p);
                }
            }
        }
        let finish_loop_length = if dist_to_end[start_section].is_finite()
            && dist_to_end[start_section] > 1.0
        {
            dist_to_end[start_section]
        } else {
            loop_len
        };
        for (i, d) in dist_to_end.iter().enumerate() {
            sections[i].dist_to_finish = if d.is_finite() {
                *d
            } else if !sections[i].finish_targets.is_empty() {
                sections[i].length
            } else {
                (finish_loop_length - sections[i].cumulative_dist).max(0.0)
            };
        }

        // Collect floor-level portal anchor points for every auxiliary `ToRoad` not referenced by
        // `<course>` XML (such as `ice_R01`'s 3-way ice tunnels `RoadObj02/04/08/10/11`) so tunnel
        // and shortcut lanes are recognized as legitimate drivable track corridors.
        let mut used_roads: HashSet<&str> = HashSet::new();
        for s in &sections {
            used_roads.insert(s.road_name.as_str());
        }
        let mut aux_road_points: Vec<Vec3> = Vec::new();
        for (rname, (_, rsecs)) in &roads {
            if used_roads.contains(rname.as_str()) {
                continue;
            }
            for rs in rsecs {
                if rs.vertices.is_empty() {
                    continue;
                }
                let mut sum_xy = Vec3::ZERO;
                let mut min_z = f32::INFINITY;
                for v in &rs.vertices {
                    let p = Vec3::from_array(*v);
                    sum_xy += p;
                    min_z = min_z.min(p.z);
                }
                let inv = 1.0 / rs.vertices.len() as f32;
                let center = Vec3::new(sum_xy.x * inv, sum_xy.y * inv, min_z);
                aux_road_points.push(center);
            }
            // Also sample midpoints between consecutive auxiliary `ToRoad` sections so long tunnel
            // segments (>50m between portals) have seamless corridor coverage.
            let start_idx = aux_road_points.len().saturating_sub(rsecs.len());
            let count = aux_road_points.len() - start_idx;
            if count >= 2 {
                let mut mids = Vec::with_capacity(count - 1);
                for k in 0..(count - 1) {
                    mids.push(0.5 * (aux_road_points[start_idx + k] + aux_road_points[start_idx + k + 1]));
                }
                aux_road_points.extend(mids);
            }
        }

        let ai_path = build_ai_path(&sections, start_section, total_laps, &roads);

        Ok(Self {
            sections,
            start_section,
            primary_loop_length: loop_len,
            finish_loop_length,
            total_laps,
            black_planes,
            aux_road_points,
            dummy_targets,
            dummy_target_rots,
            warp_config: WarpConfig::default(),
            warp_camera,
            out_of_track_tris,
            ai_path,
        })
    }

    /// Parses optional `<warp inType='fairy' outType='fairy' outTime='...' outFovAdjust='...' outFovBase='...'/>`
    /// from `track/<folder>/track.bml` (classic `.rho`) or `track/<folder>/track.xml` (P3587 `.krp`).
    pub fn load_warp_config(&mut self, vfs: &Vfs, track_folder: &str) {
        fn find_bml_attr<'a>(node: &'a BinXmlNode, key: &str) -> Option<&'a str> {
            node.attrs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v.as_str())
        }
        fn parse_warp_bml(node: &BinXmlNode) -> Option<WarpConfig> {
            if node.tag.eq_ignore_ascii_case("warp") {
                let is_fairy = find_bml_attr(node, "inType")
                    .or_else(|| find_bml_attr(node, "outType"))
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case("fairy"));
                let out_time_ms = find_bml_attr(node, "outTime")
                    .and_then(|v| v.trim().parse::<u32>().ok())
                    .unwrap_or(1300);
                let out_fov_adjust = find_bml_attr(node, "outFovAdjust")
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case("true") || v.trim() == "1");
                let out_fov_base = find_bml_attr(node, "outFovBase")
                    .and_then(|v| v.trim().parse::<f32>().ok())
                    .filter(|&x| x.is_finite() && x > 1.0)
                    .unwrap_or(1000.0);
                return Some(WarpConfig {
                    is_fairy,
                    out_time_ms,
                    out_fov_adjust,
                    out_fov_base,
                });
            }
            for ch in &node.children {
                if let Some(found) = parse_warp_bml(ch) {
                    return Some(found);
                }
            }
            None
        }

        // 1) Try native BML `track/<folder>/track.bml`
        for p in [
            format!("KartRider/track/{track_folder}/track.bml"),
            format!("track/{track_folder}/track.bml"),
        ] {
            if let Ok(bml) = vfs.read_bml(&p) {
                if let Some(cfg) = parse_warp_bml(&bml) {
                    self.warp_config = cfg;
                    return;
                }
            }
        }
        // 2) Try plain XML `track/<folder>/track.xml` (P3587 `.krp` tracks)
        for p in [
            format!("KartRider/track/{track_folder}/track.xml"),
            format!("track/{track_folder}/track.xml"),
        ] {
            if let Ok(raw) = vfs.read(&p) {
                let text = decode_xml_text(&raw);
                if let Some(w_idx) = text.to_ascii_lowercase().find("<warp") {
                    let rest = &text[w_idx..];
                    let end = rest.find('>').unwrap_or(rest.len());
                    let tag = &rest[..end];
                    let get_attr = |key: &str| -> Option<String> {
                        let low = tag.to_ascii_lowercase();
                        let needle = format!("{}=", key.to_ascii_lowercase());
                        let pos = low.find(&needle)?;
                        let after = &tag[pos + needle.len()..];
                        let q = after.chars().next()?;
                        if q == '\'' || q == '"' {
                            let inner = &after[1..];
                            let close = inner.find(q)?;
                            Some(inner[..close].trim().to_string())
                        } else {
                            None
                        }
                    };
                    let is_fairy = get_attr("inType")
                        .or_else(|| get_attr("outType"))
                        .is_some_and(|v| v.eq_ignore_ascii_case("fairy"));
                    let out_time_ms = get_attr("outTime")
                        .and_then(|v| v.parse::<u32>().ok())
                        .unwrap_or(1300);
                    let out_fov_adjust = get_attr("outFovAdjust")
                        .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
                    let out_fov_base = get_attr("outFovBase")
                        .and_then(|v| v.parse::<f32>().ok())
                        .filter(|&x| x.is_finite() && x > 1.0)
                        .unwrap_or(1000.0);
                    self.warp_config = WarpConfig {
                        is_fairy,
                        out_time_ms,
                        out_fov_adjust,
                        out_fov_base,
                    };
                    return;
                }
            }
        }
    }

    /// Advances `state` across an explicit warp edge (`warp_sec -> target_sec`) upon teleport
    /// completion (`0x83a6b1` / `0x82e785`), preserving lap & sector tracking.
    pub fn advance_warp_edge(
        &self,
        state: &mut KartCourseProgress,
        warp_sec: usize,
        target_sec: usize,
    ) -> CourseStepEvents {
        let mut ev = CourseStepEvents::default();
        if warp_sec < self.sections.len() && target_sec < self.sections.len() {
            self.advance_edge_forward(state, warp_sec, target_sec, &mut ev);
            state.section_id = target_sec;
            state.section_progress = 0.0;
            let sec = &self.sections[target_sec];
            state.total_progress =
                ((state.lap - 1) as f32) * self.primary_loop_length + sec.cumulative_dist;
            state.rank_progress = self.rank_progress_at(state.lap, target_sec, 0.0);
            state.clear_wrong_way();
        }
        ev
    }

    /// Finds the nearest course section & arc offset `(sec_id, local_s)` to `pos` (used by debug teleport).
    pub fn nearest_section_to_pos(&self, pos: Vec3) -> (usize, f32) {
        let mut best_sec = self.start_section;
        let mut best_score = f32::INFINITY;
        for (i, sec) in self.sections.iter().enumerate() {
            let d_xy = self.min_xy_dist_to_section(i, pos);
            let ref_z = sec
                .waypoints
                .first()
                .map(|w| w.z)
                .unwrap_or(sec.portal_center.z);
            let dz = (pos.z - ref_z).abs();
            let score = d_xy * d_xy + (dz * 1.5) * (dz * 1.5);
            if score < best_score {
                best_score = score;
                best_sec = i;
            }
        }
        let s = project_onto_section(&self.sections[best_sec], pos);
        (best_sec, s)
    }

    /// Tests segment `[prev_pos, cur_pos]` against native `ToRoadSection::tris2` out-of-track
    /// reset trigger triangles (`GoCourse + 0xdc`, `0x77a00e` -> `0x797360`).
    pub fn hits_out_of_track_tri(&self, prev_pos: Vec3, cur_pos: Vec3) -> bool {
        if self.out_of_track_tris.is_empty() {
            return false;
        }
        let delta = cur_pos - prev_pos;
        let dlen = delta.length();
        if dlen < 1e-6 {
            return false;
        }
        let seg_min = prev_pos.min(cur_pos) - Vec3::splat(0.4);
        let seg_max = prev_pos.max(cur_pos) + Vec3::splat(0.4);
        let dir = delta / dlen;
        for t in &self.out_of_track_tris {
            if seg_max.x < t.aabb_min.x
                || seg_min.x > t.aabb_max.x
                || seg_max.y < t.aabb_min.y
                || seg_min.y > t.aabb_max.y
                || seg_max.z < t.aabb_min.z
                || seg_min.z > t.aabb_max.z
            {
                continue;
            }
            if segment_intersects_tri_expanded(prev_pos, dir, dlen, t.verts, 0.15) {
                return true;
            }
        }
        false
    }

    /// Returns whether crossing forward across edge `from -> to` advances the lap counter.
    /// Matches `GoCourse::update` (`0x77a69b..0x77a701`):
    /// 1) Crossing back into `start_section` after leaving the start grid increments lap.
    /// 2) Crossing a `final="..."` portal (`[portal + 0x58] != 0`) while on the final lap
    ///    (`lap == total_laps`) increments lap past `total_laps` to finish the race immediately.
    #[inline]
    pub fn edge_completes_lap(
        &self,
        from: usize,
        to: usize,
        lap: i32,
        has_left_start: bool,
    ) -> bool {
        let is_start_wrap = self.sections[from].finish_targets.contains(&to)
            || (to == self.start_section && from != self.start_section);
        if is_start_wrap {
            return has_left_start;
        }
        self.sections[to].is_final_portal && lap == self.total_laps
    }

    /// Test whether movement segment `[prev_pos, cur_pos]` crosses a section's `portal_tris`.
    /// Matches `FUN_00779bd0`: returns `+1` forward, `-1` backward, `0` if no crossing.
    pub fn check_portal_crossing(&self, sec_idx: usize, prev_pos: Vec3, cur_pos: Vec3) -> i32 {
        let Some(sec) = self.sections.get(sec_idx) else {
            return 0;
        };
        let delta = cur_pos - prev_pos;
        let dlen = delta.length();
        if dlen < 1e-6 || sec.portal_tris.is_empty() {
            return 0;
        }
        let dir = delta / dlen;
        for tri in &sec.portal_tris {
            if segment_intersects_tri_expanded(prev_pos, dir, dlen, *tri, 0.35) {
                return if delta.dot(sec.portal_normal) >= 0.0 {
                    1
                } else {
                    -1
                };
            }
        }
        0
    }

    /// Sample target point and tangent along the course spline `lookahead_m` ahead (`FUN_0077aa50`).
    pub fn sample_ahead(&self, progress: &KartCourseProgress, lookahead_m: f32) -> (Vec3, Vec3) {
        let mut sec_idx = progress.section_id.min(self.sections.len() - 1);
        let mut local_s = progress.section_progress.max(0.0);
        let mut rem = lookahead_m.max(0.0);
        for _ in 0..64 {
            let sec = &self.sections[sec_idx];
            let left_in_sec = (sec.length - local_s).max(0.0);
            if rem <= left_in_sec || sec.nexts.is_empty() {
                local_s = (local_s + rem).min(sec.length);
                break;
            }
            rem -= left_in_sec;
            sec_idx = sec.nexts[0];
            local_s = 0.0;
        }
        let sec = &self.sections[sec_idx];
        sample_polyline(&sec.waypoints, &sec.wp_dirs, sec.portal_normal, local_s)
    }

    /// Creates a lightweight zero-allocation `RailSplineSampler` anchored at `section_id`.
    #[inline]
    pub fn rail_sampler(&self, section_id: usize) -> CourseRailSampler<'_> {
        CourseRailSampler {
            course: self,
            anchor_section: section_id.min(self.sections.len().saturating_sub(1)),
        }
    }

    /// Projects `kart_pos` onto the continuous chain of rail/neighbor sections around `anchor_sec`
    /// and walks `lookahead_m` forward (`GoCourse::sample`, `0x77aa50`), returning `(pos, dir, up, is_rail)`.
    pub fn sample_rail_from(
        &self,
        anchor_sec: usize,
        kart_pos: Vec3,
        lookahead_m: f32,
    ) -> Option<RailSample> {
        if self.sections.is_empty() {
            return None;
        }
        let start = anchor_sec.min(self.sections.len() - 1);
        // Gather small local window: immediate prevs + anchor + forward chain (up to 10 sections)
        // so high-speed 350 km/h movement across multiple consecutive rail sections within one frame
        // always projects onto the exact closest section without waiting for the next frame's portal update.
        let mut candidates = [0usize; 16];
        let mut n_cand = 0usize;
        let mut push_unique = |id: usize| {
            if n_cand < candidates.len() && !candidates[..n_cand].contains(&id) {
                candidates[n_cand] = id;
                n_cand += 1;
            }
        };
        push_unique(start);
        for &p in &self.sections[start].prevs {
            push_unique(p);
        }
        // BFS forward along nexts (preferring rail branches first) up to depth 8.
        let mut cur = start;
        for _ in 0..8 {
            let nexts = &self.sections[cur].nexts;
            if nexts.is_empty() {
                break;
            }
            let mut next_primary = nexts[0];
            for &nx in nexts {
                push_unique(nx);
                if self.sections[nx].is_rail() && !self.sections[next_primary].is_rail() {
                    next_primary = nx;
                }
            }
            cur = next_primary;
        }

        // Project `kart_pos` onto each candidate section; prefer closest 3D point (with slight tie-break
        // favoring `is_rail()` sections when at an exact shared boundary vertex).
        let mut best_sec = start;
        let mut best_s = 0.0f32;
        let mut best_score = f32::INFINITY;
        for &cid in &candidates[..n_cand] {
            let sec = &self.sections[cid];
            let s = project_onto_section(sec, kart_pos);
            let (proj, _, _) = sample_polyline_full(
                &sec.waypoints,
                &sec.wp_dirs,
                &sec.wp_ups,
                sec.portal_normal,
                s,
            );
            let mut score = (kart_pos - proj).length_squared();
            if sec.is_rail() {
                score *= 0.96;
            }
            if score < best_score {
                best_score = score;
                best_sec = cid;
                best_s = s;
            }
        }

        // Walk `lookahead_m` forward along the course graph (`0x77aa50`).
        let mut sec_idx = best_sec;
        let mut local_s = best_s.max(0.0);
        let mut rem = lookahead_m.max(0.0);
        for _ in 0..10 {
            let sec = &self.sections[sec_idx];
            let left_in_sec = (sec.length - local_s).max(0.0);
            if rem <= left_in_sec || sec.nexts.is_empty() {
                local_s = (local_s + rem).min(sec.length);
                break;
            }
            rem -= left_in_sec;
            // If currently on a rail and one of the outgoing branches continues the rail, follow it.
            let next_id = if sec.is_rail() {
                sec.nexts
                    .iter()
                    .copied()
                    .find(|&nx| self.sections[nx].is_rail())
                    .unwrap_or(sec.nexts[0])
            } else {
                sec.nexts[0]
            };
            sec_idx = next_id;
            local_s = 0.0;
        }
        let sec = &self.sections[sec_idx];
        let (pos, dir, up) = sample_polyline_full(
            &sec.waypoints,
            &sec.wp_dirs,
            &sec.wp_ups,
            sec.portal_normal,
            local_s,
        );
        Some(RailSample {
            pos,
            dir,
            up,
            is_rail: sec.is_rail(),
        })
    }

    /// Sample point and tangent on an explicit `(sec_id, local_s)` cursor.
    pub fn sample_section_at(&self, sec_id: usize, local_s: f32) -> (Vec3, Vec3) {
        let sec = &self.sections[sec_id.min(self.sections.len().saturating_sub(1))];
        let s = local_s.clamp(0.0, sec.length);
        sample_polyline(&sec.waypoints, &sec.wp_dirs, sec.portal_normal, s)
    }

    /// Walk backward `dist_m` along the course graph without ever crossing backward across the
    /// start/finish wrap edge (clamps cleanly at `(start_section, 0.0)`).
    pub fn step_backward_no_wrap(&self, sec_id: usize, local_s: f32, dist_m: f32) -> (usize, f32) {
        let mut cur = sec_id.min(self.sections.len().saturating_sub(1));
        let mut s = local_s.clamp(0.0, self.sections[cur].length);
        let mut rem = dist_m.max(0.0);
        for _ in 0..32 {
            if rem <= s {
                return (cur, (s - rem).max(0.0));
            }
            rem -= s;
            if cur == self.start_section || self.sections[cur].prevs.is_empty() {
                return (cur, 0.0);
            }
            let prv = self.sections[cur].prevs[0];
            if self.sections[prv].finish_targets.contains(&cur) {
                return (cur, 0.0);
            }
            cur = prv;
            s = self.sections[cur].length;
        }
        (cur, s.max(0.0))
    }

    /// Walk forward `dist_m` along the course graph without crossing a finish/final portal
    /// (so respawn search can never accidentally award a lap or finish the race).
    pub fn step_forward_no_wrap(&self, sec_id: usize, local_s: f32, dist_m: f32) -> (usize, f32) {
        let mut cur = sec_id.min(self.sections.len().saturating_sub(1));
        let mut s = local_s.clamp(0.0, self.sections[cur].length);
        let mut rem = dist_m.max(0.0);
        for _ in 0..32 {
            let left = (self.sections[cur].length - s).max(0.0);
            if rem <= left || self.sections[cur].nexts.is_empty() {
                return (cur, (s + rem).min(self.sections[cur].length));
            }
            rem -= left;
            let nxt = self.sections[cur].nexts[0];
            if self.sections[cur].finish_targets.contains(&nxt)
                || nxt == self.start_section
                || self.sections[nxt].is_final_portal
            {
                return (cur, self.sections[cur].length);
            }
            cur = nxt;
            s = 0.0;
        }
        (cur, s.min(self.sections[cur].length))
    }

    /// Horizontal XY distance from `pos` to section `sec_id`'s centerline polyline.
    pub fn min_xy_dist_to_section(&self, sec_id: usize, pos: Vec3) -> f32 {
        let Some(sec) = self.sections.get(sec_id) else {
            return f32::INFINITY;
        };
        if sec.waypoints.is_empty() {
            return (pos.truncate() - sec.portal_center.truncate()).length();
        }
        let p2 = pos.truncate();
        if sec.waypoints.len() == 1 {
            return (p2 - sec.waypoints[0].truncate()).length();
        }
        let mut best_sq = f32::INFINITY;
        for w in sec.waypoints.windows(2) {
            let a = w[0].truncate();
            let b = w[1].truncate();
            let ab = b - a;
            let len_sq = ab.length_squared();
            let t = if len_sq > 1e-6 {
                ((p2 - a).dot(ab) / len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let proj = a + ab * t;
            best_sq = best_sq.min((p2 - proj).length_squared());
        }
        best_sq.sqrt()
    }

    /// Update per-lap sector progression while on a valid forward lap (`lap >= 1`). Prevents
    /// reverse-crossing and finish-line-farming exploits while accommodating multi-branch tracks,
    /// shortcuts, and `final="end"` ski-lift tracks (e.g. `ice_R01`).
    ///
    /// Driving samples only credit the band they actually fall in (`8%..=55%`, `25%..=80%`,
    /// `48%..=105%`). The bands are no longer chained, so one missed band no longer voids the later
    /// ones, but a single sample near the end of the loop (e.g. a kart placed just behind the start
    /// line) can only ever credit the last band and therefore cannot complete a lap on its own.
    /// Repositioning (respawn/reset) credits skipped bands through [`Self::credit_sectors_up_to`].
    fn record_sector_progress(&self, state: &mut KartCourseProgress, dist_along_loop: f32) {
        if state.lap < 1 {
            return;
        }
        if self.primary_loop_length <= 1.0 || self.sections.len() < 4 {
            // Degenerate/short course graphs have no meaningful sectors; never block laps on them.
            state.lap_sector_mask = 0b111;
            return;
        }
        let frac = (dist_along_loop / self.primary_loop_length).clamp(0.0, 1.05);
        if (0.08..=0.55).contains(&frac) {
            state.lap_sector_mask |= 0b001;
        }
        if (0.25..=0.80).contains(&frac) {
            state.lap_sector_mask |= 0b010;
        }
        if (0.48..=1.05).contains(&frac) {
            state.lap_sector_mask |= 0b100;
        }
    }

    /// Credits every sector band whose start lies at or behind `dist_along_loop` on the current lap.
    ///
    /// Only for riders that legitimately covered that distance but were repositioned without
    /// sampling it (respawn on a later band, debug teleports).
    fn credit_sectors_up_to(&self, state: &mut KartCourseProgress, dist_along_loop: f32) {
        if state.lap < 1 {
            return;
        }
        if self.primary_loop_length <= 1.0 || self.sections.len() < 4 {
            state.lap_sector_mask = 0b111;
            return;
        }
        let frac = (dist_along_loop / self.primary_loop_length).clamp(0.0, 1.05);
        if frac >= 0.08 {
            state.lap_sector_mask |= 0b001;
        }
        if frac >= 0.25 {
            state.lap_sector_mask |= 0b010;
        }
        if frac >= 0.48 {
            state.lap_sector_mask |= 0b100;
        }
    }

    /// Shortest-remaining-distance-to-finish ranking coordinate (`lap * L_finish - rem`).
    /// Continuous across lap boundaries (`lap=1, rem=0` == `lap=2, rem=L_finish`), negative behind
    /// the start line (`lap=0`), and never drops backwards when exiting a longer branch at a merge.
    #[inline]
    pub fn rank_progress_at(&self, lap: i32, sec_id: usize, sec_s: f32) -> f32 {
        let Some(sec) = self.sections.get(sec_id) else {
            return (lap - 1) as f32 * self.finish_loop_length;
        };
        let rem = (sec.dist_to_finish - sec_s.clamp(0.0, sec.length)).max(0.0);
        (lap as f32) * self.finish_loop_length - rem
    }

    /// Distance along the primary loop of `(sec_idx, sec_s)`, or `None` for an unknown section.
    pub fn dist_in_lap(&self, sec_idx: usize, sec_s: f32) -> Option<f32> {
        self.sections
            .get(sec_idx)
            .map(|sec| sec.cumulative_dist + sec_s.max(0.0))
    }

    /// Re-derives `lap_sector_mask` for a rider that was repositioned onto `(sec_idx, sec_s)`
    /// without having driven the intermediate track (debug teleports).
    ///
    /// Every band behind the new position is credited.
    pub fn resync_sector_mask_from_section(
        &self,
        state: &mut KartCourseProgress,
        sec_idx: usize,
        sec_s: f32,
    ) {
        if let Some(d) = self.dist_in_lap(sec_idx, sec_s) {
            self.credit_sectors_up_to(state, d);
        }
    }

    /// Respawn variant of [`Self::resync_sector_mask_from_section`]: credits the bands behind the
    /// recovery point, but never beyond `prev_dist_in_lap` (where the rider actually was before the
    /// respawn). A respawn that lands *ahead* of the rider (e.g. a stale safe-road snapshot from the
    /// end of the previous lap) therefore cannot pre-credit a lap it never drove.
    pub fn resync_sector_mask_after_respawn(
        &self,
        state: &mut KartCourseProgress,
        sec_idx: usize,
        sec_s: f32,
        prev_dist_in_lap: f32,
    ) {
        if let Some(d) = self.dist_in_lap(sec_idx, sec_s) {
            self.credit_sectors_up_to(state, d.min(prev_dist_in_lap.max(0.0)));
        }
    }

    /// Process a forward crossing of edge `from -> to`, enforcing symmetric reverse accounting
    /// and ordered sector checkpoint completion before advancing into a new lap.
    fn advance_edge_forward(
        &self,
        state: &mut KartCourseProgress,
        from: usize,
        to: usize,
        ev: &mut CourseStepEvents,
    ) {
        let from_sec = &self.sections[from];
        let from_rail = from_sec.is_rail();
        let to_rail = self.sections[to].is_rail();
        if from_rail && !to_rail {
            ev.exited_rail = true;
        }
        if !from_rail && to_rail {
            ev.entered_rail = true;
        }
        let from_warp = from_sec.is_warpnext();
        let to_warp = self.sections[to].is_warpnext();
        if !from_warp && to_warp {
            if let Some(&target_sec) = self.sections[to].nexts.first() {
                ev.entered_warpnext = Some((to, target_sec));
            }
        }
        self.record_sector_progress(state, from_sec.cumulative_dist + from_sec.length * 0.5);
        self.record_sector_progress(state, from_sec.cumulative_dist + from_sec.length);

        let is_start_wrap = self.sections[from].finish_targets.contains(&to)
            || (to == self.start_section && from != self.start_section);
        let is_final = self.sections[to].is_final_portal;

        if is_start_wrap {
            if state.lap < 1 {
                // Returning forward across the start line after backing up behind it:
                // restore lap count toward 1 without ever crediting a completed lap.
                state.lap += 1;
                if state.lap == 1 {
                    state.lap_sector_mask = 0;
                }
            } else if state.lap < state.highest_lap_reached {
                // Re-crossing into a lap that was already legitimately reached before reversing.
                state.lap += 1;
            } else if state.has_left_start && state.lap_sector_mask == 0b111 {
                let prev_lap = state.lap;
                state.lap += 1;
                state.highest_lap_reached = state.highest_lap_reached.max(state.lap);
                state.lap_sector_mask = 0;
                ev.lap_changed = Some((prev_lap, state.lap));
                if state.lap > self.total_laps {
                    ev.finished_race = true;
                }
            } else {
                // Crossed start/finish without completing the track circuit: reject lap gain.
                state.lap_sector_mask = 0;
            }
        } else if is_final
            && state.lap >= self.total_laps
            && (state.lap_sector_mask == 0b111 || self.sections.len() <= 4)
        {
            // Crossing the `final="end"` portal on the final lap finishes the race once the lap was
            // actually driven. The `northeu_R01` (太空蜿蜒跑道) lap-2 respawn no-op is fixed at its root:
            // unchained bands plus `resync_sector_mask_after_respawn` re-crediting the bands behind
            // the recovery point, so the sector guard can stay on the finish line.
            let prev_lap = state.lap;
            state.lap += 1;
            state.highest_lap_reached = state.highest_lap_reached.max(state.lap);
            state.lap_sector_mask = 0;
            ev.lap_changed = Some((prev_lap, state.lap));
            if state.lap > self.total_laps {
                ev.finished_race = true;
            }
        } else if to != self.start_section && state.lap >= 1 {
            state.has_left_start = true;
        }
    }

    /// Exact port of `GoCourse::update` wrong-way vector + speed predicate (`0x777e19..0x777f53`).
    ///
    /// Loops over every `(next_sec in cur.nexts, prev_sec in cur.prevs)` pair and tests the
    /// section-spanning chord `normalize(next_sec.waypoints.first() - prev_sec.waypoints.last())`.
    /// Returns `true` ONLY when for EVERY `(prev, next)` chord ALL THREE conditions hold:
    /// 1. `dot(track_dir, kart_forward) <= -0.5` (`[0x9b0ff8]`)
    /// 2. `kart_vel.length_squared() >= 5.0` (`0x4d8020` vs `[0x9a26d4]`)
    /// 3. `dot(track_dir, normalize(kart_vel)) <= -0.5` (`[0x9b0ff8]`)
    ///
    /// If ANY valid `(prev, next)` chord fails any check (stationary, slow U-turn, reversing while
    /// facing forward, sliding forward/sideways in a deep drift/spinout, or driving along an
    /// alternate branch), returns `false` immediately.
    fn is_raw_wrong_way(&self, section_id: usize, kart_forward: Vec3, kart_vel: Vec3) -> bool {
        let vel_sq = kart_vel.length_squared();
        if !vel_sq.is_finite() || vel_sq < WRONG_WAY_MIN_SPEED_SQ {
            return false;
        }
        let fwd = kart_forward.normalize_or_zero();
        if fwd.length_squared() < 1e-6 {
            return false;
        }
        let vel_dir = kart_vel / vel_sq.sqrt();
        let sec = &self.sections[section_id];

        let check_chord = |chord: Vec3| -> bool {
            let dir = chord.normalize_or_zero();
            if dir.length_squared() < 1e-6 {
                return false;
            }
            dir.dot(fwd) <= WRONG_WAY_DOT_THRESHOLD && dir.dot(vel_dir) <= WRONG_WAY_DOT_THRESHOLD
        };

        let section_fallback_chord = || -> Vec3 {
            if let (Some(&first), Some(&last)) = (sec.waypoints.first(), sec.waypoints.last()) {
                let d = last - first;
                if d.length_squared() > 1e-6 {
                    return d;
                }
            }
            sec.portal_normal
        };

        if sec.nexts.is_empty() || sec.prevs.is_empty() {
            return check_chord(section_fallback_chord());
        }

        let cur_entry = sec.waypoints.first().copied().unwrap_or(sec.portal_center);
        let cur_exit = sec.waypoints.last().copied().unwrap_or(sec.portal_center);
        let mut checked_any = false;
        for &next_id in &sec.nexts {
            // Skip synthetic self-loop / non-contiguous point-to-point wrap edges:
            // on 1-section flag/arena tracks (`ice_F01`) or open 1-lap point-to-point tracks,
            // wrapping `top_exits -> top_entries` puts the wrapped neighbor far from this
            // section's entry/exit (or wraps the section to itself), inverting `p_next - p_prev`.
            if next_id == section_id {
                continue;
            }
            let next_sec = &self.sections[next_id];
            let p_next = next_sec
                .waypoints
                .first()
                .copied()
                .unwrap_or(next_sec.portal_center);
            if sec.finish_targets.contains(&next_id)
                && p_next.distance_squared(cur_exit) > 100.0 * 100.0
            {
                continue;
            }
            for &prev_id in &sec.prevs {
                if prev_id == section_id {
                    continue;
                }
                let prev_sec = &self.sections[prev_id];
                let p_prev = prev_sec
                    .waypoints
                    .last()
                    .copied()
                    .unwrap_or(prev_sec.portal_center);
                if prev_sec.finish_targets.contains(&section_id)
                    && p_prev.distance_squared(cur_entry) > 100.0 * 100.0
                {
                    continue;
                }
                let raw_chord = p_next - p_prev;
                let chord = if raw_chord.length_squared() > 1e-6 {
                    raw_chord
                } else {
                    section_fallback_chord()
                };
                checked_any = true;
                if !check_chord(chord) {
                    return false;
                }
            }
        }
        if !checked_any {
            return check_chord(section_fallback_chord());
        }
        true
    }

    /// Returns true if `pos` lies within `max_xy` horizontally and `max_dz` vertically of any
    /// auxiliary `ToRoad` tunnel/shortcut section present in `track.1s` outside `<course>` XML.
    pub fn is_near_aux_road(&self, pos: Vec3, max_xy: f32, max_dz: f32) -> bool {
        let max_xy_sq = max_xy * max_xy;
        for &p in &self.aux_road_points {
            let dx = pos.x - p.x;
            let dy = pos.y - p.y;
            if dx * dx + dy * dy <= max_xy_sq && (pos.z - p.z).abs() <= max_dz {
                return true;
            }
        }
        false
    }

    /// Update a kart's checkpoint/lap/wrong-way progress (`FUN_00777a90` + `FUN_0077a530` + `FUN_0077a830`).
    pub fn update_kart(
        &self,
        state: &mut KartCourseProgress,
        prev_pos: Vec3,
        cur_pos: Vec3,
        kart_forward: Vec3,
        kart_vel: Vec3,
        time_ms: u32,
    ) -> CourseStepEvents {
        let mut ev = CourseStepEvents::default();

        // NOTE: `ToBlackPlane` (`self.black_planes`) are vertical `ReScene` occlusion-culling walls
        // (`KartRider.exe` `0x5bc355`/`0x5c4df0` -> `ReScene+0x27c`), NOT respawn planes — normal
        // roads across 44 tracks (including `ice_R01`'s ice tunnel & jump) pass straight through them.
        // Respawn surfaces come exclusively from `SurfaceKind::Reset` (`"리셋"`/`"reset"`/`"retire"`),
        // wrong-way timeout (`>5s`), and off-track cliff/void recovery in `RaceWorld`.

        // Authentic `ToRoadSection::tris2` out-of-track reset trigger check (`0x77a00e` -> `0x797360`).
        if self.hits_out_of_track_tri(prev_pos, cur_pos) {
            ev.hit_out_of_track_tri = true;
        }

        // Check forward crossings into `nexts` of current section (matching `GoCourse` `0x77a648..0x77a73f`:
        // repeat on the same movement segment in case the kart crosses 2+ short adjacent portals in one tick).
        let mut moved = false;
        for _ in 0..4 {
            let cur_id = state.section_id;
            let mut stepped = false;
            for &nxt in &self.sections[cur_id].nexts {
                if self.check_portal_crossing(nxt, prev_pos, cur_pos) > 0 {
                    self.advance_edge_forward(state, cur_id, nxt, &mut ev);
                    state.section_id = nxt;
                    moved = true;
                    stepped = true;
                    break;
                }
            }
            if !stepped {
                break;
            }
        }

        // Fallback: if kart skipped intermediate portals via a valid track shortcut tunnel/jump
        // (e.g. `village_R12` 南山 N2O tunnel skipping `cs[47..54]` to rejoin at `cs[55]`, or
        // high-speed jump coils), search up to 16 hops forward via zero-allocation stack BFS.
        // Strictly forbids skipping across `start_section` / `finish_targets` / `is_final_portal`
        // and caps total skipped road distance at `< 45%` of `primary_loop_length` so lap skipping
        // is mathematically impossible.
        let cur_id = state.section_id;
        if !moved && (cur_pos - prev_pos).length_squared() > 1e-10 {
            const MAX_HOPS: usize = 18;
            let max_skip_dist = (self.primary_loop_length * 0.45).max(200.0);
            let mut bfs: [([usize; MAX_HOPS], usize, f32); 64] = [([0; MAX_HOPS], 0, 0.0); 64];
            let mut head = 0usize;
            let mut tail = 0usize;
            let mut visited = [false; 512];
            if cur_id < visited.len() {
                visited[cur_id] = true;
            }
            for &nxt in &self.sections[cur_id].nexts {
                if nxt != cur_id && tail < bfs.len() {
                    let mut p = [0usize; MAX_HOPS];
                    p[0] = cur_id;
                    p[1] = nxt;
                    bfs[tail] = (p, 2, self.sections[cur_id].length);
                    tail += 1;
                    if nxt < visited.len() {
                        visited[nxt] = true;
                    }
                }
            }
            'lookahead: while head < tail {
                let (path, len, skipped_m) = bfs[head];
                head += 1;
                let last = path[len - 1];
                if len >= 3 && self.check_portal_crossing(last, prev_pos, cur_pos) > 0 {
                    for w in path[..len].windows(2) {
                        self.advance_edge_forward(state, w[0], w[1], &mut ev);
                    }
                    state.section_id = last;
                    moved = true;
                    break 'lookahead;
                }
                if len < MAX_HOPS && (len < 4 || skipped_m < max_skip_dist) {
                    let next_skip = skipped_m + self.sections[last].length;
                    for &nxt in &self.sections[last].nexts {
                        let crosses_lap = len >= 4
                            && (self.sections[last].finish_targets.contains(&nxt)
                                || nxt == self.start_section
                                || self.sections[nxt].is_final_portal);
                        let seen = if nxt < visited.len() {
                            visited[nxt]
                        } else {
                            path[..len].contains(&nxt)
                        };
                        if !crosses_lap && !seen && tail < bfs.len() {
                            let mut next_path = path;
                            next_path[len] = nxt;
                            bfs[tail] = (next_path, len + 1, next_skip);
                            tail += 1;
                            if nxt < visited.len() {
                                visited[nxt] = true;
                            }
                        }
                    }
                }
            }
        }
        if !moved && !self.sections[cur_id].prevs.is_empty() {
            let prv_cross = self.check_portal_crossing(cur_id, prev_pos, cur_pos);
            if prv_cross < 0 {
                let prv = if self.sections[cur_id].prevs.len() == 1 {
                    self.sections[cur_id].prevs[0]
                } else {
                    *self.sections[cur_id]
                        .prevs
                        .iter()
                        .min_by(|&&a, &&b| {
                            let pa = self.sections[a].waypoints.last().copied().unwrap_or(cur_pos);
                            let pb = self.sections[b].waypoints.last().copied().unwrap_or(cur_pos);
                            pa.distance_squared(cur_pos)
                                .partial_cmp(&pb.distance_squared(cur_pos))
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .unwrap_or(&self.sections[cur_id].prevs[0])
                };
                let is_start_wrap = self.sections[prv].finish_targets.contains(&cur_id)
                    || (cur_id == self.start_section && prv != self.start_section);
                if is_start_wrap {
                    // Symmetric decrement even when `lap <= 1` (`1 -> 0 -> -1`) so backing up
                    // behind the start/finish line and driving forward never awards a free lap.
                    state.lap -= 1;
                }
                if self.sections[cur_id].is_rail() && !self.sections[prv].is_rail() {
                    ev.exited_rail = true;
                }
                state.section_id = prv;
            }
        }

        // Compute section_progress along `vecs2` (`FUN_0077a830`).
        let sec = &self.sections[state.section_id];
        let sec_s = project_onto_section(sec, cur_pos);
        state.section_progress = sec_s;
        self.record_sector_progress(state, sec.cumulative_dist + sec_s);
        // Signed lap offset ensures backing up behind the start line (`lap = 0`) yields negative
        // `total_progress` instead of falsely jumping to `+primary_loop_length` (1st place)!
        state.total_progress =
            ((state.lap - 1) as f32) * self.primary_loop_length + sec.cumulative_dist + sec_s;
        state.rank_progress = self.rank_progress_at(state.lap, state.section_id, sec_s);

        // Exact decompiled wrong-way state machine (`GoCourse::update` `0x777e19..0x778086` +
        // `Stage::update` `0x4cdc38..0x4cdca6`):
        // - Raw predicate requires BOTH heading & velocity direction <= -0.5 against EVERY
        //   `(prev_sec, next_sec)` chord AND `vel.length_squared() >= 5.0` (`>= 2.236 m/s ≈ 8 km/h`).
        // - Must persist continuously for `> 1000 ms` (`0x3e8`) before `wrong_way_time_ms` activates.
        // - Anti-wiggle hysteresis (`0x777fd9..0x778037`): if confirmed wrong-way ended `< 5000 ms`
        //   ago, backdate `wrong_way_time_ms` by the previous confirmed wrong-way duration.
        // - Stage auto-resets when `now_ms - wrong_way_time_ms > 5000 ms` (`0x1388`, 6.0 s total).
        if self.is_raw_wrong_way(state.section_id, kart_forward, kart_vel) {
            match state.wrong_way_since_ms {
                None => {
                    state.wrong_way_since_ms = Some(time_ms);
                }
                Some(pending_start) => {
                    if state.wrong_way_time_ms.is_none()
                        && time_ms.saturating_sub(pending_start) > WRONG_WAY_CONFIRM_MS
                    {
                        let mut confirmed_start = time_ms;
                        if let (Some(last_end), Some(last_start)) =
                            (state.last_wrong_way_end_ms, state.last_wrong_way_start_ms)
                        {
                            if time_ms.saturating_sub(last_end) < WRONG_WAY_HYSTERESIS_MS {
                                let prev_dur = last_end.saturating_sub(last_start);
                                confirmed_start = confirmed_start.saturating_sub(prev_dur);
                            }
                        }
                        state.wrong_way_time_ms = Some(confirmed_start);
                        state.last_wrong_way_start_ms = Some(confirmed_start);
                    }
                }
            }
        } else {
            if state.wrong_way_time_ms.is_some() {
                state.last_wrong_way_end_ms = Some(time_ms);
            }
            state.wrong_way_time_ms = None;
            state.wrong_way_since_ms = None;
        }

        state.is_wrong_way = state.wrong_way_time_ms.is_some();
        if let Some(confirmed_start) = state.wrong_way_time_ms {
            if time_ms.saturating_sub(confirmed_start) > WRONG_WAY_PLAYER_RESET_MS {
                ev.request_wrong_way_reset = true;
            }
        }

        ev
    }
}

/// Per-kart progress state updated every fixed tick by `CourseGraph::update_kart`.
#[derive(Debug, Clone)]
pub struct KartCourseProgress {
    pub section_id: usize,
    pub section_progress: f32,
    pub total_progress: f32,
    /// Monotonic fork/shortcut-safe ranking progress derived from `dist_to_finish`.
    pub rank_progress: f32,
    pub lap: i32,
    pub highest_lap_reached: i32,
    pub lap_sector_mask: u8,
    pub has_left_start: bool,
    /// Pending start timestamp when raw wrong-way conditions first held (`KartCourseState + 0x6c`).
    pub wrong_way_since_ms: Option<u32>,
    /// Confirmed wrong-way start timestamp returned by `GoCourse::getWrongWayTime` (`+0x60`).
    /// `Some(t)` means the HUD sign is active; auto-reset fires when `now_ms - t > 5000`.
    pub wrong_way_time_ms: Option<u32>,
    /// Saved confirmed start timestamp for the 5000 ms anti-wiggle backdate (`+0x78`).
    pub last_wrong_way_start_ms: Option<u32>,
    /// Timestamp when the previous confirmed wrong-way state ended (`+0x84`).
    pub last_wrong_way_end_ms: Option<u32>,
    pub is_wrong_way: bool,
}

impl KartCourseProgress {
    pub fn at_start(course: &CourseGraph) -> Self {
        Self {
            section_id: course.start_section,
            section_progress: 0.0,
            total_progress: 0.0,
            rank_progress: 0.0,
            lap: 1,
            highest_lap_reached: 1,
            lap_sector_mask: 0,
            has_left_start: false,
            wrong_way_since_ms: None,
            wrong_way_time_ms: None,
            last_wrong_way_start_ms: None,
            last_wrong_way_end_ms: None,
            is_wrong_way: false,
        }
    }

    /// Clear all wrong-way timers & hysteresis state (used on kart respawn/reset).
    pub fn clear_wrong_way(&mut self) {
        self.wrong_way_since_ms = None;
        self.wrong_way_time_ms = None;
        self.last_wrong_way_start_ms = None;
        self.last_wrong_way_end_ms = None;
        self.is_wrong_way = false;
    }
}

#[derive(Debug, Clone, Default)]
pub struct CourseStepEvents {
    pub lap_changed: Option<(i32, i32)>,
    pub finished_race: bool,
    pub hit_black_plane: bool,
    /// Fired when movement segment crosses a native `ToRoadSection::tris2` out-of-track triangle (`0x77a00e`).
    pub hit_out_of_track_tri: bool,
    pub request_wrong_way_reset: bool,
    /// Fired on `rail:in:next` (`0x77a286` -> `0x82eca0` -> `0x67f420`) when entering a `name2="rail"` section.
    pub entered_rail: bool,
    /// Fired on `rail:out:next` (`0x77a1ca` -> `0x82ec75` -> `0x67f520`) when leaving a `name2="rail"` section.
    pub exited_rail: bool,
    /// Fired on `warpnext:in:next` (`0x82e4f0`): `Some((warp_sec_id, target_sec_id))`.
    pub entered_warpnext: Option<(usize, usize)>,
}

fn node_local_mat4(node: &ReNode) -> Mat4 {
    let r = mat3_from_row_major(&node.rot_3x3);
    let s = node.scale;
    Mat4::from_cols(
        (r.x_axis * s[0]).extend(0.0),
        (r.y_axis * s[1]).extend(0.0),
        (r.z_axis * s[2]).extend(0.0),
        Vec3::from_array(node.trans).extend(1.0),
    )
}

/// Recursively traverses `TrackContainer::scene` to find `ReCamera "warpnextcamera_cam"`
/// (`0x83a54a..0x83a61d`, `0x9b247c`) and extract its world-space pose & FOV.
fn find_warpnext_camera(obj: &ReObject, parent_world: Mat4) -> Option<WarpCameraRig> {
    match &obj.kind {
        ReObjectKind::ReCamera { node, f0, .. } => {
            let world = parent_world * node_local_mat4(node);
            if node.name.eq_ignore_ascii_case("warpnextcamera_cam")
                || node.name.to_ascii_lowercase().contains("warpnextcamera")
            {
                let eye = world.w_axis.truncate();
                // KartRider `ReCamera` uses the same basis as `DriveCameraman` (`col0 = left`,
                // `col1 = -look`, `col2 = up`): child `warpnextcamera_cam` rotates parent `warpnextcamera`
                // so `-world.y_axis` points straight down the ski-lift cable slope and `+world.z_axis` is up!
                let look_dir = (-world.y_axis.truncate()).normalize_or(Vec3::Y);
                let up = world.z_axis.truncate().normalize_or(Vec3::Z);
                let fov_deg = if f0.is_finite() && *f0 > 5.0 && *f0 < 150.0 {
                    *f0
                } else {
                    40.0
                };
                return Some(WarpCameraRig {
                    eye,
                    look_dir,
                    up,
                    fov_deg,
                });
            }
            for ch in &node.children {
                if let Some(found) = find_warpnext_camera(ch, world) {
                    return Some(found);
                }
            }
            None
        }
        ReObjectKind::Relement(node)
        | ReObjectKind::ReBillboard(node)
        | ReObjectKind::ReTriList { node, .. }
        | ReObjectKind::ReTriStrip { node, .. }
        | ReObjectKind::ReToonRigid { node, .. }
        | ReObjectKind::ReToonSkinned { node, .. } => {
            let world = parent_world * node_local_mat4(node);
            for ch in &node.children {
                if let Some(found) = find_warpnext_camera(ch, world) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

/// Zero-allocation `RailSplineSampler` backed by a `CourseGraph` anchored at a kart's current section.
pub struct CourseRailSampler<'a> {
    pub course: &'a CourseGraph,
    pub anchor_section: usize,
}

impl RailSplineSampler for CourseRailSampler<'_> {
    fn sample_rail(&self, kart_pos: Vec3, lookahead_m: f32) -> Option<RailSample> {
        self.course
            .sample_rail_from(self.anchor_section, kart_pos, lookahead_m)
    }
}

/// Recursively build a `<course>` XML node (ordered sequence of `<road>` and `<branch>` blocks)
/// matching `GoCourse::parseCourseXml` (`0x778370..0x7795b0`).
/// Returns `(entry_section_ids, exit_section_ids)` for this sub-course.
fn build_course_node(
    node: &ReXmlNode,
    roads: &HashMap<String, (u8, Vec<ToRoadSection>)>,
    sections: &mut Vec<CourseSection>,
) -> (Vec<usize>, Vec<usize>) {
    let mut first_entries: Vec<usize> = Vec::new();
    let mut prev_exits: Vec<usize> = Vec::new();

    for ch in &node.children {
        let (entries, exits) = if ch.name.eq_ignore_ascii_case("road") {
            build_road_slice(ch, roads, sections)
        } else if ch.name.eq_ignore_ascii_case("branch") {
            let mut b_entries = Vec::new();
            let mut b_exits = Vec::new();
            for sub in &ch.children {
                if sub.name.eq_ignore_ascii_case("course") {
                    let (se, sx) = build_course_node(sub, roads, sections);
                    b_entries.extend(se);
                    b_exits.extend(sx);
                } else if sub.name.eq_ignore_ascii_case("road") {
                    let (se, sx) = build_road_slice(sub, roads, sections);
                    b_entries.extend(se);
                    b_exits.extend(sx);
                }
            }
            (b_entries, b_exits)
        } else {
            continue;
        };

        if entries.is_empty() {
            continue;
        }
        if first_entries.is_empty() {
            first_entries = entries.clone();
        }
        for &pe in &prev_exits {
            for &ce in &entries {
                add_edge(sections, pe, ce, false);
            }
        }
        prev_exits = exits;
    }

    (first_entries, prev_exits)
}

/// Build a single `<road name="..." start="..." end="..." reverse="..." final="..."/>` slice.
fn build_road_slice(
    r: &ReXmlNode,
    roads: &HashMap<String, (u8, Vec<ToRoadSection>)>,
    sections: &mut Vec<CourseSection>,
) -> (Vec<usize>, Vec<usize>) {
    let rname = rexml_attr(r, "name").unwrap_or("");
    if rname.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let Some(&(flag, ref raw_secs)) = roads.get(rname) else {
        return (Vec::new(), Vec::new());
    };
    if raw_secs.is_empty() {
        return (Vec::new(), Vec::new());
    }

    let s_name = rexml_attr(r, "start").unwrap_or("");
    let e_name = rexml_attr(r, "end").unwrap_or("");
    let f_name = rexml_attr(r, "final").unwrap_or("");
    let rev = rexml_attr(r, "reverse")
        .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");

    let n = raw_secs.len();
    let start_i = if s_name.is_empty() {
        0
    } else {
        raw_secs
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(s_name))
            .unwrap_or(0)
    };
    // Exact fallback matching `GoCourse::parseCourseXml` (`0x77869e..0x7786ed`):
    // if `end` is omitted or absent, closed roads (`flag != 0`) wrap around to `start_i - 1`,
    // while open roads (`flag == 0`) stop at the last (or first if reversed) section.
    let end_fallback = if flag != 0 {
        if rev {
            (start_i + 1) % n
        } else {
            (start_i + n - 1) % n
        }
    } else if rev {
        0
    } else {
        n - 1
    };
    let end_i = if !e_name.is_empty() {
        raw_secs
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(e_name))
            .unwrap_or(end_fallback)
    } else {
        end_fallback
    };
    let final_i = if !f_name.is_empty() {
        raw_secs
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(f_name))
    } else if flag == 0 && e_name.eq_ignore_ascii_case("end") {
        Some(end_i)
    } else {
        None
    };

    let mut ids = Vec::new();
    let mut cur = start_i;
    for _ in 0..n {
        let new_id = sections.len();
        let is_final = final_i == Some(cur);
        sections.push(build_section(new_id, rname, cur, &raw_secs[cur], rev, is_final));
        ids.push(new_id);
        if cur == end_i {
            break;
        }
        cur = if rev {
            if cur == 0 { n - 1 } else { cur - 1 }
        } else {
            (cur + 1) % n
        };
    }

    for w in ids.windows(2) {
        add_edge(sections, w[0], w[1], false);
    }

    if let (Some(&first), Some(&last)) = (ids.first(), ids.last()) {
        (vec![first], vec![last])
    } else {
        (Vec::new(), Vec::new())
    }
}

fn add_edge(sections: &mut [CourseSection], from: usize, to: usize, is_finish: bool) {
    if !sections[from].nexts.contains(&to) {
        sections[from].nexts.push(to);
    }
    if !sections[to].prevs.contains(&from) {
        sections[to].prevs.push(from);
    }
    if is_finish && !sections[from].finish_targets.contains(&to) {
        sections[from].finish_targets.push(to);
    }
}

fn build_section(
    id: usize,
    road_name: &str,
    raw_index: usize,
    sec: &ToRoadSection,
    reverse: bool,
    is_final_portal: bool,
) -> CourseSection {
    let verts: Vec<Vec3> = sec.vertices.iter().map(|v| Vec3::from_array(*v)).collect();
    let mut portal_tris = Vec::new();
    let mut normal_sum = Vec3::ZERO;
    let mut center_sum = Vec3::ZERO;
    let mut center_cnt = 0usize;

    for &[i0, i1, i2] in &sec.tris1 {
        if let (Some(&a), Some(&b), Some(&c)) = (
            verts.get(i0 as usize),
            verts.get(i1 as usize),
            verts.get(i2 as usize),
        ) {
            portal_tris.push([a, b, c]);
            normal_sum += (b - a).cross(c - a);
            center_sum += a + b + c;
            center_cnt += 3;
        }
    }

    let n_wp = sec.vecs2.len();
    let indices: Vec<usize> = if reverse {
        (0..n_wp).rev().collect()
    } else {
        (0..n_wp).collect()
    };

    let waypoints: Vec<Vec3> = indices
        .iter()
        .map(|&i| Vec3::from_array(sec.vecs2[i]))
        .collect();
    let wp_ups: Vec<Vec3> = indices
        .iter()
        .map(|&i| {
            sec.vecs2_ups
                .get(i)
                .copied()
                .map(Vec3::from_array)
                .filter(|v| v.length_squared() > 1e-4)
                .map(|v| v.normalize())
                .unwrap_or(Vec3::Z)
        })
        .collect();

    let mut wp_dirs = Vec::with_capacity(waypoints.len());
    let mut total_len = 0.0f32;
    for k in 0..waypoints.len() {
        let raw_i = indices[k];
        if k + 1 < waypoints.len() {
            total_len += (waypoints[k + 1] - waypoints[k]).length();
        }
        let authored = sec
            .vecs2_dirs
            .get(raw_i)
            .copied()
            .map(Vec3::from_array)
            .map(|v| if reverse { -v } else { v })
            .filter(|v| v.length_squared() > 1e-4)
            .map(|v| v.normalize());
        let d = authored.unwrap_or_else(|| {
            if k + 1 < waypoints.len() {
                (waypoints[k + 1] - waypoints[k]).normalize_or_zero()
            } else if k > 0 {
                wp_dirs[k - 1]
            } else {
                Vec3::Y
            }
        });
        wp_dirs.push(d);
    }

    let portal_normal = if let Some(first_dir) = wp_dirs.first().copied().filter(|d| d.length_squared() > 0.01) {
        let mut n = normal_sum.normalize_or_zero();
        if n.length_squared() < 0.01 {
            first_dir
        } else {
            // Orient portal normal along forward spline tangent (`dot >= 0` -> forward crossing).
            if n.dot(first_dir) < 0.0 {
                n = -n;
            }
            n
        }
    } else {
        normal_sum.normalize_or_zero()
    };

    let portal_center = if center_cnt > 0 {
        center_sum / center_cnt as f32
    } else {
        waypoints.first().copied().unwrap_or(Vec3::ZERO)
    };

    let boost_ai_duration_ms = if let Some(pos) = sec.name.find("boostAI") {
        sec.name[pos + "boostAI".len()..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse::<u32>()
            .ok()
            .or(Some(3000))
    } else {
        None
    };

    CourseSection {
        id,
        road_name: road_name.to_string(),
        raw_index,
        reversed: reverse,
        name: sec.name.clone(),
        zone_tag: sec.name2.trim().to_string(),
        portal_tris,
        portal_normal,
        portal_center,
        waypoints,
        wp_dirs,
        wp_ups,
        length: total_len.max(0.5),
        cumulative_dist: 0.0,
        dist_to_finish: 0.0,
        nexts: Vec::new(),
        prevs: Vec::new(),
        finish_targets: Vec::new(),
        is_final_portal,
        boost_ai_duration_ms,
    }
}

fn project_onto_section(sec: &CourseSection, pos: Vec3) -> f32 {
    if sec.waypoints.is_empty() {
        return 0.0;
    }
    if sec.waypoints.len() == 1 {
        let d = (pos - sec.waypoints[0]).dot(sec.portal_normal);
        return d.clamp(0.0, sec.length);
    }
    let mut acc = 0.0f32;
    let mut best_dist_sq = f32::INFINITY;
    let mut best_s = 0.0f32;
    for i in 0..sec.waypoints.len() - 1 {
        let a = sec.waypoints[i];
        let b = sec.waypoints[i + 1];
        let ab = b - a;
        let ab_len_sq = ab.length_squared();
        let ab_len = ab_len_sq.sqrt();
        let t = if ab_len_sq > 1e-6 {
            ((pos - a).dot(ab) / ab_len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let proj = a + ab * t;
        let d_sq = (pos - proj).length_squared();
        if d_sq < best_dist_sq {
            best_dist_sq = d_sq;
            best_s = acc + ab_len * t;
        }
        acc += ab_len;
    }
    best_s.clamp(0.0, sec.length)
}

fn sample_polyline_full(
    pts: &[Vec3],
    dirs: &[Vec3],
    ups: &[Vec3],
    fallback_dir: Vec3,
    s: f32,
) -> (Vec3, Vec3, Vec3) {
    if pts.is_empty() {
        return (Vec3::ZERO, fallback_dir, Vec3::Z);
    }
    if pts.len() == 1 {
        let d = dirs.first().copied().unwrap_or(fallback_dir);
        let u = ups.first().copied().unwrap_or(Vec3::Z);
        return (pts[0], d, u);
    }
    let mut acc = 0.0f32;
    for i in 0..pts.len() - 1 {
        let a = pts[i];
        let b = pts[i + 1];
        let seg = b - a;
        let seg_len = seg.length();
        if acc + seg_len >= s || i + 2 == pts.len() {
            let t = if seg_len > 1e-5 {
                ((s - acc) / seg_len).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let p = a.lerp(b, t);
            let d = if seg_len > 1e-5 {
                seg / seg_len
            } else {
                dirs.get(i).copied().unwrap_or(fallback_dir)
            };
            let u0 = ups.get(i).copied().unwrap_or(Vec3::Z);
            let u1 = ups.get(i + 1).copied().unwrap_or(u0);
            let u = u0.lerp(u1, t).normalize_or(Vec3::Z);
            return (p, d, u);
        }
        acc += seg_len;
    }
    let last_p = *pts.last().unwrap_or(&Vec3::ZERO);
    let last_d = dirs.last().copied().unwrap_or(fallback_dir);
    let last_u = ups.last().copied().unwrap_or(Vec3::Z);
    (last_p, last_d, last_u)
}

fn sample_polyline(
    pts: &[Vec3],
    dirs: &[Vec3],
    fallback_dir: Vec3,
    s: f32,
) -> (Vec3, Vec3) {
    if pts.is_empty() {
        return (Vec3::ZERO, fallback_dir);
    }
    if pts.len() == 1 {
        return (pts[0], dirs.first().copied().unwrap_or(fallback_dir));
    }
    let mut acc = 0.0f32;
    for i in 0..pts.len() - 1 {
        let a = pts[i];
        let b = pts[i + 1];
        let seg = b - a;
        let seg_len = seg.length();
        if acc + seg_len >= s || i + 2 == pts.len() {
            let t = if seg_len > 1e-5 {
                ((s - acc) / seg_len).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let p = a.lerp(b, t);
            let d = if seg_len > 1e-5 {
                seg / seg_len
            } else {
                dirs.get(i).copied().unwrap_or(fallback_dir)
            };
            return (p, d);
        }
        acc += seg_len;
    }
    (
        *pts.last().unwrap(),
        dirs.last().copied().unwrap_or(fallback_dir),
    )
}

fn segment_intersects_tri_expanded(
    orig: Vec3,
    dir: Vec3,
    max_t: f32,
    tri: [Vec3; 3],
    margin: f32,
) -> bool {
    let center = (tri[0] + tri[1] + tri[2]) / 3.0;
    let expand = |p: Vec3| center + (p - center) * (1.0 + margin / (p - center).length().max(1.0));
    let a = expand(tri[0]);
    let b = expand(tri[1]);
    let c = expand(tri[2]);
    let e1 = b - a;
    let e2 = c - a;
    let pvec = dir.cross(e2);
    let det = e1.dot(pvec);
    if det.abs() < 1e-6 {
        return false;
    }
    let inv_det = 1.0 / det;
    let tvec = orig - a;
    let u = tvec.dot(pvec) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let qvec = tvec.cross(e1);
    let v = dir.dot(qvec) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let t = e2.dot(qvec) * inv_det;
    t >= -0.05 && t <= max_t + 0.05
}

fn find_rexml<'a>(node: &'a ReXmlNode, name: &str) -> Option<&'a ReXmlNode> {
    if node.name.eq_ignore_ascii_case(name) {
        return Some(node);
    }
    for c in &node.children {
        if let Some(hit) = find_rexml(c, name) {
            return Some(hit);
        }
    }
    None
}

fn rexml_attr<'a>(node: &'a ReXmlNode, key: &str) -> Option<&'a str> {
    node.attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

/// Closest point on polyline `pts` to `target`, returning `(seg_idx, t, closest_pt, dist)`.
fn closest_point_on_polyline(pts: &[Vec3], target: Vec3) -> (usize, f32, Vec3, f32) {
    if pts.is_empty() {
        return (0, 0.0, target, f32::INFINITY);
    }
    if pts.len() == 1 {
        return (0, 0.0, pts[0], pts[0].distance(target));
    }
    let mut best_i = 0usize;
    let mut best_t = 0.0f32;
    let mut best_pt = pts[0];
    let mut best_d2 = f32::INFINITY;
    for i in 0..pts.len() - 1 {
        let a = pts[i];
        let b = pts[i + 1];
        let ab = b - a;
        let len_sq = ab.length_squared();
        let t = if len_sq > 1e-6 {
            ((target - a).dot(ab) / len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let p = a + ab * t;
        let d2 = p.distance_squared(target);
        if d2 < best_d2 {
            best_d2 = d2;
            best_i = i;
            best_t = t;
            best_pt = p;
        }
    }
    (best_i, best_t, best_pt, best_d2.sqrt())
}

fn truncate_polyline_at(pts: &[Vec3], seg_idx: usize, best_pt: Vec3) -> Vec<Vec3> {
    if pts.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(seg_idx + 2);
    for &p in pts.iter().take(seg_idx + 1) {
        out.push(p);
    }
    if out.last().is_none_or(|l| l.distance_squared(best_pt) > 0.04) {
        out.push(best_pt);
    }
    out
}

fn raw_section_pts(sec: &ToRoadSection, reversed: bool) -> Vec<Vec3> {
    if reversed {
        sec.vecs2.iter().rev().map(|v| Vec3::from_array(*v)).collect()
    } else {
        sec.vecs2.iter().map(|v| Vec3::from_array(*v)).collect()
    }
}

/// Builds a C1-smooth, overshoot-trimmed, gap-bridged continuous centerline path for AI karts
/// directly from `<course>` sections + raw `ToRoad` continuation/auxiliary geometry.
fn build_ai_path(
    sections: &[CourseSection],
    start_section: usize,
    total_laps: i32,
    roads: &HashMap<String, (u8, Vec<ToRoadSection>)>,
) -> AiPath {
    if sections.is_empty() {
        return AiPath::default();
    }

    // 1) Walk primary section order from `start_section`.
    let mut seq: Vec<usize> = Vec::with_capacity(sections.len());
    let mut visited: HashSet<usize> = HashSet::with_capacity(sections.len());
    let mut is_closed_loop = false;
    let mut cur = start_section.min(sections.len() - 1);

    for _ in 0..=sections.len() {
        if !visited.insert(cur) {
            break;
        }
        seq.push(cur);

        // On 1-lap point-to-point tracks (`world_R01`, `forest_R04`, `mine_R01`, etc.),
        // `is_final_portal` marks the finish line — do NOT follow post-finish wrap sections!
        if sections[cur].is_final_portal && total_laps <= 1 {
            is_closed_loop = false;
            break;
        }

        let sec = &sections[cur];
        if sec.nexts.is_empty() {
            is_closed_loop = false;
            break;
        }

        let cur_end = sec.waypoints.last().copied().unwrap_or(sec.portal_center);
        // Prefer an unvisited next section whose start is closest to `cur_end` (clean branch choice).
        let chosen = if sec.nexts.len() == 1 {
            sec.nexts[0]
        } else {
            sec.nexts
                .iter()
                .copied()
                .filter(|&n| !visited.contains(&n) && !sec.finish_targets.contains(&n))
                .min_by(|&a, &b| {
                    let pa = sections[a].waypoints.first().copied().unwrap_or(sections[a].portal_center);
                    let pb = sections[b].waypoints.first().copied().unwrap_or(sections[b].portal_center);
                    pa.distance_squared(cur_end)
                        .partial_cmp(&pb.distance_squared(cur_end))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(sec.nexts[0])
        };

        let is_wrap_edge = sec.finish_targets.contains(&chosen) || chosen == start_section;
        if is_wrap_edge {
            let start_pt = sections[start_section]
                .waypoints
                .first()
                .copied()
                .unwrap_or(sections[start_section].portal_center);
            let wrap_gap = cur_end.distance(start_pt);
            // If this is a 1-lap point-to-point track whose finish line is far from start, keep open.
            is_closed_loop = !(total_laps <= 1 && wrap_gap > 120.0);
            break;
        }

        // Guard against malformed `<road end="end2" final="end"/>` where `end2` wraps back to start
        // on a 1-lap track even if `is_final_portal` wasn't matched cleanly.
        let nxt_start = sections[chosen]
            .waypoints
            .first()
            .copied()
            .unwrap_or(sections[chosen].portal_center);
        let start_pt = sections[start_section]
            .waypoints
            .first()
            .copied()
            .unwrap_or(sections[start_section].portal_center);
        if total_laps <= 1
            && seq.len() > sections.len() / 2
            && cur_end.distance(nxt_start) > 400.0
            && nxt_start.distance(start_pt) < 80.0
        {
            is_closed_loop = false;
            break;
        }

        cur = chosen;
    }

    if seq.is_empty() {
        return AiPath::default();
    }

    // Raw node tagged with source course section metadata & anchor flag.
    #[derive(Clone)]
    struct RawNode {
        pos: Vec3,
        section_id: usize,
        section_progress: f32,
        boost_ai_duration_ms: Option<u32>,
        is_warp_next: bool,
        pinned: bool,
    }

    let mut raw_nodes: Vec<RawNode> = Vec::with_capacity(seq.len() * 6);
    let push_pt = |nodes: &mut Vec<RawNode>,
                   pos: Vec3,
                   section_id: usize,
                   section_progress: f32,
                   boost_ai_duration_ms: Option<u32>,
                   pinned: bool| {
        if let Some(last) = nodes.last() {
            if !last.is_warp_next && last.pos.distance_squared(pos) < 0.09 {
                return;
            }
        }
        nodes.push(RawNode {
            pos,
            section_id,
            section_progress,
            boost_ai_duration_ms,
            is_warp_next: false,
            pinned,
        });
    };

    for idx in 0..seq.len() {
        let u_id = seq[idx];
        let sec_u = &sections[u_id];
        let v_id_opt = if idx + 1 < seq.len() {
            Some(seq[idx + 1])
        } else if is_closed_loop {
            Some(seq[0])
        } else {
            None
        };
        let v_start_opt = v_id_opt.map(|vid| {
            sections[vid]
                .waypoints
                .first()
                .copied()
                .unwrap_or(sections[vid].portal_center)
        });
        let v_dir_opt = v_id_opt.map(|vid| {
            sections[vid]
                .wp_dirs
                .first()
                .copied()
                .unwrap_or(sections[vid].portal_normal)
                .normalize_or(Vec3::Y)
        });

        let mut u_pts = if sec_u.waypoints.is_empty() {
            vec![sec_u.portal_center]
        } else {
            sec_u.waypoints.clone()
        };

        // (A) Overshoot trim: if `sec_u` is a long multi-waypoint section (e.g. `forest_R04` sec 8
        //     `"end01"`, len=1193m) whose earlier waypoint sits right at the junction into `sec_v`,
        //     truncate `u_pts` right at its closest approach to `v_start`!
        if idx > 0 {
            if let Some(v_start) = v_start_opt {
                if u_pts.len() >= 2 {
                    let end_d = u_pts.last().copied().unwrap().distance(v_start);
                    if end_d > 15.0 {
                        let (seg_i, _, best_pt, best_d) = closest_point_on_polyline(&u_pts, v_start);
                        if best_d + 10.0 < end_d {
                            u_pts = truncate_polyline_at(&u_pts, seg_i, best_pt);
                        }
                    }
                }
            }
        }

        // Emit `u_pts` with true local `section_progress`.
        let mut local_s = 0.0f32;
        for (k, &p) in u_pts.iter().enumerate() {
            if k > 0 {
                local_s += (p - u_pts[k - 1]).length();
            }
            let pinned = idx == 0 && k == 0;
            push_pt(
                &mut raw_nodes,
                p,
                u_id,
                local_s.min(sec_u.length),
                sec_u.boost_ai_duration_ms,
                pinned,
            );
        }

        // (B) Gap bridging between `cur_end` and `v_start`!
        let (Some(v_start), Some(v_dir)) = (v_start_opt, v_dir_opt) else {
            continue;
        };
        let mut cur_end = raw_nodes
            .last()
            .map(|n| n.pos)
            .unwrap_or_else(|| u_pts.last().copied().unwrap_or(sec_u.portal_center));
        let mut cur_dir = if raw_nodes.len() >= 2 {
            (raw_nodes[raw_nodes.len() - 1].pos - raw_nodes[raw_nodes.len() - 2].pos)
                .normalize_or(sec_u.portal_normal)
        } else {
            sec_u.wp_dirs.last().copied().unwrap_or(sec_u.portal_normal)
        };

        // Try 1: Follow continuation raw sections of `sec_u.road_name` (fixes `village_R01`
        // `highin -> icinstart`, `highend -> icoutstart`, `icoutend -> highout` cleanly along
        // the ACTUAL shipped `ToRoad` asphalt centerline!).
        if cur_end.distance(v_start) > 2.5 {
            if let Some(&(flag, ref raw_secs)) = roads.get(&sec_u.road_name) {
                let n = raw_secs.len();
                if n > 1 {
                    let step_dir: isize = if sec_u.reversed { -1 } else { 1 };
                    let mut r_idx = sec_u.raw_index as isize;
                    for _ in 0..6 {
                        let next_i = r_idx + step_dir;
                        let valid_i = if flag != 0 {
                            next_i.rem_euclid(n as isize) as usize
                        } else if next_i >= 0 && (next_i as usize) < n {
                            next_i as usize
                        } else {
                            break;
                        };
                        r_idx = valid_i as isize;
                        let cand_pts = raw_section_pts(&raw_secs[valid_i], sec_u.reversed);
                        if cand_pts.is_empty() {
                            break;
                        }
                        if cand_pts[0].distance(cur_end) > 18.0 {
                            break;
                        }
                        let cur_d = cur_end.distance(v_start);
                        let (seg_i, _, best_pt, best_d) =
                            closest_point_on_polyline(&cand_pts, v_start);
                        if best_d + 2.5 >= cur_d {
                            break;
                        }
                        let end_d = cand_pts.last().copied().unwrap().distance(v_start);
                        let (emit, stop_here) = if best_d + 2.0 < end_d || best_d < 8.0 {
                            (truncate_polyline_at(&cand_pts, seg_i, best_pt), true)
                        } else {
                            (cand_pts, false)
                        };
                        for &p in &emit {
                            push_pt(&mut raw_nodes, p, u_id, sec_u.length, None, false);
                        }
                        if raw_nodes.len() >= 2 {
                            cur_end = raw_nodes.last().unwrap().pos;
                            cur_dir = (cur_end - raw_nodes[raw_nodes.len() - 2].pos)
                                .normalize_or(cur_dir);
                        }
                        if stop_here || cur_end.distance(v_start) <= 3.0 {
                            break;
                        }
                    }
                }
            }
        }

        // Try 2: Follow auxiliary / unlisted `ToRoad` sections (e.g. `ice_R01` ice tunnels
        // `RoadObj02/04/08/10/11` connecting `RoadObj01` to `RoadObj16`).
        if cur_end.distance(v_start) > 30.0 {
            for _ in 0..4 {
                let cur_d = cur_end.distance(v_start);
                if cur_d <= 25.0 {
                    break;
                }
                let mut best_chain: Option<(f32, Vec<Vec3>)> = None;
                for (_, raw_secs) in roads.values() {
                    for rs in raw_secs {
                        if rs.vecs2.len() < 2 {
                            continue;
                        }
                        for rev in [false, true] {
                            let pts = raw_section_pts(rs, rev);
                            if pts[0].distance(cur_end) > 38.0 {
                                continue;
                            }
                            let (seg_i, _, best_pt, best_d) =
                                closest_point_on_polyline(&pts, v_start);
                            let gain = cur_d - best_d;
                            if gain > 16.0 {
                                let trimmed = truncate_polyline_at(&pts, seg_i, best_pt);
                                if best_chain.as_ref().is_none_or(|(g, _)| gain > *g) {
                                    best_chain = Some((gain, trimmed));
                                }
                            }
                        }
                    }
                }
                let Some((_, chain_pts)) = best_chain else {
                    break;
                };
                for &p in &chain_pts {
                    push_pt(&mut raw_nodes, p, u_id, sec_u.length, None, false);
                }
                if raw_nodes.len() >= 2 {
                    cur_end = raw_nodes.last().unwrap().pos;
                    cur_dir = (cur_end - raw_nodes[raw_nodes.len() - 2].pos).normalize_or(cur_dir);
                }
            }
        }

        // Try 3: Smooth tangent-matched Cubic Hermite bridge for all remaining drivable gaps
        // (`2.5m..=350m`, e.g. on-ramp curves, lane merges, jump gaps).
        let rem_gap = cur_end.distance(v_start);
        let rem_dz = (v_start.z - cur_end.z).abs();
        if rem_gap > 2.5 {
            if rem_gap <= 350.0 && (rem_dz <= 95.0 || rem_gap <= 150.0) {
                let steps = ((rem_gap / 4.0).ceil() as usize).clamp(2, 90);
                let h = (rem_gap * 0.42).clamp(2.0, 48.0);
                let m0 = cur_dir.normalize_or((v_start - cur_end).normalize_or(Vec3::Y)) * h;
                let m1 = v_dir.normalize_or((v_start - cur_end).normalize_or(Vec3::Y)) * h;
                for st in 1..steps {
                    let t = st as f32 / steps as f32;
                    let t2 = t * t;
                    let t3 = t2 * t;
                    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
                    let h10 = t3 - 2.0 * t2 + t;
                    let h01 = -2.0 * t3 + 3.0 * t2;
                    let h11 = t3 - t2;
                    let p = cur_end * h00 + m0 * h10 + v_start * h01 + m1 * h11;
                    push_pt(&mut raw_nodes, p, u_id, sec_u.length, None, false);
                }
            } else if let Some(last) = raw_nodes.last_mut() {
                // Authentic cross-map / vertical warp gate (e.g. `ice_R01` 522m vertical ski lift).
                last.is_warp_next = true;
                last.pinned = true;
            }
        }
    }

    if raw_nodes.len() < 2 {
        let p = sections[start_section]
            .waypoints
            .first()
            .copied()
            .unwrap_or(sections[start_section].portal_center);
        let t = sections[start_section].portal_normal.normalize_or(Vec3::Y);
        return AiPath {
            samples: vec![AiPathSample {
                pos: p,
                tangent: t,
                cum_s: 0.0,
                section_id: start_section,
                section_progress: 0.0,
                boost_ai_duration_ms: None,
                is_warp_next: false,
            }],
            total_length: 0.0,
            is_closed_loop: false,
        };
    }

    // 2) Uniformly resample at ~4.0m intervals (preserving exact warp portals & pinned anchors).
    let mut dense: Vec<RawNode> = Vec::with_capacity(raw_nodes.len() * 2);
    let n_raw = raw_nodes.len();
    let seg_count = if is_closed_loop { n_raw } else { n_raw - 1 };
    for i in 0..seg_count {
        let a = &raw_nodes[i];
        let b = &raw_nodes[(i + 1) % n_raw];
        dense.push(a.clone());
        if a.is_warp_next {
            continue;
        }
        let d = a.pos.distance(b.pos);
        if d > 5.0 {
            let sub = ((d / 4.0).ceil() as usize).clamp(2, 600);
            for k in 1..sub {
                let t = k as f32 / sub as f32;
                let pos = a.pos.lerp(b.pos, t);
                let sp = if a.section_id == b.section_id {
                    a.section_progress + (b.section_progress - a.section_progress) * t
                } else {
                    a.section_progress
                };
                dense.push(RawNode {
                    pos,
                    section_id: a.section_id,
                    section_progress: sp,
                    boost_ai_duration_ms: a.boost_ai_duration_ms,
                    is_warp_next: false,
                    pinned: false,
                });
            }
        }
    }
    if !is_closed_loop {
        dense.push(raw_nodes.last().unwrap().clone());
    }

    // 3) 2-pass gentle corner filleting (smooths sharp polygonal vertices without pulling off-road).
    let m = dense.len();
    if m >= 4 {
        for _ in 0..2 {
            let prev_pos: Vec<Vec3> = dense.iter().map(|n| n.pos).collect();
            for i in 0..m {
                if dense[i].pinned || dense[i].is_warp_next {
                    continue;
                }
                if !is_closed_loop && (i == 0 || i + 1 == m) {
                    continue;
                }
                let pi = if i == 0 { m - 1 } else { i - 1 };
                let ni = (i + 1) % m;
                if dense[pi].is_warp_next {
                    continue;
                }
                let a = prev_pos[pi];
                let b = prev_pos[i];
                let c = prev_pos[ni];
                // Only smooth smooth-spacing local triples (never pull across steep ramps/cliffs).
                if a.distance(b) < 12.0 && b.distance(c) < 12.0 && (a.z - c.z).abs() < 4.0 {
                    let smoothed = a * 0.20 + b * 0.60 + c * 0.20;
                    // Bound displacement so smoothed centerline stays strictly inside road asphalt!
                    let delta = smoothed - b;
                    let clamped = if delta.length() > 1.2 {
                        b + delta.normalize() * 1.2
                    } else {
                        smoothed
                    };
                    dense[i].pos = clamped;
                }
            }
        }
    }

    // 4) Build final `AiPathSample` table with exact cumulative arc length & unit tangents.
    let mut samples: Vec<AiPathSample> = Vec::with_capacity(m);
    let mut cum_s = 0.0f32;
    for i in 0..m {
        if i > 0 && !dense[i - 1].is_warp_next {
            cum_s += dense[i].pos.distance(dense[i - 1].pos);
        } else if i > 0 && dense[i - 1].is_warp_next {
            // Tiny 0.5m arc-length step across an intentional warp portal.
            cum_s += 0.5;
        }
        let dir = if dense[i].is_warp_next {
            if i > 0 {
                (dense[i].pos - dense[i - 1].pos).normalize_or(Vec3::Y)
            } else {
                Vec3::Y
            }
        } else if i + 1 < m {
            (dense[i + 1].pos - dense[i].pos).normalize_or(Vec3::Y)
        } else if is_closed_loop {
            (dense[0].pos - dense[i].pos).normalize_or(Vec3::Y)
        } else if i > 0 {
            (dense[i].pos - dense[i - 1].pos).normalize_or(Vec3::Y)
        } else {
            Vec3::Y
        };
        samples.push(AiPathSample {
            pos: dense[i].pos,
            tangent: dir,
            cum_s,
            section_id: dense[i].section_id,
            section_progress: dense[i].section_progress,
            boost_ai_duration_ms: dense[i].boost_ai_duration_ms,
            is_warp_next: dense[i].is_warp_next,
        });
    }
    let total_length = if is_closed_loop && m >= 2 && !dense[m - 1].is_warp_next {
        cum_s + dense[0].pos.distance(dense[m - 1].pos)
    } else {
        cum_s
    };

    AiPath {
        samples,
        total_length,
        is_closed_loop,
    }
}

/// One physical check-point arch (two posts with a banner across the road), in world space.
///
/// The kart must drive forward through the segment `a..b` (between the posts) to pass it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArchGate {
    /// Ground-level post positions (ends of the crossing segment).
    pub a: Vec3,
    pub b: Vec3,
    /// Midpoint of the arch (HUD arrow target).
    pub center: Vec3,
    /// Course travel direction at the arch.
    pub forward: Vec3,
    /// Distance along the primary loop of the arch (ordering + "drove past it" detection).
    pub dist_m: f32,
}

impl ArchGate {
    /// True if the planar move `from -> to` passes forward through the arch between its posts.
    pub fn crossed_by(&self, from: Vec3, to: Vec3) -> bool {
        let fwd = Vec3::new(self.forward.x, self.forward.y, 0.0);
        if (to - from).dot(fwd) <= 0.0 {
            return false;
        }
        segments_intersect_2d(from, to, self.a, self.b)
    }
}

fn segments_intersect_2d(p0: Vec3, p1: Vec3, q0: Vec3, q1: Vec3) -> bool {
    let cross = |o: Vec3, a: Vec3, b: Vec3| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let d1 = cross(q0, q1, p0);
    let d2 = cross(q0, q1, p1);
    let d3 = cross(p0, p1, q0);
    let d4 = cross(p0, p1, q1);
    (d1 > 0.0) != (d2 > 0.0) && (d3 > 0.0) != (d4 > 0.0)
}

/// Banner textures of the check-point arches (`ice_C001` 连续过弯练习: orange/black checkered
/// `ad14` / `ad16` banners hung between `stick02` posts).
const ARCH_POST_TEXTURE: &str = "stick02";
const ARCH_BANNER_TEXTURES: [&str; 2] = ["ad14", "ad16"];
/// Plausible span between an arch's two posts (world units): the downhill slalom gates are ~22 apart,
/// the checkered banner arches in the curves ~45-55.
const ARCH_MIN_SPAN: f32 = 12.0;
const ARCH_MAX_SPAN: f32 = 100.0;
/// The two posts of one arch sit at almost the same distance along the course.
const ARCH_MAX_POST_DIST_DELTA: f32 = 25.0;
/// Vertices closer than this (planar) belong to the same post.
const ARCH_POST_CLUSTER_RADIUS: f32 = 6.0;
/// A post is a tall thin pole: ignore flat or wide clusters (banner cloth, ropes).
const ARCH_POST_MIN_HEIGHT: f32 = 8.0;
const ARCH_POST_MAX_WIDTH: f32 = 12.0;
/// An arch must stand over the course: its centre within this planar distance of the centreline.
const ARCH_MAX_CENTERLINE_DIST: f32 = 30.0;

impl CourseGraph {
    /// Finds the check-point arches placed in the track scene (posts + banner meshes sharing one
    /// object name, e.g. `Object10@s0` `stick02` + `Object10@s1` `ad14`), ordered along the course.
    ///
    /// Positions come straight from the track geometry, so no per-exam fractions are needed.
    pub fn collect_arch_gates(&self, root: &ReObject) -> Vec<ArchGate> {
        let ReObjectKind::TrackContainer { scene, objects, .. } = &root.kind else {
            return Vec::new();
        };
        // base object name -> (all textures, post vertices in world space)
        let mut groups: HashMap<String, (HashSet<String>, Vec<Vec3>)> = HashMap::new();
        collect_mesh_groups(scene, Mat4::IDENTITY, &mut groups);
        for o in objects {
            collect_mesh_groups(o, Mat4::IDENTITY, &mut groups);
        }

        let mut gates = Vec::new();
        for (tex, verts) in groups.values() {
            let is_arch = tex.contains(ARCH_POST_TEXTURE)
                && ARCH_BANNER_TEXTURES.iter().any(|t| tex.contains(*t));
            if !is_arch || verts.len() < 2 {
                continue;
            }
            // One object can hold many arches in a single merged mesh (the downhill `p02` slalom
            // gates are 9 arches in one mesh), so split the post geometry into individual posts by
            // planar proximity, then pair posts that stand across the course from each other.
            let posts = cluster_posts(verts);
            let mut used = vec![false; posts.len()];
            let projected: Vec<Option<(f32, f32, Vec3)>> =
                posts.iter().map(|p| self.project_to_course(*p)).collect();
            for i in 0..posts.len() {
                if used[i] {
                    continue;
                }
                let Some((di, _, _)) = projected[i] else {
                    continue;
                };
                let mut best: Option<(usize, f32)> = None;
                for j in 0..posts.len() {
                    if j == i || used[j] {
                        continue;
                    }
                    let Some((dj, _, _)) = projected[j] else {
                        continue;
                    };
                    let span = (posts[j] - posts[i]).truncate().length();
                    if !(ARCH_MIN_SPAN..=ARCH_MAX_SPAN).contains(&span) || (dj - di).abs() > ARCH_MAX_POST_DIST_DELTA {
                        continue;
                    }
                    if best.is_none_or(|b| span < b.1) {
                        best = Some((j, span));
                    }
                }
                let Some((j, _)) = best else {
                    continue;
                };
                let (a, b) = (posts[i], posts[j]);
                let center = (a + b) * 0.5;
                let Some((dist_m, planar_dist, forward)) = self.project_to_course(center) else {
                    continue;
                };
                if planar_dist > ARCH_MAX_CENTERLINE_DIST {
                    continue;
                }
                used[i] = true;
                used[j] = true;
                gates.push(ArchGate {
                    a,
                    b,
                    center,
                    forward,
                    dist_m,
                });
            }
        }
        gates.sort_by(|x, y| x.dist_m.total_cmp(&y.dist_m));
        gates
    }

    /// Synthesizes arches perpendicular to the course at the given loop fractions (legacy configs
    /// that only declare `gateProgress`).
    pub fn arch_gates_at_fractions(&self, fractions: &[f32], half_width: f32) -> Vec<ArchGate> {
        let mut out: Vec<ArchGate> = fractions
            .iter()
            .filter_map(|f| {
                let d = f.clamp(0.0, 1.0) * self.primary_loop_length;
                let (sec, s) = self.locate_dist_in_lap(d)?;
                let (p, dir) = self.sample_section_at(sec, s);
                let fwd = Vec3::new(dir.x, dir.y, 0.0).normalize_or(Vec3::X);
                let side = Vec3::new(-fwd.y, fwd.x, 0.0);
                Some(ArchGate {
                    a: p - side * half_width,
                    b: p + side * half_width,
                    center: p,
                    forward: fwd,
                    dist_m: d,
                })
            })
            .collect();
        out.sort_by(|x, y| x.dist_m.total_cmp(&y.dist_m));
        out
    }

    /// `(section, local_s)` at distance `d` along the primary loop.
    fn locate_dist_in_lap(&self, d: f32) -> Option<(usize, f32)> {
        self.sections
            .iter()
            .enumerate()
            .filter(|(_, s)| d >= s.cumulative_dist && d <= s.cumulative_dist + s.length)
            .map(|(i, s)| (i, d - s.cumulative_dist))
            .next()
    }

    /// Nearest course point to `p` (planar): `(distance along loop, planar distance, direction)`.
    fn project_to_course(&self, p: Vec3) -> Option<(f32, f32, Vec3)> {
        let mut best: Option<(f32, f32, Vec3)> = None;
        for (i, sec) in self.sections.iter().enumerate() {
            let mut s = 0.0f32;
            loop {
                let (q, dir) = self.sample_section_at(i, s);
                let d = Vec3::new(q.x - p.x, q.y - p.y, 0.0).length();
                if best.is_none_or(|b| d < b.1) {
                    let fwd = Vec3::new(dir.x, dir.y, 0.0).normalize_or(Vec3::X);
                    best = Some((sec.cumulative_dist + s, d, fwd));
                }
                if s >= sec.length {
                    break;
                }
                s = (s + 1.0).min(sec.length);
            }
        }
        best
    }
}

/// Splits post vertices into individual posts (planar single-link clustering) and returns each tall,
/// thin post's ground point.
fn cluster_posts(verts: &[Vec3]) -> Vec<Vec3> {
    let mut clusters: Vec<Vec<Vec3>> = Vec::new();
    for v in verts {
        let near = |c: &Vec<Vec3>| {
            c.iter()
                .any(|q| (q.truncate() - v.truncate()).length() < ARCH_POST_CLUSTER_RADIUS)
        };
        let hits: Vec<usize> = clusters
            .iter()
            .enumerate()
            .filter(|(_, c)| near(c))
            .map(|(i, _)| i)
            .collect();
        match hits.split_first() {
            None => clusters.push(vec![*v]),
            Some((&first, rest)) => {
                clusters[first].push(*v);
                for &h in rest.iter().rev() {
                    let merged = clusters.remove(h);
                    clusters[first].extend(merged);
                }
            }
        }
    }
    clusters
        .iter()
        .filter_map(|c| {
            let lo = c.iter().fold(Vec3::splat(f32::MAX), |a, v| a.min(*v));
            let hi = c.iter().fold(Vec3::splat(f32::MIN), |a, v| a.max(*v));
            let size = hi - lo;
            (size.z >= ARCH_POST_MIN_HEIGHT && size.x.max(size.y) <= ARCH_POST_MAX_WIDTH)
                .then(|| Vec3::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, lo.z))
        })
        .collect()
}

fn base_object_name(name: &str) -> &str {
    match name.rfind('@') {
        Some(i) if name[i + 1..].starts_with('s') => &name[..i],
        _ => name,
    }
}

fn collect_mesh_groups(
    obj: &ReObject,
    parent_world: Mat4,
    groups: &mut HashMap<String, (HashSet<String>, Vec<Vec3>)>,
) {
    let (node, mesh) = match &obj.kind {
        ReObjectKind::Relement(n) | ReObjectKind::ReBillboard(n) => (n, None),
        ReObjectKind::ReToonRigid { node, .. } | ReObjectKind::ReToonSkinned { node, .. } => {
            (node, None)
        }
        ReObjectKind::ReTriList { node, mesh } | ReObjectKind::ReTriStrip { node, mesh } => {
            (node, Some(mesh))
        }
        _ => return,
    };
    let world = parent_world * node_local_mat4(node);
    if let Some(mesh) = mesh {
        let textures: Vec<String> = node
            .properties
            .iter()
            .flatten()
            .filter_map(|p| match &p.kind {
                ReObjectKind::TexProperty(t) => t.texture_name.clone(),
                _ => None,
            })
            .collect();
        if !textures.is_empty() {
            let entry = groups
                .entry(base_object_name(&node.name).to_string())
                .or_default();
            if textures.iter().any(|t| t == ARCH_POST_TEXTURE) {
                entry.1.extend(
                    mesh.positions
                        .iter()
                        .map(|v| world.transform_point3(Vec3::from_array(*v))),
                );
            }
            entry.0.extend(textures);
        }
    }
    for ch in &node.children {
        collect_mesh_groups(ch, world, groups);
    }
}

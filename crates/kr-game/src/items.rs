//! Item system: probabilities (`itemProb_*.bml`), item configs (`item/*/item.bml`),
//! world item cubes (`ToItemCube`), active hazards & targeted item resolution.

use std::collections::HashMap;

use glam::Vec3;
use kr_rho::reobject::{ReObject, ReObjectKind};
use kr_rho::{BinXmlNode, Vfs};

use crate::course::decode_xml_text;

/// Canonical KartRider item kinds (mapping `.bml` `idx` and names).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemKind {
    Cloud,      // idx 0
    Devil,      // idx 2
    Ufo,        // idx 3
    WaterFly,   // idx 4
    Magnet,     // idx 5
    Booster,    // idx 6
    Rocket,     // idx 7
    Banana,     // idx 8
    WaterBomb,  // idx 9
    Shield,     // idx 10
    Angel,      // idx 11
    Emp,        // idx 12
    TimeBomb,   // idx 13
}

impl ItemKind {
    pub fn from_bml_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "cloud" | "darkcloud" => Some(Self::Cloud),
            "devil" | "newdevil" => Some(Self::Devil),
            "ufo" | "areaufo" | "movingufo" => Some(Self::Ufo),
            "waterfly" => Some(Self::WaterFly),
            "magnet" | "supermag" => Some(Self::Magnet),
            "booster" => Some(Self::Booster),
            "rocket" | "goldrocket" | "cokerocket" => Some(Self::Rocket),
            "banana" | "mine" => Some(Self::Banana),
            "waterbomb" | "cokebomb" | "snowbomb" | "infectedbomb" | "piratebomb" => {
                Some(Self::WaterBomb)
            }
            "shield" | "goldshield" | "supershield" => Some(Self::Shield),
            "angel" => Some(Self::Angel),
            "emp" => Some(Self::Emp),
            "timebomb" | "timecokebomb" | "timesnowbomb" | "timeinfectedbomb" => {
                Some(Self::TimeBomb)
            }
            _ => None,
        }
    }

    pub fn from_idx(idx: u32) -> Option<Self> {
        match idx {
            0 => Some(Self::Cloud),
            2 => Some(Self::Devil),
            3 => Some(Self::Ufo),
            4 => Some(Self::WaterFly),
            5 => Some(Self::Magnet),
            6 => Some(Self::Booster),
            7 => Some(Self::Rocket),
            8 => Some(Self::Banana),
            9 => Some(Self::WaterBomb),
            10 => Some(Self::Shield),
            11 => Some(Self::Angel),
            12 => Some(Self::Emp),
            13 => Some(Self::TimeBomb),
            _ => None,
        }
    }

    pub fn to_idx(self) -> u8 {
        match self {
            Self::Cloud => 0,
            Self::Devil => 2,
            Self::Ufo => 3,
            Self::WaterFly => 4,
            Self::Magnet => 5,
            Self::Booster => 6,
            Self::Rocket => 7,
            Self::Banana => 8,
            Self::WaterBomb => 9,
            Self::Shield => 10,
            Self::Angel => 11,
            Self::Emp => 12,
            Self::TimeBomb => 13,
        }
    }

    pub fn asset_dir(&self) -> &'static str {
        match self {
            Self::Cloud => "cloud",
            Self::Devil => "devil",
            Self::Ufo => "ufo",
            Self::WaterFly => "waterFly",
            Self::Magnet => "magnet",
            Self::Booster => "booster",
            Self::Rocket => "rocket",
            Self::Banana => "banana",
            Self::WaterBomb => "waterBomb",
            Self::Shield => "shield",
            Self::Angel => "angel",
            Self::Emp => "emp",
            Self::TimeBomb => "timeBomb",
        }
    }

    /// True for targeted items (`Rocket` & `Magnet`) that require holding `Ctrl` to aim with
    /// the 3-stage rotating crosshair (`crosshaira/b/c.png`) and releasing while locked on!
    pub fn requires_hold_aim(self) -> bool {
        matches!(self, Self::Rocket | Self::Magnet)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RankTier {
    High,
    Mid,
    Low,
}

impl RankTier {
    /// Binary-exact `GoItemSlot` rank bucketing:
    /// - Only **1st place (`rank == 0`)** receives `High` (`Cloud` / `Banana` / `Shield` defensive pool),
    ///   so 2nd place always rolls offensive/catch-up `Mid` items (`Rocket`, `WaterFly`, `WaterBomb`,
    ///   `Magnet`, `Booster`, `Ufo`, etc.).
    /// - Bottom pack (`rank + 2 >= total` for 4+ racers, or last place in 2-3 racers) receives `Low`.
    pub fn from_rank(rank: usize, total_racers: usize) -> Self {
        if rank == 0 {
            Self::High
        } else if total_racers <= 2 {
            Self::Low
        } else if total_racers <= 3 {
            if rank + 1 >= total_racers {
                Self::Low
            } else {
                Self::Mid
            }
        } else if rank + 2 >= total_racers {
            Self::Low
        } else {
            Self::Mid
        }
    }
}

/// Duration/radius configuration parsed from `item/<kind>/item.bml`.
#[derive(Debug, Clone)]
pub struct ItemBehaviorSpec {
    pub use_ms: u32,
    pub set_ms: u32,
    pub affect_ms: u32,
    pub shield_ms: u32,
    pub size: f32,
}

impl Default for ItemBehaviorSpec {
    fn default() -> Self {
        Self {
            use_ms: 1000,
            set_ms: 1000,
            affect_ms: 2000,
            shield_ms: 500,
            size: 2.0,
        }
    }
}

/// Complete item probability & timing table loaded from `.rho` packs (`item.rho` + `etc.rho`).
#[derive(Debug, Clone)]
pub struct ItemTableConfig {
    pub indi_probs: Vec<(ItemKind, [u32; 3])>, // [high, mid, low]
    pub team_probs: Vec<(ItemKind, [u32; 3])>,
    pub specs: HashMap<ItemKind, ItemBehaviorSpec>,
}

impl ItemTableConfig {
    pub fn load(vfs: &Vfs) -> Self {
        let indi_probs = vfs
            .read_bml("item/slot/itemProb_indi@zz.bml")
            .map(|n| parse_prob_bml(&n))
            .unwrap_or_else(|_| default_indi_probs());
        let team_probs = vfs
            .read_bml("item/slot/itemProb_team@zz.bml")
            .map(|n| parse_prob_bml(&n))
            .unwrap_or_else(|_| indi_probs.clone());

        let mut specs = HashMap::new();
        for kind in [
            ItemKind::Cloud,
            ItemKind::Devil,
            ItemKind::Ufo,
            ItemKind::WaterFly,
            ItemKind::Magnet,
            ItemKind::Booster,
            ItemKind::Rocket,
            ItemKind::Banana,
            ItemKind::WaterBomb,
            ItemKind::Shield,
            ItemKind::Angel,
            ItemKind::Emp,
            ItemKind::TimeBomb,
        ] {
            let mut spec = match kind {
                ItemKind::Cloud => ItemBehaviorSpec {
                    use_ms: 666,
                    set_ms: 30000,
                    affect_ms: 5000,
                    shield_ms: 500,
                    size: 10.0,
                },
                ItemKind::WaterBomb => ItemBehaviorSpec {
                    use_ms: 1000,
                    set_ms: 1000,
                    affect_ms: 2000,
                    shield_ms: 500,
                    size: 10.0,
                },
                ItemKind::TimeBomb => ItemBehaviorSpec {
                    use_ms: 3000,
                    set_ms: 1000,
                    affect_ms: 2000,
                    shield_ms: 500,
                    size: 15.0,
                },
                ItemKind::Banana => ItemBehaviorSpec {
                    use_ms: 500,
                    set_ms: 30000,
                    affect_ms: 2000,
                    shield_ms: 500,
                    size: 2.0,
                },
                ItemKind::Ufo => ItemBehaviorSpec {
                    use_ms: 1500,
                    set_ms: 0,
                    affect_ms: 3000,
                    shield_ms: 1500,
                    size: 1.0,
                },
                ItemKind::Devil => ItemBehaviorSpec {
                    use_ms: 500,
                    set_ms: 1000,
                    affect_ms: 5000,
                    shield_ms: 2000,
                    size: 1.0,
                },
                ItemKind::Shield => ItemBehaviorSpec {
                    use_ms: 2000,
                    set_ms: 0,
                    affect_ms: 2000,
                    shield_ms: 500,
                    size: 1.0,
                },
                ItemKind::Angel => ItemBehaviorSpec {
                    use_ms: 500,
                    set_ms: 0,
                    affect_ms: 4000,
                    shield_ms: 500,
                    size: 1.0,
                },
                ItemKind::Magnet => ItemBehaviorSpec {
                    use_ms: 3000,
                    set_ms: 0,
                    affect_ms: 3000,
                    shield_ms: 500,
                    size: 1.0,
                },
                ItemKind::WaterFly => ItemBehaviorSpec {
                    use_ms: 2000,
                    set_ms: 0,
                    affect_ms: 2000,
                    shield_ms: 500,
                    size: 1.0,
                },
                ItemKind::Rocket => ItemBehaviorSpec {
                    use_ms: 1500,
                    set_ms: 0,
                    affect_ms: 1500,
                    shield_ms: 500,
                    size: 1.0,
                },
                ItemKind::Emp => ItemBehaviorSpec {
                    use_ms: 500,
                    set_ms: 0,
                    affect_ms: 1500,
                    shield_ms: 500,
                    size: 1.0,
                },
                ItemKind::Booster => ItemBehaviorSpec {
                    use_ms: 3000,
                    set_ms: 0,
                    affect_ms: 3000,
                    shield_ms: 500,
                    size: 1.0,
                },
            };
            let bml_path = format!("item/{}/item.bml", kind.asset_dir());
            if let Ok(root) = vfs.read_bml(&bml_path) {
                for s in root.children_named("state") {
                    let sname = s.attr("name").unwrap_or("");
                    let life = s.attr_u32("life").unwrap_or(0);
                    match sname {
                        "Use" if life > 0 => spec.use_ms = life,
                        "Set" => {
                            if life > 0 {
                                spec.set_ms = life;
                            }
                            if let Some(sz) = s.attr("size").and_then(|v| v.parse::<f32>().ok()) {
                                spec.size = sz;
                            }
                        }
                        "Affect" if life > 0 => spec.affect_ms = life,
                        "Shield" if life > 0 => spec.shield_ms = life,
                        _ => {}
                    }
                }
            }
            specs.insert(kind, spec);
        }
        Self {
            indi_probs,
            team_probs,
            specs,
        }
    }

    pub fn spec(&self, kind: ItemKind) -> &ItemBehaviorSpec {
        static FALLBACK: ItemBehaviorSpec = ItemBehaviorSpec {
            use_ms: 1000,
            set_ms: 1000,
            affect_ms: 2000,
            shield_ms: 500,
            size: 2.0,
        };
        self.specs.get(&kind).unwrap_or(&FALLBACK)
    }

    /// Roll a random item matching `itemProb_*.bml` weights for the racer's current rank tier.
    pub fn roll_item(&self, team_mode: bool, rank_tier: RankTier, rng_seed: u64) -> ItemKind {
        let table = if team_mode {
            &self.team_probs
        } else {
            &self.indi_probs
        };
        let col = match rank_tier {
            RankTier::High => 0,
            RankTier::Mid => 1,
            RankTier::Low => 2,
        };
        let total_w: u32 = table.iter().map(|(_, w)| w[col]).sum();
        if total_w == 0 {
            return ItemKind::Booster;
        }
        let mut pick = (rng_seed % total_w as u64) as u32;
        for &(kind, w) in table {
            let wt = w[col];
            if wt == 0 {
                continue;
            }
            if pick < wt {
                return kind;
            }
            pick -= wt;
        }
        ItemKind::Booster
    }
}

fn parse_prob_bml(node: &BinXmlNode) -> Vec<(ItemKind, [u32; 3])> {
    let mut out = Vec::new();
    for c in node.children_named("item") {
        let kind = c
            .attr("name")
            .and_then(ItemKind::from_bml_name)
            .or_else(|| c.attr_u32("idx").and_then(ItemKind::from_idx));
        let Some(kind) = kind else { continue };
        let h = c.attr_u32("highrank").unwrap_or(0);
        let m = c.attr_u32("midrank").unwrap_or(0);
        let l = c.attr_u32("lowrank").unwrap_or(0);
        out.push((kind, [h, m, l]));
    }
    if out.is_empty() {
        default_indi_probs()
    } else {
        out
    }
}

fn default_indi_probs() -> Vec<(ItemKind, [u32; 3])> {
    vec![
        (ItemKind::Cloud, [51, 0, 0]),
        (ItemKind::Banana, [25, 0, 0]),
        (ItemKind::Shield, [24, 0, 0]),
        (ItemKind::Rocket, [0, 24, 0]),
        (ItemKind::WaterFly, [0, 11, 12]),
        (ItemKind::Magnet, [0, 17, 31]),
        (ItemKind::Booster, [0, 17, 31]),
        (ItemKind::WaterBomb, [0, 24, 20]),
        (ItemKind::Ufo, [0, 7, 0]),
        (ItemKind::Devil, [0, 0, 6]),
    ]
}

/// Interactive item cube spawned from `ToItemCube` in `TrackContainer::objects`.
#[derive(Debug, Clone)]
pub struct WorldItemCube {
    pub name: String,
    pub pos: Vec3,
    pub item_type: u32,
    pub respawn_at_ms: u32,
}

impl WorldItemCube {
    pub fn collect_from_track(root: &ReObject) -> Vec<Self> {
        let mut cubes = Vec::new();
        let ReObjectKind::TrackContainer { objects, .. } = &root.kind else {
            return cubes;
        };
        for o in objects {
            if let ReObjectKind::ToItemCube {
                name,
                trans,
                item_type,
                ..
            } = &o.kind
            {
                cubes.push(Self {
                    name: name.clone(),
                    pos: Vec3::from_array(*trans),
                    item_type: *item_type,
                    respawn_at_ms: 0,
                });
            }
        }
        cubes
    }

    pub fn is_active(&self, time_ms: u32) -> bool {
        time_ms >= self.respawn_at_ms
    }
}

/// Collectible 3D track Lucci coin spawned from `ToLucci` (`HASH_TO_LUCCI = 0x0a8e_02b3`,
/// e.g. the 50 loop coins on `village_C101` for Novice Driver License exam `0x05`).
#[derive(Debug, Clone)]
pub struct WorldLucciCoin {
    pub name: String,
    pub pos: Vec3,
    pub coin_id: u32,
    pub collected: bool,
}

impl WorldLucciCoin {
    pub fn collect_from_track(root: &ReObject) -> Vec<Self> {
        let mut coins = Vec::new();
        let ReObjectKind::TrackContainer { objects, .. } = &root.kind else {
            return coins;
        };
        for o in objects {
            if let ReObjectKind::ToLucci {
                name,
                trans,
                coin_id,
                ..
            } = &o.kind
            {
                coins.push(Self {
                    name: name.clone(),
                    pos: Vec3::from_array(*trans),
                    coin_id: *coin_id,
                    collected: false,
                });
            }
        }
        coins
    }
}

/// Active hold-Ctrl aiming state for `Rocket` (`GoItemRocket`, `0x65aba0`/`0x65d3c0`) and
/// `Magnet` (`GoItemMagnet`, `0x65fc00`/`0x660550`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AimItemState {
    pub item: ItemKind,
    /// `0` = Aim (`crosshaira`, green), `1` = InRange (`crosshairb`, yellow), `2` = OnTarget (`crosshairc`, red).
    pub lock_state: u8,
    /// Normalized lateral offset `|lat| / (fwd * 0.0333 + 10.0)` (`< 0.5` locked, `< 1.0` in range).
    pub score_d: f32,
    /// Currently targeted racer/dummy index when `lock_state >= 1`.
    pub target_idx: Option<usize>,
    pub started_at_ms: u32,
    /// True on `0x04` Novice Missile Practice where misfires return the Rocket for infinite retries.
    pub infinite_retry: bool,
}

/// Live homing projectile (`Rocket` 1500 ms parabolic arc per `0x65d3c0`, or `WaterFly` 2000 ms
/// rise + cubic Bézier curve per `0x74e260`).
#[derive(Debug, Clone)]
pub struct ActiveMissile {
    pub kind: ItemKind,
    pub caster_idx: usize,
    pub target_idx: usize,
    pub start_pos: Vec3,
    pub launch_fwd: Vec3,
    pub pos: Vec3,
    pub prev_pos: Vec3,
    pub dir: Vec3,
    pub started_at_ms: u32,
    pub duration_ms: u32,
}

/// Active magnetic pull tether (`GoItemMagnet`, 3000 ms, 4000N force per `0x660550`).
#[derive(Debug, Clone, Copy)]
pub struct ActiveMagnetPull {
    pub caster_idx: usize,
    pub target_idx: usize,
    pub started_at_ms: u32,
    pub until_ms: u32,
}

/// Flag state for `ChallengeFlagStage` (`0x26` Flag Practice on `village_C113`).
#[derive(Debug, Clone)]
pub struct FlagState {
    /// `Some(racer_idx)` while carried by Lodumani or the player; `None` while lying on the ground.
    pub holder_idx: Option<usize>,
    pub pos: Vec3,
    pub portal_pos: Vec3,
    pub delivered: bool,
}

/// 2-slot KartRider item inventory (`GoItemSlot`).
#[derive(Debug, Clone)]
pub struct ItemSlotInventory {
    pub slots: [Option<ItemKind>; 2],
    pub n2o_charges: u8,
}

impl Default for ItemSlotInventory {
    fn default() -> Self {
        Self::new()
    }
}

impl ItemSlotInventory {
    pub fn new() -> Self {
        Self {
            slots: [None, None],
            n2o_charges: 0,
        }
    }

    pub fn push_item(&mut self, item: ItemKind) -> bool {
        if self.slots[0].is_none() {
            self.slots[0] = Some(item);
            true
        } else if self.slots[1].is_none() {
            self.slots[1] = Some(item);
            true
        } else {
            false
        }
    }

    pub fn consume_front(&mut self) -> Option<ItemKind> {
        let front = self.slots[0].take()?;
        self.slots[0] = self.slots[1].take();
        Some(front)
    }

    pub fn swap_slots(&mut self) {
        if self.slots[0].is_some() && self.slots[1].is_some() {
            self.slots.swap(0, 1);
        }
    }
}

/// Which trap item lifted the racer into a floating water bubble (drives exact `.1s` selection).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrappedKind {
    #[default]
    WaterBomb,
    WaterFly,
    TimeBomb,
}

/// Which impact item triggered a kart spinout/flip (drives `banana/fired02.1s` vs `rocket/fired02.1s`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpinKind {
    #[default]
    Banana,
    Rocket,
}

/// Per-racer status effects caused by active items (`Shield`, `Angel`, `WaterBomb`, `WaterFly`,
/// `TimeBomb`, `Rocket`, `Banana`, `Devil`, `Ufo`, `Emp`, `Magnet`).
#[derive(Debug, Clone, Default)]
pub struct RacerItemStatus {
    pub shield_started_ms: u32,
    pub shield_until_ms: u32,
    pub shield_block_at_ms: u32,
    pub angel_cast_ms: u32,
    pub angel_until_ms: u32,
    pub angel_defend_at_ms: u32,
    pub magnet_started_ms: u32,
    pub magnet_until_ms: u32,
    pub trapped_started_ms: u32,
    pub trapped_until_ms: u32,
    pub trapped_kind: TrappedKind,
    pub spin_started_ms: u32,
    pub spin_until_ms: u32,
    pub spin_kind: SpinKind,
    /// Landing recovery boost (`AfterBoost` / `strokeBoost`) window right after a Rocket flip ends.
    pub rocket_recover_until_ms: u32,
    /// `GoItemUfo`: `Use` (`1500 ms` swoop-in) -> `Affect` (`3000 ms` beam + `0.5x` speed) -> `PostAffect` (`500 ms` exit).
    pub ufo_cast_ms: u32,
    pub ufo_affect_start_ms: u32,
    pub ufo_until_ms: u32,
    pub ufo_exit_until_ms: u32,
    /// `GoItemEmp`: `Affect` (`1500 ms` `emp/fired01.1s` lightning-zapped falling UFO).
    pub emp_zap_started_ms: u32,
    pub emp_zap_until_ms: u32,
    /// `GoItemDevil`: `Preaffect` (`1000 ms` overhead warning) -> `Affect` (`5000 ms` inverted steering) -> `Escape` (`2000 ms`).
    pub devil_preaffect_ms: u32,
    pub devil_affect_start_ms: u32,
    pub devil_until_ms: u32,
    pub devil_escape_until_ms: u32,
    /// Legacy cloud field (Cloud is primarily a 3D `20m x 5m` opaque fog wall on track).
    pub cloud_until_ms: u32,
}

impl RacerItemStatus {
    pub fn has_shield(&self, now_ms: u32) -> bool {
        now_ms < self.shield_until_ms || now_ms < self.angel_until_ms
    }

    pub fn has_regular_shield(&self, now_ms: u32) -> bool {
        now_ms < self.shield_until_ms
    }

    pub fn has_angel(&self, now_ms: u32) -> bool {
        now_ms < self.angel_until_ms
    }

    /// Binary-exact KartRider Attack-vs-Defense matrix (`kartrider_unpacked.exe` `0x721dc0`):
    /// - `Ufo`, `Cloud`, `Magnet`: **unblockable** by both `Shield` and `Angel` (UFO is countered only by `Emp`!).
    /// - `Devil`: blocked **only** by `Angel` (`0x5d7a5c`), NEVER by regular `Shield`.
    /// - `Rocket`, `WaterFly`, `WaterBomb`, `TimeBomb`, `Banana`: blocked by `Angel` (multi-hit for full `4000 ms`)
    ///   or `Shield` (single-hit, consumed on block).
    pub fn try_block_attack(&mut self, now_ms: u32, attack: ItemKind) -> bool {
        match attack {
            ItemKind::Ufo | ItemKind::Cloud | ItemKind::Magnet => false,
            ItemKind::Devil => {
                if now_ms < self.angel_until_ms {
                    self.angel_defend_at_ms = now_ms;
                    true
                } else {
                    false
                }
            }
            _ => {
                if now_ms < self.angel_until_ms {
                    self.angel_defend_at_ms = now_ms;
                    return true;
                }
                if now_ms < self.shield_until_ms {
                    self.shield_until_ms = 0;
                    self.shield_block_at_ms = now_ms;
                    return true;
                }
                false
            }
        }
    }

    pub fn apply_shield(&mut self, now_ms: u32, duration_ms: u32) {
        self.shield_started_ms = now_ms;
        self.shield_until_ms = now_ms.saturating_add(duration_ms);
    }

    pub fn apply_angel(&mut self, now_ms: u32, use_ms: u32, affect_ms: u32) {
        self.angel_cast_ms = now_ms;
        self.angel_until_ms = now_ms.saturating_add(use_ms).saturating_add(affect_ms);
    }

    pub fn apply_trapped(&mut self, now_ms: u32, duration_ms: u32, kind: TrappedKind) {
        self.trapped_started_ms = now_ms;
        self.trapped_until_ms = now_ms.saturating_add(duration_ms);
        self.trapped_kind = kind;
    }

    pub fn apply_spin(&mut self, now_ms: u32, duration_ms: u32, kind: SpinKind) {
        self.spin_started_ms = now_ms;
        self.spin_until_ms = now_ms.saturating_add(duration_ms);
        self.spin_kind = kind;
        if kind == SpinKind::Rocket {
            self.rocket_recover_until_ms = self.spin_until_ms.saturating_add(450);
        }
    }

    /// Starts `GoItemUfo`: `use_ms` (`1500 ms` swoop-in) -> `affect_ms` (`3000 ms` beam + 0.5x slowdown) -> `500 ms` exit.
    pub fn apply_ufo(&mut self, now_ms: u32, use_ms: u32, affect_ms: u32) {
        self.ufo_cast_ms = now_ms;
        self.ufo_affect_start_ms = now_ms.saturating_add(use_ms);
        self.ufo_until_ms = self.ufo_affect_start_ms.saturating_add(affect_ms);
        self.ufo_exit_until_ms = self.ufo_until_ms.saturating_add(500);
    }

    /// Cancels an active (incoming or hovering) UFO via `GoItemEmp` (`0x692e10` -> `0x4089e0`),
    /// triggering the `1500 ms` `emp/fired01.1s` lightning-zapped falling UFO animation.
    /// Returns `true` if a UFO was actually cleared.
    pub fn clear_ufo_by_emp(&mut self, now_ms: u32) -> bool {
        if now_ms < self.ufo_until_ms {
            self.ufo_cast_ms = 0;
            self.ufo_affect_start_ms = 0;
            self.ufo_until_ms = 0;
            self.ufo_exit_until_ms = 0;
            self.emp_zap_started_ms = now_ms;
            self.emp_zap_until_ms = now_ms.saturating_add(1_500);
            true
        } else {
            false
        }
    }

    /// Starts `GoItemDevil`: `preaffect_ms` (`1000 ms` overhead warning) -> `affect_ms` (`5000 ms` inverted controls) -> `2000 ms` Escape.
    pub fn apply_devil(&mut self, now_ms: u32, preaffect_ms: u32, affect_ms: u32) {
        self.devil_preaffect_ms = now_ms;
        self.devil_affect_start_ms = now_ms.saturating_add(preaffect_ms);
        self.devil_until_ms = self.devil_affect_start_ms.saturating_add(affect_ms);
        self.devil_escape_until_ms = self.devil_until_ms.saturating_add(2_000);
    }

    pub fn has_active_ufo(&self, now_ms: u32) -> bool {
        now_ms < self.ufo_until_ms
    }

    pub fn is_ufo_slowed(&self, now_ms: u32) -> bool {
        now_ms >= self.ufo_affect_start_ms && now_ms < self.ufo_until_ms
    }

    pub fn is_devil_preaffect(&self, now_ms: u32) -> bool {
        now_ms >= self.devil_preaffect_ms && now_ms < self.devil_affect_start_ms
    }

    pub fn is_immobilized(&self, now_ms: u32) -> bool {
        now_ms < self.trapped_until_ms || now_ms < self.spin_until_ms
    }

    /// Speed scale used by AI karts (`GoItemUfo::onStateChange` `0x4093f7`: `0.5x` speed).
    pub fn speed_scale(&self, now_ms: u32) -> f32 {
        let mut s = 1.0f32;
        if self.is_ufo_slowed(now_ms) {
            s *= 0.50;
        }
        if now_ms < self.magnet_until_ms {
            s *= 1.25;
        }
        if now_ms < self.trapped_until_ms {
            s *= 0.12;
        } else if now_ms < self.spin_until_ms {
            s *= 0.35;
        }
        s
    }

    pub fn invert_steering(&self, now_ms: u32) -> bool {
        now_ms >= self.devil_affect_start_ms && now_ms < self.devil_until_ms
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HazardKind {
    Banana,
    WaterBomb,
    TimeBomb,
    Cloud,
}

/// Active projectile, zone, or trap on the track.
#[derive(Debug, Clone)]
pub struct ActiveHazard {
    pub kind: HazardKind,
    pub owner_idx: usize,
    /// For `TimeBomb`: `Some(caster_idx)` during the `3000 ms` `Use` fuse so the ticking bomb rides
    /// live on the caster's kart (`0x4ac19a..0x4ad060`) and detonates at their live position!
    pub attached_to_racer: Option<usize>,
    /// Landing / active world position (`drop_pos` for `WaterBomb`; live caster pos -> detonation pos for `TimeBomb`).
    pub pos: Vec3,
    /// Launch origin for `WaterBomb` (`caster_pos + caster_fwd * 2.0`, `0x746d24`) / `Banana` / `Cloud`.
    pub launch_pos: Vec3,
    /// Caster forward heading during launch (`Use`).
    pub launch_fwd: Vec3,
    /// Road forward tangent at `pos` for aligning `Set` domes, peels, and `20m x 5m` cloud walls.
    pub drop_fwd: Vec3,
    pub radius: f32,
    /// Timestamp when the item was cast (`Use` phase start).
    pub launched_at_ms: u32,
    /// Timestamp when `Use` transitions into `Set` (ground water dome eruption / peel arming / cloud set).
    pub activate_at_ms: u32,
    /// Timestamp when `Set` expires (or transitions into `Remove` `666 ms` fade for `Cloud`).
    pub expires_at_ms: u32,
    /// Optional `Remove` dissipation start timestamp (`Cloud` `666 ms` `item02.1s`, `0` if not removing yet).
    pub remove_started_ms: u32,
    /// Consumed flag for single-victim hazards (`Banana`).
    pub triggered: bool,
    /// True once `WaterBomb` / `TimeBomb` entered `Set` and emitted `WaterBombDetonate` SFX.
    pub detonated: bool,
    /// Per-racer hit bitmask so `WaterBomb` / `TimeBomb` `Set` dome (`1000 ms`) traps each victim once while
    /// remaining alive for its full duration (`GoItemWaterBomb::onCollision`, `0x747c60`).
    pub hit_mask: u64,
    /// Custom `fired02.1s` balloon scale (`5.0` on `ChallengeItemStage` `0x11` per `0x739dde`,
    /// `1.0` for standard kart traps).
    pub balloon_scale: f32,
}

/// Quick helper to read `etc/aiLevel@kr.xml` `AiLevelList` tier thresholds.
#[derive(Debug, Clone)]
pub struct AiLevelTier {
    pub min_pt: u32,
    pub max_pt: u32,
    pub difficulty: String,
    pub min_interval_ms: u32,
    pub max_interval_ms: u32,
    pub speed: f32,
    pub accel: f32,
}

pub fn load_ai_levels(vfs: &Vfs) -> Vec<AiLevelTier> {
    let mut out = Vec::new();
    let Ok(bytes) = vfs.read("etc/aiLevel@kr.xml") else {
        return out;
    };
    let text = decode_xml_text(&bytes);
    for line in text.lines() {
        if !line.contains("<AiLevel ") {
            continue;
        }
        let point = crate::course::extract_xml_attr(line, "point").unwrap_or("50-55");
        let (min_pt, max_pt) = point
            .split_once('-')
            .and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)))
            .unwrap_or((50, 55));
        let difficulty = crate::course::extract_xml_attr(line, "itemLevel")
            .unwrap_or("normal")
            .to_string();
        let interval = crate::course::extract_xml_attr(line, "itemInterval").unwrap_or("4000-10000");
        let (min_interval_ms, max_interval_ms) = interval
            .split_once('-')
            .and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)))
            .unwrap_or((4000, 10000));
        let speed = crate::course::extract_xml_attr(line, "speed")
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(50.0);
        let accel = crate::course::extract_xml_attr(line, "accel")
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(18.0);
        out.push(AiLevelTier {
            min_pt,
            max_pt,
            difficulty,
            min_interval_ms,
            max_interval_ms,
            speed,
            accel,
        });
    }
    out
}

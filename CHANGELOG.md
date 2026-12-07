# Changelog

All notable performance experiments, architectural upgrades, and production releases for `kartrider-rs` are documented in this file.

---

## [20261206-obf53] — 2026-12-07 — Random Map (`随机赛道`), 4-Mode Roster, Authentic Blue Team N2O Icon & `城镇钟楼` 1F Bell Tower Collision Fix

### Summary
Added full solo & server-authoritative multiplayer **Random Map (`随机赛道` / `ALL RANDOM`)**, removed **`计时赛` (`TimeAttack`)** from selectable game modes (strictly 4 modes), replaced the synthetic Team N2O blue box coating with the authentic original KartRider **Blue N2O icon (`item14.png` / `item_s14.png`) & dual team gauge**, and fixed the invisible 1F bell tower blockade and jump-pit respawn soft-lock on **`城镇钟楼` (`village_I01`)**:

1. **Random Map (`随机赛道` / `ALL RANDOM`) — Solo & Server-Authoritative Multiplayer** ([crates/kr-ui/src/menu_ui.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/menu_ui.rs), [crates/kr-ui/src/room_runtime.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/room_runtime.rs), [crates/kr-ui/src/web_server.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/web_server.rs), [crates/kr-ui/src/overlay_builder.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/overlay_builder.rs), [crates/kr-ui/src/ui_i18n.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/ui_i18n.rs), [crates/kr-ui/src/cjk_font.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/cjk_font.rs)):
   - Added `"random"` (`随机赛道` / `ALL RANDOM`) at Slot 0 of the Track Picker (`全部` tab) plus a bottom-left `随机赛道` quick-pick footer button, displaying the original KartRider `dialog/selectTrackEx/wholeRandom@zz.png` (`281×164`) banner natively and via `/api/tracks/random/preview.png` on Web.
   - Persists `"random"` cleanly across Speed/Item mode switches, rolls a fresh non-repeating mode-matched track on Solo start (`resolve_race_track_id`), and resolves authoritatively on the room server (`ServerRegistry::pick_random_track`) for Multiplayer `StartRace` while restoring `"random"` upon returning to the Waiting Room.
   - Re-baked the 1,186-glyph Retina CJK atlas (`crates/kr-ui/assets/kart_ui_cjk_clean.png`) adding `随` (`\u{968F}`) with zero blank cells.

2. **Removed `计时赛` (`TimeAttack`) from Selectable Game Modes — Strictly 4 Modes** ([crates/kr-ui/src/menu_ui.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/menu_ui.rs), [crates/kr-ui/src/room_runtime.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/room_runtime.rs), [crates/kr-web/src/lib.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-web/src/lib.rs), [crates/kr-ui/src/bin/kartrider.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/bin/kartrider.rs), [web/app.js](file:///Users/t/workspace/kartrider-rs/web/app.js)):
   - Restricted selectable modes to strictly 4: `个人竞速` (`SpeedIndi`), `组队竞速` (`SpeedTeam`), `个人道具` (`ItemIndi`), and `组队道具` (`ItemTeam`).
   - Normalized legacy `"time"` / `"timeattack"` strings to `"speed"` / `SpeedIndi` across client, WASM, native CLI, and server `UpdateSettings`, while preserving internal Story/License `MissionKind::TimeAttack` trials and solo shadow/ghost replays.

3. **Authentic Blue Team N2O Icon & Dual Gauge (Removed Blue Box Coating)** ([crates/kr-ui/src/overlay_builder.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/overlay_builder.rs)):
   - Removed the synthetic blue fill/frame coating, `"TEAM"` overlay pill, and blue-tinted red sprite on Team N2O slots.
   - Wired original `item/slot/item14.png` (top-left item slot) and `item/slot/item_s14.png` (mini leaderboard icon) inside standard translucent slot frames, alongside original `stage/common/action/팀부스터아이콘.png` (blue `N2O` endcap) and `팀부스터게이지2.png` (cyan→blue team bar) for `SpeedTeam`.

4. **`城镇钟楼` (`village_I01`) 1F Bell Tower Invisible Blockade & Jump-Pit Respawn Fix** ([crates/kr-physics/src/collision.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-physics/src/collision.rs), [crates/kr-physics/src/kart.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-physics/src/kart.rs), [crates/kr-game/src/stage.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/stage.rs)):
   - Binary-verified via `kartrider_unpacked.exe` (`FUN_005cb770`, `FUN_005cced0`, `FUN_0067aa40`): propagated `BackFaceProperty(3)` (`D3DCULL_CW`) winding inversion in `TrackCollisionWorld::collect_scene` / `extract_scene_mesh` and preserved single-sided authored normals for `<road>` scene triangles while keeping explicit `ToMesh` walls two-sided.
   - Added single-sided back-face crossing & buried under-road ramp underside cap guards (`발판@s0@1941..1944`) in `apply_obb_contact_list`, eliminating the invisible wall across the 1F bell tower entrance while preserving 100% solid guardrails across all tracks.
   - Updated `validate_respawn_spot` (`strict_footprint`) to reject spots directly underneath an overhead `SurfaceKind::Reset` plane or facing a nearby wall, eliminating the `village_I01` jump-pit (`Plane03@s0`) respawn soft-lock onto the lower underpass.

5. **Verification**:
   - All unit & regression tests pass: `kr-physics` (`17/17`), `kr-game` (`35/35` including `village_i01_bell_tower_1f_pass_through_and_jump_pit_respawn` and `387/387` track finishes), `kr-ui` (`menu_ui`, `ui_i18n`, `random_track_authoritative_resolution_and_4mode_normalization`), plus 6-track left/right guardrail solidity check & 5× 1080p headless GPU renders (`verify_obf53_random_team_n2o_and_bell_tower_1080p`).
   - Clean production WASM + release server (`20261206-obf53`, `0` debug hook symbols) verified live on `:8080` in Chrome WebGPU: 4-mode cycle (no `计时赛`), green `ALL RANDOM` card at Slot 0, live Random Map race roll (`沙漠 R01` at 60 FPS), crisp Chinese UI/HUD, and `0` console errors.

---

## [20261206-obf52] — 2026-12-07 — Ski-Lift / Fairy `warpnext` Cutscenes (`冰山滑雪场`), `南山` N2O Tunnel Out-of-Track Fix & Compile-Time Gated Dev Debug Hooks

### Summary
Disassembled `kartrider_unpacked.exe` (`0x82e4f0`, `0x83a4e0`, `0x778d92`, `0x77a00e`) and implemented authentic `warpnext` ski-lift & fairy portal transitions, fixed false out-of-track auto-respawns and shortcut progress re-sync on `village_R12` (`城镇 南山`) and all un-sectioned `<road>` shortcuts, and added strictly compile-time feature-gated (`dev_debug_hooks`, OFF by default and actively blocked from production builds) teleport hooks for rapid verification:

1. **Authentic Ski-Lift / Cable-Car Cutscene & Fairy Portal Transitions (`ice_R01` 冰山滑雪场 + All 26 `<warp inType='fairy'/>` Tracks)** ([crates/kr-game/src/course.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/course.rs), [crates/kr-game/src/stage.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/stage.rs), [crates/kr-game/src/ai.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/ai.rs), [crates/kr-ui/src/stage_flow.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/stage_flow.rs), [crates/kr-ui/src/overlay_builder.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/overlay_builder.rs)):
   - Parsed native `<warp inType='fairy' outType='fairy' outTime='...' outFovAdjust='...' outFovBase='...'/>` from `track.bml`/`track.xml` (`CourseGraph::load_warp_config`) and extracted `ReCamera "warpnextcamera_cam"` (`eye`, `-world.y_axis` look direction, `+world.z_axis` up, `f0 = 39.6°` FOV) from `TrackContainer::scene`.
   - Implemented the exact binary Ski-Lift timeline (`PlayerWarpState`, `0x82e4f0` + `0x83a4e0`): `0..500 ms` input lock + ghost protection + HUD hide + black fade-out + `9.375%` cinema letterbox bars sliding in (`375 ms`) → `500..2500 ms` `warpnextcamera_cam` scenic overlook showing the twin animated red cable-car gondolas gliding along the snow slope (`500..1000 ms` fade-in) → `2500..3000 ms` fade-out → `3000 ms` `zeroVel` teleport onto `liftup` (`[1210.2, 1254.4, 554.4]`), immediate input unlock, instant `DriveCameraman` rear chase-camera snap, and `3000..3500 ms` fade-in → `4000..4375 ms` end `1.0 s` post-teleport ghost protection, restore HUD, and retract letterbox bars.
   - Implemented instant speed-preserving Fairy portals (`warpMode = 5`, `zeroVel = false`) with dynamic `outFovAdjust`/`outFovBase` FOV sweep and luminous cyan-white flash pulse (`fairy_R01`, `fairy_I01`, `tomb_I05`, `nymph_R01`, etc.), plus 3000 ms AI ski-lift parity (`AiKart::warp_hold_until_ms`).

2. **`village_R12` (`城镇 南山`) N2O Tunnel Shortcut Out-of-Track Fix & Native `ToRoadSection::tris2` Triggers** ([crates/kr-game/src/course.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/course.rs), [crates/kr-game/src/stage.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/stage.rs), [crates/kr-physics/src/kart.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-physics/src/kart.rs)):
   - Fixed the three root causes that reset players entering `village_R12`'s N2O tunnel shortcut (`Cylinder120@s0` → `O_021_Geom` → `O_018_Geom` → `O_020_Geom` → `RoadObj122226@s0` rejoining `RoadObj01` at `cs[55]`):
     - Exposed `GoPlayKart::last_ground_is_wall` and exempted valid `<road>` asphalt (`!last_ground_is_wall && surface != Reset && up.z >= 0.65`) from `stranded_far_off_corridor`, while preserving cliff-fall recovery onto canyon catch-boxes (`forest_R04` `Box02@s0` 51 m below `sec[58]`) and `desert_R01` broken-bridge chasms.
     - Verified non-wall `<road>` clearance directly beneath airborne karts before triggering `falling_below_corridor` over steep downhill shortcut ramps.
     - Expanded `CourseGraph::update_kart` zero-allocation forward shortcut portal lookahead BFS from `3` → `18` hops (`len >= 4` strictly forbidden from crossing `start_section` / `finish_targets` / `is_final_portal` and capped at `< 45%` of loop length), cleanly re-syncing `section_id` to `55` on tunnel exit without breaking any short-loop track (`387/387` installed tracks finish cleanly).
   - Collected native `ToRoadSection::tris2` out-of-track reset trigger triangles (`GoCourse + 0xdc`) into `CourseGraph::out_of_track_tris` (`hits_out_of_track_tri`).

3. **Strictly Compile-Time Feature-Gated Dev Teleport Hook (`dev_debug_hooks`, Excluded from Production)** ([crates/kr-game/Cargo.toml](file:///Users/t/workspace/kartrider-rs/crates/kr-game/Cargo.toml), [crates/kr-ui/Cargo.toml](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/Cargo.toml), [crates/kr-web/Cargo.toml](file:///Users/t/workspace/kartrider-rs/crates/kr-web/Cargo.toml), [crates/kr-web/src/lib.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-web/src/lib.rs), [scripts/build_web.sh](file:///Users/t/workspace/kartrider-rs/scripts/build_web.sh), [scripts/obfuscate_web.py](file:///Users/t/workspace/kartrider-rs/scripts/obfuscate_web.py)):
   - Added opt-in Cargo feature `dev_debug_hooks` (default OFF) gating `RaceWorld::debug_teleport_{player,to_section,before_warp}` and `kr_web_debug_*` WASM exports.
   - Added hard production leak guards in both `scripts/build_web.sh` (aborts if `kr_web_debug_` appears in `kr_web.js`) and `scripts/obfuscate_web.py` (only injects the dev bridge under explicit `--dev-debug-hooks`, and actively aborts production builds if `__krDebug`, `kr_web_debug_`, `dev_dbg_req`, or `kr-dev-debug` appear anywhere in `web/dist/*.js`; verified `72` production WASM exports vs `76` in isolated dev builds).

4. **Verification**:
   - All `34/34` `kr-game` release tests pass (including `ice_r01_ski_lift_warpnext_cutscene_timeline_and_fairy_portal`, `village_r12_nanshan_n2o_tunnel_shortcut_never_false_respawns_and_advances_progress`, `cliff_fall_and_desert_broken_bridge_always_auto_recover_onto_safe_road`, and `387/387` tracks in `final_portal_and_branch_tracks_finish_at_exact_finish_line`).
   - 1080p headless GPU visual verification (`renders_1080p_ice_r01_ski_lift_cutscene_and_village_r12_nanshan_tunnel`) and live Chrome WebGPU verification against an isolated `127.0.0.1:8099` dev-hook build confirmed both `ice_R01`'s animated twin red cable-car ski-lift cutscene + `liftup` respawn and `village_R12`'s full N2O chasm jump → stone tunnel → dirt shortcut descent → `cs[55]` highway rejoin with `respawnCount = 0`, `wrongWay = false`, and `0` console errors.
   - Rebuilt clean production `20261206-obf52` WITHOUT `dev_debug_hooks`, verified zero debug symbols in served WASM/JS, and confirmed clean live production boot on `:8080`.

---

## [20261206-obf51] — 2026-12-07 — Full Classic Item Mode (`个人道具` & `组队道具`), Native 3D `.1s` Item FX, Smart AI, PvP Control Sync & Live WebGPU Playthrough Audit

### Summary
Implemented full classic KartRider **Item Mode** (`ItemIndi` / `个人道具` & `ItemTeam` / `组队道具`) across simulation, physics, AI, audio, 3D animations, HUD, Waiting Room UX, and multiplayer PvP networking — verified end-to-end with unit tests, 1080p headless GPU visual audits, and a live Chrome WebGPU playthrough audit:

1. **Binary-Exact Core Item Simulation, Attack-vs-Defense Matrix, Physics, Smart AI & SFX** ([crates/kr-game/src/items.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/items.rs), [crates/kr-game/src/stage.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/stage.rs), [crates/kr-game/src/ai.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/ai.rs)):
   - Fixed `RankTier::from_rank` so ONLY 1st place (`rank == 0`) rolls `High` defensive items while 2nd place rolls `Mid` offensive/catch-up items.
   - Implemented the complete attack-vs-defense matrix on `RacerItemStatus::try_block_attack`: `Shield` blocks `Rocket`/`WaterBomb`/`WaterFly`/`TimeBomb`/`Banana` (silent on cast, bursts on block) and NEVER blocks `Devil`/`Ufo`/`Cloud`/`Magnet`; `Angel` protects the entire team in `ItemTeam` and blocks `Devil` + projectiles (still unblockable against `Ufo`); `Emp` clears ONLY `Ufo` across the caster's entire team and NEVER clears `Devil`.
   - Upgraded all 13 classic `ItemKind` items to authentic behavior:
     - `WaterFly`: `2000 ms` `0..400 ms` buzzing ascent + cubic Bézier pursuit + incoming red `Alert` crosshair + `3000 ms` floating water bubble with `←/→` rapid breakout.
     - `Rocket`: unified `1500 ms` parabolic homing projectile for both players & AI + `AfterBoost` (`strokeBoost`) landing mini-boost on `Up`/`Accel` tap.
     - `Magnet`: allows teammate lock-on in `ItemTeam` for slingshot pulls + forward overtake guard (`diff.dot(fwd) > 1.5`) preventing backward yank on pass + AI Magnet pull.
     - `TimeBomb`: live caster-attached `3000 ms` ticking fuse moving with the caster's kart every tick before detonating a `15.0 m` water dome at the caster's live position.
     - `Ufo`: `1500 ms` swoop-in arrival + smooth `30.5 m/s` (`~110 km/h`, `0.5×`) horizontal speed cap (replacing the old stall-to-22-km/h bug) + `500 ms` exit.
     - `Devil`: `1000 ms` `Preaffect` overhead warning + `5000 ms` inverted steering (`2000 ms` Escape) + realistic AI steering-inversion swerve.
     - `WaterBomb` / `TimeBomb` / armed `Banana`: binary-exact friendly fire & self-hit rules.
     - `Cloud`: `20 m` wide opaque 3D fog wall (`666 ms` grow -> `30 s` set -> `666 ms` `Remove` dissipation).
   - Upgraded AI `poll_use_item` to auto-swap slots for urgent `Shield`/`Angel`/`Emp`, hold `Emp` until a teammate has `Ufo`, and avoid wasted forward attacks in 1st place.
   - Preloaded and wired all 11 previously missing classic item SFX cues (`banana/{firing,trapped}`, `cloud/{born,disappear}`, `ufo/{using,affecting}`, `timeBomb/set`, `angel/affecting`, `emp/affecting`, `itemCube/eaten` even when slots are full).

2. **Native 3D `.1s` Item Animations, Themed `ItemCube`s, Item HUD & Waiting Room UX** ([crates/kr-ui/src/stage_flow.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/stage_flow.rs), [crates/kr-ui/src/overlay_builder.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/overlay_builder.rs), [crates/kr-ui/src/menu_ui.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/menu_ui.rs)):
   - Added `load_themed_item_cube_scene` loading native theme `item/itemCube/<theme>/{zz,cn}/itemCube.1s` (e.g., castle chess-knight `?` cubes, village wooden cubes) + `ItemFxPools` covering all 13 items + `itemCube/fired01.1s` rainbow shatter shards + pure-animator `"firedkart"` support for `banana/fired02.1s` 360° spinout and `rocket/fired02.1s` airborne flip.
   - Enhanced Item Mode HUD: gold-highlighted active `CTRL` Slot 1, compact `CTRL 使用 · ALT 换位` hint, Item Mode bottom control bar, left leaderboard displaying player & teammate mini-item icons (while hiding opponent hands), pulsing bottom-center `[←] [→]` `快速按 ← → 挣脱！` breakout bar, and top-center live status pills (`自爆水炸弹` 3.0s fuse, `大魔王来袭` / `方向反转`, `飞碟来袭` / `减速`, `天使护体`, `护盾防御`, `磁铁加速`).
   - Made Waiting Room top-center Mode badge clickable (`CycleMode`) with live frame-0 sync and automatic 3-AI rival fill when switching a solo room into `ItemIndi` or `ItemTeam`.
   - Fixed live-audit UI findings: eliminated Mode switcher pill label desync (`menu.current_mode_str()` + optimistic `room_snapshot.settings` sync + stale-snapshot cleanup on WS disconnect), shifted `冲线计时` (`FINISH COUNTDOWN`) cleanly below `RED | BLUE`, and raised Award Podium results-table glass contrast (`0.64–0.78`) with localized track/mode subtitle and Chinese action buttons (`返回房间`, `再来一次`, `隐藏列表 (TAB)`).

3. **Multiplayer PvP Item Synchronization (`NetPacket::Control`)** ([crates/kr-net/src/packets.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-net/src/packets.rs), [crates/kr-game/src/stage.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/stage.rs), [crates/kr-ui/src/bin/kartrider.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/bin/kartrider.rs), [crates/kr-web/src/lib.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-web/src/lib.rs)):
   - Added typed `ItemControlMsg` (`CubeBroken`, `ItemCast`, `TrappedBreakout`) packed inside `GameControlPacket` (`ITEM_CONTROL_KIND = "ITEM"`) and wired outbound `pending_remote_controls` draining + inbound `apply_remote_control_packet` handling across both native and WASM clients with zero echo loops.

4. **Verification**:
   - All `kr-net` tests (`10/10`, including `item_control_msg_roundtrips_through_game_control_packet`), all `kr-game` release tests (`32/32`, including comprehensive `all_13_classic_items_mechanics_defense_matrix_team_rules_and_net_sync`), and `kr-ui` tests (`renders_1080p_item_mode_3d_fx_and_hud_audit`, `cycle_mode_updates_snapshot_immediately_and_autofills_item_bots`, `award_podium_renders_authentic_solo_and_team_pedestals_with_winning_karts_and_scoreboard`) pass with 100% CJK glyph coverage.
   - Live Chrome WebGPU playthrough audit (`20261206-obf50` & `20261206-obf51 WK`, `60.0–60.6 FPS`, `rafDt p50 = 16.66 ms`, `0` console errors) verified **Item Solo (`个人道具`)** and **Item Team (`组队道具`)** end-to-end: instant Mode pill cycling across all 5 modes (pre- and post-race), 3-AI auto-fill, 167-track Item Track Picker, themed 3D `ItemCube` pickups, `Alt` slot swap, hold-`Ctrl` Magnet crosshair aiming, `WaterFly`/`WaterBomb`/`Cloud`/`Devil`/`Shield` live FX, teammate mini-item icons, and Award Podium completion.

---

## [20261206-obf49] — 2026-12-07 — Kart Engine Generation Sorting (`C1 → E2 → G3 → R4 → PRO → SR → Z7+`), Filter Tabs & Card Badges

### Summary
Further organized the 413-kart Garage & Shop by chronological KartRider engine generation (`C1`, `E2`, `G3`, `R4`, `PRO`, `SR`, `Z7`, and future `HT` / `NEW` / `9` / `X` / `V1` generations) on top of Owned-first sorting, with instant generation filter pills and per-card generation badges:

1. **Canonical Engine Generation Resolver & Sorting** ([crates/kr-ui/src/kart_names.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/kart_names.rs), [crates/kr-game/src/kart_catalog.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/kart_catalog.rs), [crates/kr-ui/src/menu_ui.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/menu_ui.rs)):
   - Added `kart_engine_gen`, `kart_engine_gen_sort_key`, `kart_engine_gen_label`, and `kart_engine_gen_badge_color` supporting `1=C1`, `2=E2`, `3=G3`, `4=R4`, `5=PRO`, `6=SR`, `7=Z7`, `8=HT`, `9=NEW`, `10=9`, `11=X`, `12=V1` (and unclassified `0=SP` cleanly last), automatically correcting the 21 Nexon `itemTable.xml` `grade` typos (e.g., `超级南瓜车 Z7`, `太极雪车 Z7`, `黄金捍卫者SR`, `魔力花篮车 E2`, `红鼻驯鹿车 E2`) using official PopKart CN/EN names.
   - `MenuState::sorted_kart_indices()` now sorts: **1) Equipped kart first**, **2) All other owned karts sorted chronologically by engine generation (`C1 → E2 → G3 → R4 → PRO → SR → Z7+`)**, and **3) All unowned karts sorted chronologically by engine generation (`C1 → E2 → G3 → R4 → PRO → SR → Z7+`)**, placing flagship models first within each generation.
   - Fixed sequential keyboard kart cycling (`cursor == 3`) via `owned_kart_indices_by_gen()` so Left/Right cycles smoothly across every owned kart in chronological engine order without bouncing between two slots.
2. **Garage Engine Generation Filter Bar & Per-Card Badges** ([crates/kr-ui/src/menu_ui.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/menu_ui.rs), [crates/kr-ui/src/ui_i18n.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/ui_i18n.rs)):
   - Added a dynamic Engine Generation Filter Bar (`全部 / ALL`, `C1`, `E2`, `G3`, `R4`, `PRO`, `SR`, `Z7`, plus any `HT+` tiers automatically) matching the Track Picker pill aesthetic, with live per-generation owned/total counts and automatic pagination reset.
   - Added color-coded top-left Engine Generation badges on every kart card (vibrant tier color when owned; muted cool slate on grayscale unowned cards) and updated `kart_store_desc` to use the resolved engine generation across all tiers (`C1` through `Z7` & next-gen).
3. **Verification**:
   - Extended `kart_picker_sorts_owned_first_and_separates_buy_button` to verify monotonic engine-generation ordering inside both owned and unowned partitions, XML typo overrides, `SelectKartGen` filtering, and full non-oscillating owned keyboard cycling; verified 100% CJK atlas coverage (`all_414_kart_names_have_complete_cjk_atlas_coverage`).
   - Visually verified 1080p renders of Garage Page 1 (`ALL`), Page 2 (`C1 → E2` grayscale transition), and the `Z7` filter tab (`1/52` owned + flagship `Z7` lineup).

---

## [20261206-obf48] — 2026-12-07 — Authentic 3-Stage WaterBomb Animations, `200 m` Throw & 5× Floating Water Balloon on Captain Lodumani (`0x11`)

### Summary
Disassembled `kartrider_unpacked.exe` (`GoItemWaterBomb::ctor` `0x746b40`, `use` `0x746d15`, `onCollision` `0x747c60`, `onStateChange` `0x7486b0`, `onUpdate` `0x7490a0`, `GoItem` `"firedkart"` attachment `0x7a5c8c`, and `ChallengeItemStage::setScale(5.0f)` `0x739dde`) and fixed all animation, texture, throw-distance, and balloon-trapping bugs in Junior Driver's License Lesson `0x11` (**水炸弹练习**, `village_C108`) as well as all Item & WaterBomb Escape (`0x23`) modes:

1. **Exact `200.0 m` Throw Distance, Persistent `1000 ms` Dome & Target Pass-Through** ([crates/kr-game/src/course.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/course.rs), [crates/kr-game/src/items.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/items.rs), [crates/kr-game/src/stage.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/stage.rs)):
   - Updated `WaterBomb` forward cast distance from `48.0 m` to the exact original **`200.0 m`** (`0x746bb4`, with `CourseGraph::sample_ahead` section-walk cap raised from `8` -> `64`) so casting from the painted red/yellow `"Ctrl"` zone (`event:waterbomb`) on `village_C108` lands dead-center on Captain Lodumani (`target0`).
   - Replaced single-hit hazard deletion on `WaterBomb`/`TimeBomb` with a per-racer `hit_mask` so the erupting `Set` water dome remains alive for its full **`1000 ms`** duration (`0x747c60`), emitting `RaceEvent::WaterBombDetonate` (`sound/fx/item/waterBomb/set`) on the `Use` -> `Set` transition.
   - Skipped knocked-out stationary mission targets (`is_stationary_target && target_hit_done`) in `resolve_kart_bumps` so players can drive smoothly beneath floating Captain Lodumani to cross the finish line.
2. **Authentic 3-Stage Animated `.1s` WaterBomb Pipeline & `KartRider/itemwaterBomb` Texture Fix** ([crates/kr-render/src/track_anim.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-render/src/track_anim.rs), [crates/kr-ui/src/stage_flow.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/stage_flow.rs)):
   - Fixed the VFS texture search path bug (`item.rho` stores WaterBomb textures under **`KartRider/itemwaterBomb/`** without a slash between `item` and `waterBomb`, which previously fell back to mismatched textures).
   - Preserved `"firedkart"` attachment bones and static-transform `ReBillboard` nodes in `compile_animated_scene`, propagated parent scale into camera-facing `ReBillboard` quads, and added zero-allocation `TrackAnimator::eval_node_world_by_name`.
   - Replaced the static pulsing `item00.1s` pool with all three native animated pools:
     - **Stage 1 `Use` (`1000 ms`, `item/waterBomb/item00.1s`)**: `0..500 ms` luminous swirling blue water orb launching straight up off the kart hood (`launch_pos + fwd * (2.0 + dt * 0.02)` per `0x749110`), then `500..1000 ms` teleporting to `drop_pos` for the falling water orb, vertical streaks, and darkening ground shadow (`물풍선_그림바`).
     - **Stage 2 `Set` (`1000 ms`, `item/waterBomb/item01.1s`)**: `12 m`-tall translucent rippling blue water dome (`water_돔` / `water_돔1`), ground ripple (`물폭탄파장01`), and spinning splash ring (`물폭탄-줄`).
     - **Stage 3 `Affect` (`2000 ms`, `item/waterBomb/fired02.1s`)**: Floating translucent blue water balloon (`즐물방울03/04/05`) mounting trapped karts (`1.0×`) and Captain Lodumani (`5.0×` scale per `0x739dde`, canceling scale on the rider per `0x7a5d5e`) onto the animated `"firedkart"` bone, popping at `1800..2000 ms` into 10 camera-facing water droplets (`물벼락01-1`) and ending immediately on rapid `←/→` breakout in `0x23`.
3. **Verification**:
   - All `kr-game` license unit tests (including new `license_0x11_waterbomb_hits_target0_from_ctrl_zone_and_keeps_dome_alive`) and `kr-render` `track_anim` tests pass.
   - 1080p headless capture (`verify_license_0x11_waterbomb_3stage_animations_1080p`) verified all 5 stages side-by-side against official slide `assets/campaign_hd/challenge_img/11/02.jpg`.
   - Verified live in Chrome WebGPU (`20261206-obf48`, `60 FPS | 0.63 ms`, `0` console errors) on Junior Driver's License Lesson `0x11` (`水炸弹练习`): WaterBomb launches from the `"Ctrl"` zone, erupts into the blue dome, lifts Captain Lodumani inside the `5×` translucent blue water balloon (`命中目标 1/1!`), and completes `科目通过` (`00:07.68`) at the finish line.

---

## [20261206-obf47] — 2026-12-07 — Authentic 3D-Tracked Missile Aiming, Corkscrew Rocket Flight & 3D Impact Explosions

### Summary
Disassembled `kartrider_unpacked.exe` (`GoItemRocket::update` `0x65d3c0`, `GoItemRocket::render` `0x65e3b0`, `GoItemMagnet::render` `0x660fc0`, `ReUiSprite` `0x57521a`, `ChallengeItemStage::spawnTarget` `0x7399c0`) and resolved all six root causes behind drifting reticles, wrong animations, and fallback target models in Rookie Driver's License Lesson 05 (`导弹练习`, `0x04`) and all Rocket/Magnet modes:

1. **In-Place Crosshair Rotation Pivot & Exact 3D Target-Sticking Projection** ([crates/kr-ui/src/overlay_builder.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/overlay_builder.rs), [crates/kr-ui/src/stage_flow.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/stage_flow.rs)):
   - Fixed catastrophic pivot bug in `UiQuad::sprite_rotated` calls where screen-space `[cx, cy]` was passed instead of local `[half, half]` (causing the reticle to orbit in a ~2000 px circle as it rotated).
   - Implemented exact `0x65e3b0` / `0x660fc0` 3D screen-space projection via `HudCameraContext` using interpolated frame poses (zero sub-frame lag):
     - **Stage 0 (`Aim`, green `crosshaira`, `256 px`)**: projected at `caster + 2.0 * fwd + 1.5 * up`.
     - **Stage 1 (`InRange`, yellow `crosshairb`)**: `t = ((score_d - 0.1) / 0.9).clamp(0, 1)`, exact `fsqrt` sizing `t.sqrt() * 128 + 128`, gliding linearly from `screen_caster` onto `screen_target`.
     - **Stage 2 (`OnTarget`, red `crosshairc`, `64..128 px` 200 ms pulse)**: sticks dead-center onto `screen_target` (`target + 2.0 * target.rot.col(1) + 1.5 * target.rot.col(2)`).
     - **Stage 3 (`Alert`, incoming rocket/waterfly, `192..256 px`)**: projected directly onto the player kart (`player - 2.0 * fwd + 1.5 * up`).
   - Removed non-original floating English text (`"AIMING - HOLD CTRL"` / `"LOCKED - RELEASE CTRL!"`) over the reticle (top localized Mission HUD pill displays crisp status).
2. **Authentic 3D Target Dummy Orientation & Web Pack Prefetching** ([crates/kr-game/src/course.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/course.rs), [crates/kr-game/src/ai.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/ai.rs), [crates/kr-game/src/stage.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/stage.rs), [crates/kr-ui/src/stage_flow.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/stage_flow.rs)):
   - Preserved `ToDummy.rot_3x3` (`dummy_target_rots`) and applied `Mat4::from_translation(...) * Mat4::from_mat3(ai.rot)` so `target2.1s` (Lodumani), `target.1s`, `iron.1s`, `scaver.1s`, and `brodi.1s` face the player cleanly instead of backwards.
   - Added `stage_challengeItem.rho` (500 KB) and `stage_challengeFlag.rho` (48 KB) to `missing_packs_for_race` so Web/WASM missions stream authentic 3D License target dummies instead of falling back to AI kart rigs.
3. **Nose-First Corkscrewing 3D Missile (`item/rocket/item01.1s`) & Native 3D Explosion (`item/rocket/item02.1s`)** ([crates/kr-render/src/track_anim.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-render/src/track_anim.rs), [crates/kr-game/src/stage.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-game/src/stage.rs), [crates/kr-ui/src/stage_flow.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/stage_flow.rs)):
   - Added `TrackAnimator::apply_with_parent` with live camera-facing `ReBillboard` orientation support.
   - Fixed missile basis to exact `0x65e008..0x65e0b9` (`col1 = -dir` nose-first), removed duplicate `+1.2 m` launch Z offset, refined homing flight progression `(1 - e^(-3.5*s^2)) / (1 - e^-3.5)` so the rocket arcs cleanly into center frame, and drove `item01.1s`'s native 3-turn corkscrew `PRSTontroller` + 30 FPS UV-flipbook exhaust flames (`Sphere04`/`Sphere02`).
   - Added a 4-slot animated `item/rocket/item02.1s` 3D explosion pool triggered on `RaceEvent::ItemHit { item: Rocket, blocked: false }` (`1500 ms` flash sphere `boom-1` + shockwave ring `ro-ring` + camera-facing `ro-boom-2` billboard + rising `ro-boom-1` smoke rings), holding forward `DriveCameraman` and suppressing generic `FINISH!` overlay during `rocket_target` `FinishHold` so the impact blast plays unobstructed.
4. **Verification**:
   - All **30 / 30** `kr-game` unit tests pass (`RUST_MIN_STACK=16777216`), plus updated 1080p headless capture test (`renders_1080p_license_missile_crosshair_and_lucci_coins`) asserting `< 0.5 px` target lock accuracy across 90° rotation and off-center angles and visually confirming Lodumani facing, corkscrew rocket, and both explosion stages.
   - Verified live in Chrome WebGPU (`20261206-obf47`, `60 FPS | 0.45–0.50 ms`, `0` console/network errors) on Rookie Lesson 05 (`导弹练习`, `village_C005`): 3D Lodumani bullseye dummy streams cleanly, red rotating crosshair locks dead-center on his chest bullseye, corkscrew rocket fires nose-first with exhaust flame, impacts with 3D blast/smoke, and completes `科目通过`.

---

## [20261206-obf46] — 2026-12-06 — Retina HD Remastered Story Mode & Driver's License Artwork (Wave 1)

### Summary
- **Strict 1:1 Retina HD Campaign Art Pipeline (`assets/campaign_hd/`)**:
  - Remastered **86 / 371** high-impact Story Mode & Driver's License Examination artwork jobs (producing **81 served HD assets**, `27 MB`, zero WASM bundle bloat) using Nano Banana (`image-generator`) with strict 1:1 fidelity (zero redesign/improvisation, exact aspect ratio preservation, clean transparency via border flood-fill chroma key + edge despill or original rounded-corner alpha preservation):
    - **License Badges**: `6 / 6` (`license_badge/0..5.png`, `885×597` 3× Retina, including full-rainbow L1 Master `5.png` via original alpha transfer).
    - **Story Chapter Banners**: `6 / 6` (`story_banner/info1..3`, `info_china`, `info_moonhill`, `info_extra`, `772×520` 4× Retina).
    - **Story Overworld Panoramic Maps**: `6 / 6` (`story_map/*.jpg`, `2984×1004` seamless cosine-crossfaded panoramas merged from `12 / 12` `3:2` Nano Banana tiles).
    - **Story Map Avatar & Dao Tip Emotions**: `1 / 1` (`story_img/dao01.png`, `320×328` 4× Retina) & `6 / 6` (`tip_img/dao1..6.png`, 3× Retina).
    - **Story VN Cutscene Backgrounds**: `34 / 35` (`scene_bg/*.jpg`, `1500×720` Q92; only `vill1` remaining).
    - **Driver's License Exam Guide Slides**: `19 / 71` (`challenge_img/00..05`, `10..14`, `16`, `1128×450`).
    - **Stitched Tip Slides & VN Character Portraits**: `1 / 88` (`tip_img/L2-1-1-01/02.jpg`) & `1 / 117` (`scene_char/다오_02.png`, `990×726` transparent PNG).
  - Remaining **285 / 371** jobs (`scene_bg_vill1`, 52 License exam slides, 29 minimaps, 87 stitched tip slides, 116 VN character sprites) paused cleanly on Nano Banana's rolling ~45-minute capacity quota (`HTTP 429 RESOURCE_EXHAUSTED`) and automatically fall back to original VFS assets until resumed.
- **Native HD Asset Overlay & Cache Busting** ([crates/kr-ui/src/campaign_api.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/campaign_api.rs), [crates/kr-ui/src/web_server.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/web_server.rs), [web/campaign.js](file:///Users/t/workspace/kartrider-rs/web/campaign.js)):
  - Added `campaign_hd_dir()` (`KR_CAMPAIGN_HD_DIR`, `./assets/campaign_hd`, `<exe>/../../assets/campaign_hd`) and `read_campaign_hd()` checked ahead of VFS across all 8 `/api/campaign_asset/<kind>/...` routes with seamless VFS fallback.
  - Appended `?v=${buildVer}` cache-busting to all 12 campaign image URLs in `web/campaign.js` and updated `campaign_license_story_apis_and_stitched_assets` to accept both `image/png` and `image/jpeg` payloads.
- **Verified Live in Chrome WebGPU (`20261206-obf46 WK`, 0 console errors)**:
  - Confirmed crisp Retina rendering across Story Mode Chapter Selection (`772×520`), Chapter 1 Overworld Map (`2984×1004` + `320×328` Dao avatar), Episode 1 VN Cutscene Theater (`1500×720` `vill5` + `990×726` `다오_02.png`), Driver's License Examination Rookie Lesson `01` (`1128×450` guide slides), and all `license_badge/1..6` (`885×597`) endpoints.

---

## [20261206-obf45] — 2026-12-06 — True Rec.709 Grayscale Unowned Previews & Owned-Only Kart Cycling

### Summary
- **True Monochrome Grayscale for Unowned Karts & Characters** ([crates/kr-render/src/shader_ui.wgsl](file:///Users/t/workspace/kartrider-rs/crates/kr-render/src/shader_ui.wgsl), [crates/kr-render/src/overlay.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-render/src/overlay.rs), [crates/kr-ui/src/menu_ui.rs](file:///Users/t/workspace/kartrider-rs/crates/kr-ui/src/menu_ui.rs)):
  - Added zero-overhead Rec.709 luminance desaturation (`tint.a < 0.0` flag in `fs_ui`, preserving premultiplied alpha exactness without expanding `UiVertex` or adding extra pipelines) so unowned 3D kart and rider previews render in crisp true monochrome grayscale and only appear in full color once owned/purchased.
- **Consistent Owned-First Sorting Across Garage, Character Picker & Keyboard Switching**:
  - Updated `step_value` (`cursor == 3`) to cycle strictly among owned karts so keyboard kart switching never mixes unowned shop karts into owned selection.
  - Added `MenuState::sorted_char_indices()` and brought Character Picker (`build_char_picker_modal`) into full visual parity with Kart Picker (equipped/owned riders up front in full color; unowned riders pushed back in frosted cool-slate true grayscale with metallic padlock and coin `购买` button).

---

## [20261206-obf44] — 2026-12-06 — Drift-End DirectInput SAB Ring, Motorcycle Floor Outline Fix & Garage Ownership UI

### Summary
1. **Drift-End Steering Fidelity (DirectInput `0x5aa680` / `0x836c50` Parity & 256B Lock-Free SPSC Event Ring)**:
   - Disassembled `kartrider_unpacked.exe` (`0x5aa680`, `0x836c50..0x836cdf`, `0x67e5c0`, `0x677465..0x677592`) and confirmed:
     - Original KartRider uses DirectInput's 32-entry make/break event FIFO (zero OS key-repeat) and drops scalar `kart->steer` (`+0x694`) to `0.0` if the *currently active* steer key is released even while the opposite arrow stays held (`0x836c9f` / `0x836cba`).
     - In `obf43`'s Phase 3 Worker Input SAB (`web/app.js` + `crates/kr-web/src/lib.rs`), OS `keydown (repeat: true)` during drift-end counter-steer overlap overwrote `steer_dir` back to the held drift arrow, causing releasing the drift arrow to trigger `0x836c9f` neutral (`0.0`) while holding the counter-steer arrow; level-only bitmask polling also dropped `<16.6 ms` re-taps (`点拉` / `小喷` / `点漂`) and always applied Left before Right.
   - Upgraded the Worker Input SAB from 64 B level-only bitmask to a **256-byte Lock-Free SPSC 32-entry DirectInput Event Ring** (`web/app.js`, `crates/kr-web/src/lib.rs`) ignoring OS `repeat` during active racing, preserving exact chronological make/break order and sub-frame taps with zero `postMessage` IPC.
2. **Motorcycle / Slim Kart Transparent Floor Triangles (`ReToonRigid` `0x8a5970` Parity)**:
   - Identified the exact cause on 30+ slim/motorcycle karts (`scooter`, `scooter2`, `bike1..bike27`, `whiteAngel`, `Brutus_Z7`, `STORM_Z7`): two horizontal `#FF00FF` colorkey width-padding triangles (`adj == [0xffff; 3]`, `face[19] == 0`) inside `seat` were emitting open-boundary ink ribbons (`scene.rs:768` ignored `face[19] == 0`) and inverted-hull backfaces (`hull_indices`).
   - Verified `0x8a5a8a..0x8a5ab5` and `0x8a5da0..0x8a5dcb` in `kartrider_unpacked.exe`: open boundary edges (`adj == 0xffff`) only emit outlines when `face[19] != 0`. Updated `push_toon_rigid` in `crates/kr-render/src/scene.rs` and added regression test `toon_rigid_skips_unflagged_open_boundary_floor_triangles_on_bikes`.
3. **Garage / Kart Picker Ownership Sorting, Gray-Out Visuals & Purchase Button**:
   - Added `MenuState::sorted_kart_indices()` (`crates/kr-ui/src/menu_ui.rs`) pushing all unowned karts to later pages behind the equipped kart (slot 0) and all owned karts; wired through pagination, 3D preview loading, and hit testing.
   - Added frosted cool-slate `garage_card_locked`, `pill_disabled`, and Nano Banana UI props (`crates/kr-ui/assets/kart_lock_badge.png` and `kart_buy_coin.png`) in `crates/kr-ui/src/hd_hud.rs`.
   - Split unowned card actions into a non-destructive grayed-out `未拥有` / `LOCKED` button (`PickKart` shows inline `未拥有 · 点击购买解锁`) and a dedicated glossy `购买 {price}` / `BUY {price}` button (`BuyKartBtn`, gold when affordable, muted slate-blue when insufficient Lucci).

---

## [20261206-obf43] — 2026-12-06 — WebGPU Zero-Jitter Pipeline (Phases 1–3) & Multi-Core Async Server

### Executive Summary

Executed a controlled 3-phase browser-engineering optimization experiment inside an isolated git worktree (`perf/phase1-3-offscreen-worker`), profiling every phase on single-tab Chrome WebGPU (`2133×1600` Retina MSAA=4 @ 60 Hz on AMD RDNA-1) across **8-racer Speed Race (`village_R01`)**, **Driver License (`Rookie Lesson 1`)**, and a **controlled A/B Main-Thread Contention Stress Test (`?stress=1`: 12 ms JSON/GC + DOM burst every 200 ms)**.

**Selected Production Architecture:** **Phase 1b + Phase 2 + Phase 3** (Dedicated Web Worker + `OffscreenCanvas` + 64-byte Lock-Free Input `SharedArrayBuffer` + Direct `WebEngine` without `winit` + Tight Byte-Exact Coalesced Dynamic GPU Vertex Buffer + Native WebGPU Mission HUD + Allocation-Free AudioWorklet SAB Ring + Automatic Main-Thread Fallback).

**Headline Results (Phase 0 Baseline `obf42` → Production `obf43`):**
- **Steady-state 8-racer Speed Race `wallDt > 20 ms` drops:** `43 / 2,400 frames (1.79%)` → **`0 / 2,250 frames (0.00%)`** across 37.5 consecutive seconds.
- **Steady-state worst-case frame-pacing jitter (`wallMax`):** `22.61 ms` median / `24.44 ms` worst → **`17.76 ms` median / `17.85 ms` worst** (`-6.59 ms` worst-case reduction).
- **WebGPU `queue.writeBuffer` IPC calls/frame:** `~18–25/frame` → **`3.4–5.3/frame`** (`4–5×` fewer IPC hops; strict `1.00 submit/frame`).
- **In-race DOM mutations over `<canvas>`:** `>12/window` (20 Hz `#mission-hud` + 200 ms `krAudioDiag`) → **`0/window`** (Direct Scanout hardware overlay preserved in all modes, including Story & Driver License).
- **Main-Thread Contention Stress Test (`?worker=0` MT vs `?worker=1` Dedicated Worker under identical 12 ms / 200 ms UI/GC bursts):**
  - `wallMax`: `19.51 ms` med / `20.06 ms` worst (MT) → **`17.78 ms` med / `18.21 ms` worst (WK)** with **`0 / 3,300` frames `> 20 ms`**.
  - `gpuDone p50 / p95`: `19.25 ms / 170.91 ms` (peaking at `217.31 ms / 422.18 ms` queue spiral on MT) → **`5.29 ms / 18.11 ms` flat on Dedicated Worker** (**3.6× lower median, 9.4× lower p95, and 35× lower than MT peak buildup**).
- **WASM & Glue Footprint (from removing `winit` on `wasm32`):**
  - WASM imports: `745` → **`632`** (`-113` JS↔WASM bridge stubs)
  - Raw WASM: `10,666,818 B` → **`10,350,836 B`** (`-316 KB`)
  - Hardened WASM: `9,122,897 B` → **`8,947,101 B`** (`-176 KB`, zero leaked paths/WGSL/export names)
  - Deflate vault `engine.z`: `4,353,385 B` → **`4,282,588 B`** (`-71 KB`)

---

### Quantitative Experimentation Matrix

All benchmarks collected with **single-tab Chrome WebGPU hygiene** (`tabCount === 1`, zero screenshots taken during steady-state measurement windows, AMD RDNA-1 `2133×1600` MSAA=4 `dpr=2`, 60 Hz VSync lock, `AudioWorklet` SAB 48 kHz).

#### 1. Steady-State 8-Racer Speed Race (`village_R01`)

| Phase / Variant | Windows (Frames) | `rafDt > 20 ms` | `wallDt > 20 ms` | `wallP95` (med) | `wallMax` (med / worst) | `workP50` | `ren` | `gpuDone` p50 / p95 | `wb/f` | `sub/f` | `dom/win` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **Phase 0** (`obf42` Baseline, `winit`) | 16 (2,400) | 0 | **43** | 18.23 ms | 22.61 / 24.44 ms | 0.67 ms | 0.50 ms | 12.46 / 27.63 ms | ~18–25 | 1.00 | >12 |
| **Phase 1b** (`dyn_vbuf` + WebGPU HUD + audio, `winit`) | 4 (600) | 0 | 2 | 17.54 ms | 19.45 / 21.25 ms | 0.77 ms | 0.62 ms | 14.27 / 19.88 ms | 4.98 | 1.00 | **0.0** |
| **Phase 2** (Direct `WebEngine` MT, no `winit`) | 4 (600) | 0 | **0** | 17.46 ms | 17.79 / 17.88 ms | 0.81 ms | 0.67 ms | 55.42 / 219.05 ms | 4.59 | 1.00 | **0.0** |
| **Phase 3** (Dedicated Worker + `OffscreenCanvas` + SAB) | 15 (2,250) | **0** | **0** | **17.44 ms** | **17.76 / 17.85 ms** | 1.11 ms | 1.09 ms | **16.49 / 40.84 ms** | **4.63** | **1.00** | **0.0** *(0.5 incl. transition tail)* |

#### 2. Steady-State Driver License (`Rookie Lesson 1`)

| Phase / Variant | Windows (Frames) | `rafDt > 20 ms` | `wallDt > 20 ms` | `wallP95` (med) | `wallMax` (med / worst) | `workP50` | `ren` | `gpuDone` p50 / p95 | `wb/f` | `dom/win` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **Phase 0** (`obf42` Baseline, 20 Hz DOM `#mission-hud`) | 12 (1,800) | 0 | 0 | 17.61 ms | 17.92 / 18.17 ms | 0.64 ms | 0.47 ms | 14.18 / 19.37 ms | ~18–25 | >50 |
| **Phase 1b** (Native WebGPU Mission HUD, `winit`) | 6 (901) | 0 | 10 | 18.08 ms | 22.49 / 25.81 ms | 0.53 ms | 0.68 ms | 14.21 / 32.51 ms | 3.40 | **0.0** |
| **Phase 2** (Direct `WebEngine` MT, no `winit`) | 7 (1,050) | 0 | **0** | **17.40 ms** | 17.74 / 18.42 ms | 0.56 ms | 0.52 ms | 16.75 / 26.45 ms | 3.95 | **0.0** |
| **Phase 3** (Dedicated Worker + `OffscreenCanvas` + SAB) | 6 (900) | **0** | **0** | 17.42 ms | **17.66 / 18.22 ms** | 0.68 ms | 0.66 ms | **11.46 / 25.05 ms** | **3.42** | **0.0** |

#### 3. Controlled A/B Main-Thread Contention Stress Test (`?stress=1`: 12 ms JSON/GC + DOM Burst Every 200 ms)

| Variant (8-racer Speed Race `village_R01`) | Windows (Frames) | `rafDt > 20 ms` | `wallDt > 20 ms` | `wallP95` (med) | `wallMax` (med / worst) | `workP50` | `ren` | `gpuDone` p50 / p95 (peak) | `dom/win` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **Phase 2 Main Thread** (`?worker=0&stress=1`) | 11 (1,650) | 0 | 1 | 18.23 ms | 19.51 / 20.06 ms | 0.91 ms | 0.79 ms | 19.25 / 170.91 ms *(peak 217.3 / 422.2 ms)* | 12.5 |
| **Phase 3 Dedicated Worker** (`?worker=1&stress=1`) | 22 (3,300) | **0** | **0** | **17.56 ms** | **17.78 / 18.21 ms** | 1.00 ms | **0.76 ms** | **5.29 / 18.11 ms** *(peak 7.4 / 34.3 ms)* | 12.5 |

#### 4. Build Artifact Size Progression

| Build | WASM Imports | Raw WASM | Hardened WASM | Vault `engine.z` | `app.min.js` | `wk.min.js` | `aw.min.js` |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Phase 0** (`obf42` Baseline) | 745 | ~10.4 MB | ~8.9 MB | ~4.19 MB | ~143 KB | — | 1.2 KB |
| **Phase 1b** (`perf1b`, +198 CJK glyphs + WebGPU HUD) | 745 | 10,666,818 B | 9,122,897 B | 4,353,385 B | 144,358 B | — | 1,169 B |
| **Phase 2** (`perf2`, removed `winit` on `wasm32`) | 631 | 10,350,413 B | 8,946,877 B | 4,282,543 B | 139,266 B | — | 1,169 B |
| **Phase 3 / Final** (`20261206-obf43`) | **632** | **10,350,836 B** | **8,947,101 B** | **4,282,588 B** | **145,377 B** | **58,925 B** | **1,169 B** |

---

### Detailed Changes Kept vs. Rolled Back

#### Kept — Phase 1b (Zero-Risk Jitter & WebGPU IPC Wins)
- **Coalesced Dynamic GPU Vertex Buffer** (`crates/kr-render/src/renderer.rs`): Replaced per-mesh dynamic `own_vbuf`/`own_hull_ibuf` uploads with a single shared `dyn_vbuf` + `DynamicVertexPool` backed by tight byte-exact merged dirty ranges (`DYN_V_MERGE_GAP_BYTES = 2048`), skipping full-slice `memcmp` for large animated riders (`count > 192`). Cut `queue.writeBuffer` calls from ~18–25/frame to 3.4–5.3/frame.
- **Native WebGPU Mission HUD & Extended CJK Atlas** (`crates/kr-ui/src/overlay_builder.rs`, `crates/kr-ui/src/cjk_font.rs`, `crates/kr-ui/assets/kart_ui_cjk_clean.png`, `web/campaign.js`): Moved the Story/License in-race `#mission-hud` pill and live hint toast off DOM into `OverlayRenderer` with exact click hit-testing (`重来`/`RETRY` and `退出`/`EXIT`). Extended Retina PingFang SC atlas from 971 → 1,169 glyphs (`36×33 = 1728×1584`) covering 100% of Story/License objectives, hints, and arrows with zero `?` fallback glyphs.
- **Direct Scanout Containment & Timer Gating** (`web/styles.css`, `web/app.js`, `web/audio-worklet.js`): Added `contain: strict` on `.canvas-frame`; gated 200 ms `document.body.dataset.krAudioDiag` DOM mutation timer strictly behind `?diag=1`; replaced the 25 ms foreground `setInterval` watchdog with a `visibilitychange`-driven background keep-alive + quiet 1000 ms safety net; eliminated per-refill `.subarray()` allocations in `pumpAudioRing()` and `audio-worklet.js` with an early ring-fill check before crossing JS→WASM.

#### Kept — Phase 2 (Direct `WebEngine`, Zero `winit` on `wasm32`)
- **Removed `winit` on `wasm32`** (`crates/kr-web/Cargo.toml`, `crates/kr-web/src/lib.rs`, `web/app.js`): Replaced `winit::event_loop` with a direct `WebEngine` driven by a single persistent `requestAnimationFrame(ts)` closure bound to `js_sys::global()`, native compositor `ts` timestamps, `CanvasSurfaceTarget::{Html, Offscreen}`, zero-reflow cached-rect pointer/key/resize listeners, and re-entrancy-safe `try_borrow_mut()` event draining. Eliminated 113 WASM imports and ~316 KB raw WASM.

#### Kept — Phase 3 (Dedicated Web Worker + `OffscreenCanvas` + Lock-Free SAB Input)
- **Off-Main-Thread Engine Worker** (`web/engine-worker.js`, `web/app.js`, `scripts/obfuscate_web.py`, `crates/kr-ui/src/web_server.rs`): Runs `WebEngine`, WebGPU command encoding & submission, `OffscreenCanvas` presentation, multiplayer WebSocket room client, ChaCha20 `.rho`/`.krp` pack streaming + `CacheStorage`, and direct `AudioWorklet` `SharedArrayBuffer` ring mixing entirely inside a Dedicated Web Worker (`web/dist/wk.min.js`, blocked from raw source serving in `web_server.rs`).
- **64-Byte Lock-Free Atomic Input SAB** (`crates/kr-web/src/lib.rs`, `web/app.js`): 16 × `i32` `SharedArrayBuffer` (`[0]` 14-bit driving key mask, `[1]` `last_steer_dir` for authentic `0x836c50` cutting-drift/counter-steer semantics, `[2]` monotonic atomic seq, `[3]` `ui_active` flag published by Worker). During active racing (`sab[3] == 0`), Main Thread sends **zero `postMessage` calls** for driving keys or mouse moves.
- **Automatic Main-Thread Fallback**: Gracefully falls back to Main-Thread Direct `WebEngine` on `?worker=0`, browsers without `OffscreenCanvas`+`SharedArrayBuffer`+`crossOriginIsolated`+WebGPU in Workers, or runtime Worker GPU init failure (replacing the transferred `<canvas>` cleanly).

#### Rolled Back / Discarded During Experimentation
- **Coarse 16 KiB block-rounded `DynamicVertexPool` uploads (`Phase 1` → rolled back in `Phase 1b`)**: Initial coalescing rounded dirty ranges to 16 KiB blocks and bridged gaps, accidentally re-uploading untouched FX tail buffers and doubling WASM `ren` time (`0.57–0.65 ms` → `1.21 ms`). Rolled back immediately in favor of tight byte-exact merged intervals (`2048 B` merge threshold), restoring `ren = 0.57–0.66 ms` while preserving `wb = 3.4–5.4/frame`.
- **Temporary `?diag=1&stress=1` contention harness**: Used exclusively in the isolated worktree for A/B stress verification and removed prior to merging into `main`.

#### Bugs Caught & Fixed During Experimentation
1. **Missing CJK glyphs (`?`) in Mission HUD hints (`Phase 1` → fixed in `Phase 1b`)**: `stage.rs` `set_hint(...)` strings contained 88 characters absent from `mission.rs`; scanned all `crates/kr-game/src/*.rs` literals and regenerated the 1,169-glyph Retina atlas.
2. **Synchronous JS↔WASM `RefCell` re-entrancy panic on `驾照考试` (`Phase 2`)**: Clicking `驾照考试` emitted `open_campaign` while `ENGINE` was mutably borrowed, causing `campaign.js` to call `kr_web_set_campaign_open(true)` re-entrantly. Fixed by deferring `drain_web_events()` whenever `ENGINE.try_borrow_mut()` is busy.
3. **Worker WebSocket event naming mismatch (`Phase 3`)**: Aligned `engine-worker.js` `ws_open`/`ws_closed` event names with `app.js` `handleRoomSocketEvent`.

---

## [85f63e8] — 2026-12-06 — Multi-Core Async `tokio` Server & Per-Room Actors

- Replaced `std::thread::spawn` + single-threaded `RoomHub` mutex in `crates/kr-ui/src/web_server.rs` with multi-threaded `tokio` (`16` workers) running independent per-room actors and bounded non-blocking per-client outbound queues (preventing slow clients from stalling active racers).

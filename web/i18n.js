// Unified Key-Based Web Localization Client (`LocaleTable`) backed by `/api/i18n/ui?lang=<code>`.
// Supports `"zh-CN"`, `"en"`, and any additional `<lang>.json` added under `content/locales/`.

const LANG_STORAGE_KEY = "kr_lang";

// Complete zero-latency built-in fallback tables synced from `content/locales/{zh-CN,en}.json`
// & `content/catalog/themes.json` so NO raw `campaign.*` or `web.*` key can EVER appear even
// before `/api/i18n/ui` responds or during a rolling server deploy. Live server responses from
// `/api/i18n/ui?lang=<code>` override these entries and enable extra languages dynamically.
const BOOT_STRINGS = {
  "zh-CN": {
    "campaign.6_classic_chapters_120_boom_hill_episodes": "6 大经典章节 · 120 话繁荣山丘冒险",
    "campaign.best": "最佳",
    "campaign.bonus": "附加",
    "campaign.ceremony.promoted": "恭喜晋升 · {label}！",
    "campaign.chapter_cleared_2000_lucci_300_rp": "章节完全通关！+2000 金币 · +300 经验",
    "campaign.chapters": "章节",
    "campaign.clear": "通关",
    "campaign.clear_2": "已通关",
    "campaign.click_or_press_space_enter": "点击画面或按 Space / Enter 继续 ▸",
    "campaign.close": "关闭",
    "campaign.close_2": "结束",
    "campaign.coach_dao_s_guide": "皮蛋教练指导",
    "campaign.coach_tips": "皮蛋指导",
    "campaign.driver_license": "驾照考试",
    "campaign.driver_license_loading": "驾照考试中心 · 加载中...",
    "campaign.ep_tag": "第{step}话",
    "campaign.ep_tag_pad": "第{step}话",
    "campaign.err.load_cutscene": "加载剧情失败: {err}",
    "campaign.err.load_license": "加载驾照数据失败: {err}",
    "campaign.err.load_story": "加载故事模式失败: {err}",
    "campaign.exam": "考核",
    "campaign.exam_guide": "教学图解",
    "campaign.exam_passed": "科目通过",
    "campaign.free": "自由",
    "campaign.got_it": "明白了",
    "campaign.kart": "指定车",
    "campaign.l": "圈",
    "campaign.label": "奖",
    "campaign.license": "驾照考试",
    "campaign.license_2": "驾照中心",
    "campaign.license_badge_synced_to_your_rider_profile": "驾照徽章已同步至个人车手档案",
    "campaign.loading_episode": "正在加载剧情与关卡...",
    "campaign.lobby": "返回大厅",
    "campaign.locked": "未解锁",
    "campaign.locked_2": "🔒 需先通过前置科目",
    "campaign.locked_3": "🔒 未解锁",
    "campaign.lucci": "金币",
    "campaign.map": "地图",
    "campaign.minimap": "赛道图",
    "campaign.mission_clear": "任务完成",
    "campaign.mode": "模式",
    "campaign.next": "下一页",
    "campaign.next.chapter": "下一章：{title} →",
    "campaign.next.episode": "下一话：{title} →",
    "campaign.next.exam": "下一科目：{title} →",
    "campaign.no_limit": "不限时",
    "campaign.objective": "考核目标",
    "campaign.open": "可挑战",
    "campaign.outstanding_driving_exam_passed": "表现出色，顺利通过考核！",
    "campaign.pass": "通过",
    "campaign.play_episode": "剧情挑战",
    "campaign.prev": "上一页",
    "campaign.result.coins_summary": " · 本局收集金币 {got}/{total}",
    "campaign.result.episode_cleared": "成功完成「{title}」！",
    "campaign.retry": "↻ 重试",
    "campaign.reward": "奖励",
    "campaign.rp": "经验",
    "campaign.scene": "剧情",
    "campaign.skip": "跳过 ⏭",
    "campaign.so_close_adjust_your_line_and_try_again": "距离成功仅差一步，调整节奏再试一次吧！",
    "campaign.start": "开始任务",
    "campaign.start_exam": "开始考试",
    "campaign.story": "故事模式",
    "campaign.story_map": "冒险地图",
    "campaign.story_mode": "故事模式",
    "campaign.story_mode_loading": "故事模式 · 加载中...",
    "campaign.story_synopsis": "查看剧情梗概",
    "campaign.time": "限时",
    "campaign.time_2": "用时",
    "campaign.track.academy": "{theme}驾校场地",
    "campaign.track.item": "{theme}道具赛道 {num}",
    "campaign.track.speed": "{theme}竞速赛道 {num}",
    "campaign.try_again": "挑战失败",
    "ui.mode.item_indi": "个人道具",
    "ui.mode.item_team": "组队道具",
    "ui.mode.speed_indi": "个人竞速",
    "ui.mode.speed_team": "组队竞速",
    "ui.mode.time_attack": "计时赛",
    "web.asset.loading_bgm": "正在加载{theme}音乐...",
    "web.asset.loading_theme": "正在加载{theme}主题...",
    "web.asset.loading_track": "正在加载{theme}赛道...",
    "web.audio_muted": "音效已静音",
    "web.audio_on": "音效已开启",
    "web.chat.placeholder": "输入聊天内容并按回车发送...",
    "web.connecting": "正在连接...",
    "web.doc_title": "跑跑卡丁车 · KartRider",
    "web.entering_boom_hill": "正在进入繁荣山丘...",
    "web.failed_to_start_mission_please_retry": "启动关卡失败，请重试",
    "web.loading_game_content": "正在加载游戏内容...",
    "web.loading_interface": "正在加载游戏界面...",
    "web.loading_karts": "正在加载卡丁车模型...",
    "web.loading_race_circuit": "正在加载赛道",
    "web.loading_race_items": "正在加载赛道道具...",
    "web.loading_riders": "正在加载车手角色...",
    "web.loading_sound_effects": "正在加载赛车音效...",
    "web.loading_soundtrack": "正在加载背景音乐...",
    "web.loading_themes": "正在加载主题资源...",
    "web.loading_track_theme": "正在加载赛道与主题资源...",
    "web.loading_tracks": "正在加载赛道数据...",
    "web.loading_tracks_themes": "正在加载赛道与主题...",
    "web.login.pass_label": "登录密码",
    "web.login.pass_placeholder": "选填",
    "web.login.submit": "进入游戏",
    "web.login.user_label": "车手昵称",
    "web.login.user_placeholder": "请输入昵称",
    "web.login.welcome": "欢迎回来，{name}！",
    "web.new_1_record": "刷新全服第一纪录！",
    "web.new_personal_best": "刷新个人最佳纪录！",
    "web.race.earned": "{tag} +{lucci} 金币",
    "web.race_complete": "完赛！",
    "web.race_transition.loading": "正在加载赛道",
    "web.reconnecting": "正在重新连接...",
    "web.shop.purchased": "购买成功！剩余金币：{lucci}",
    "web.step.all_loaded": "全部车手就绪 — 3, 2, 1, GO!",
    "web.step.assembling": "正在装配卡丁车、角色骨骼与音效库...",
    "web.step.compiling": "正在构建 3D 赛道模型、碰撞体与贴图...",
    "web.step.downloading": "正在下载 {count} 个赛道与车手资源包...",
    "web.step.fetching_ghost": "正在获取赛道影子与准备赛道资源...",
    "web.step.grid_ready": "发车格已就绪 — 3, 2, 1, GO!",
    "web.step.preparing": "正在准备发车格与赛道缓存资源...",
    "web.step.syncing": "正在同步发车格与倒计时信号灯...",
    "web.step.waiting_racers": "等待所有车手加载完成 ({progress})...",
    "web.toast.error": "提示: {msg}",
    "web.perf_hint.webgl": "当前浏览器正使用 WebGL 兼容模式，建议换用最新版 Chrome 或支持 WebGPU 的浏览器以获得更流畅的画面。",
    "web.perf_hint.gpu_jitter": "检测到图形渲染耗时超过刷新周期，可能引起画面抖动。建议切换到最新版 Chrome 或支持 WebGPU 的浏览器体验。",
    "web.perf_hint.gpu_jitter_chrome": "检测到图形渲染耗时超过刷新周期，可能引起画面抖动。请确认已开启浏览器硬件加速，或换用支持 WebGPU 的独立显卡。",
    "web.perf_hint.dismiss": "知道了",
    "web.unable_to_start_game_please_refresh_and_tr": "启动失败，请刷新页面重试。",
    "web.username_must_be_at_least_2_characters": "车手昵称至少需要 2 个字符。"
  },
  "en": {
    "campaign.6_classic_chapters_120_boom_hill_episodes": "6 Classic Chapters · 120 Boom Hill Episodes",
    "campaign.best": "BEST",
    "campaign.bonus": "BONUS",
    "campaign.ceremony.promoted": "PROMOTED · {labelUpper}!",
    "campaign.chapter_cleared_2000_lucci_300_rp": "CHAPTER CLEARED! +2000 LUCCI · +300 RP",
    "campaign.chapters": "CHAPTERS",
    "campaign.clear": "CLEAR",
    "campaign.clear_2": "CLEAR",
    "campaign.click_or_press_space_enter": "Click or press Space / Enter ▸",
    "campaign.close": "CLOSE",
    "campaign.close_2": "CLOSE",
    "campaign.coach_dao_s_guide": "COACH DAO'S GUIDE",
    "campaign.coach_tips": "COACH TIPS",
    "campaign.driver_license": "DRIVER LICENSE",
    "campaign.driver_license_loading": "DRIVER LICENSE · LOADING...",
    "campaign.ep_tag": "EP.{step}",
    "campaign.ep_tag_pad": "EP.{stepPad}",
    "campaign.err.load_cutscene": "Failed to load cutscene: {err}",
    "campaign.err.load_license": "Failed to load license data: {err}",
    "campaign.err.load_story": "Failed to load Story Mode: {err}",
    "campaign.exam": "EXAM",
    "campaign.exam_guide": "Exam Guide",
    "campaign.exam_passed": "EXAM PASSED",
    "campaign.free": "FREE",
    "campaign.got_it": "GOT IT",
    "campaign.kart": "KART",
    "campaign.l": "L",
    "campaign.label": "★",
    "campaign.license": "LICENSE",
    "campaign.license_2": "LICENSE",
    "campaign.license_badge_synced_to_your_rider_profile": "License badge synced to your rider profile",
    "campaign.loading_episode": "LOADING EPISODE...",
    "campaign.lobby": "LOBBY",
    "campaign.locked": "LOCKED",
    "campaign.locked_2": "🔒 LOCKED",
    "campaign.locked_3": "🔒 LOCKED",
    "campaign.lucci": "LUCCI",
    "campaign.map": "MAP",
    "campaign.minimap": "Minimap",
    "campaign.mission_clear": "MISSION CLEAR",
    "campaign.mode": "MODE",
    "campaign.next": "NEXT",
    "campaign.next.chapter": "NEXT CHAPTER: {title} →",
    "campaign.next.episode": "NEXT EP.{step}: {title} →",
    "campaign.next.exam": "NEXT: {title} →",
    "campaign.no_limit": "NO LIMIT",
    "campaign.objective": "OBJECTIVE",
    "campaign.open": "OPEN",
    "campaign.outstanding_driving_exam_passed": "Outstanding driving — exam passed!",
    "campaign.pass": "PASS",
    "campaign.play_episode": "PLAY EPISODE",
    "campaign.prev": "PREV",
    "campaign.result.coins_summary": " · Coins Collected {got}/{total}",
    "campaign.result.episode_cleared": "Episode \"{title}\" cleared!",
    "campaign.retry": "↻ RETRY",
    "campaign.reward": "REWARD",
    "campaign.rp": "RP",
    "campaign.scene": "SCENE",
    "campaign.skip": "SKIP ⏭",
    "campaign.so_close_adjust_your_line_and_try_again": "So close! Adjust your line and try again!",
    "campaign.start": "START",
    "campaign.start_exam": "START EXAM",
    "campaign.story": "STORY",
    "campaign.story_map": "STORY MAP",
    "campaign.story_mode": "STORY MODE",
    "campaign.story_mode_loading": "STORY MODE · LOADING...",
    "campaign.story_synopsis": "Story Synopsis",
    "campaign.time": "TIME",
    "campaign.time_2": "TIME",
    "campaign.track.academy": "{theme} Academy",
    "campaign.track.item": "{theme} Item {num}",
    "campaign.track.speed": "{theme} Speed {num}",
    "campaign.try_again": "TRY AGAIN",
    "ui.mode.item_indi": "ITEM SOLO",
    "ui.mode.item_team": "ITEM TEAM",
    "ui.mode.speed_indi": "SPEED SOLO",
    "ui.mode.speed_team": "SPEED TEAM",
    "ui.mode.time_attack": "TIME ATTACK",
    "web.asset.loading_bgm": "Loading {theme} soundtrack...",
    "web.asset.loading_theme": "Loading {theme} theme...",
    "web.asset.loading_track": "Loading {theme} track...",
    "web.audio_muted": "Audio Muted",
    "web.audio_on": "Audio On",
    "web.chat.placeholder": "TYPE A MESSAGE AND PRESS ENTER...",
    "web.connecting": "Connecting...",
    "web.doc_title": "KartRider · PopKart",
    "web.entering_boom_hill": "Entering Boom Hill...",
    "web.failed_to_start_mission_please_retry": "Failed to start mission. Please retry.",
    "web.loading_game_content": "Loading game content...",
    "web.loading_interface": "Loading interface...",
    "web.loading_karts": "Loading karts...",
    "web.loading_race_circuit": "LOADING RACE CIRCUIT",
    "web.loading_race_items": "Loading race items...",
    "web.loading_riders": "Loading riders...",
    "web.loading_sound_effects": "Loading sound effects...",
    "web.loading_soundtrack": "Loading soundtrack...",
    "web.loading_themes": "Loading themes...",
    "web.loading_track_theme": "Loading track & theme...",
    "web.loading_tracks": "Loading tracks...",
    "web.loading_tracks_themes": "Loading tracks & themes...",
    "web.login.pass_label": "PASSWORD",
    "web.login.pass_placeholder": "Optional",
    "web.login.submit": "PLAY",
    "web.login.user_label": "RIDER NAME",
    "web.login.user_placeholder": "Name",
    "web.login.welcome": "Welcome, {name}!",
    "web.new_1_record": "NEW #1 RECORD!",
    "web.new_personal_best": "NEW PERSONAL BEST!",
    "web.race.earned": "{tag} +{lucci} LUCCI",
    "web.race_complete": "RACE COMPLETE!",
    "web.race_transition.loading": "LOADING RACE CIRCUIT",
    "web.reconnecting": "Reconnecting...",
    "web.shop.purchased": "Purchased! Remaining Lucci: {lucci}",
    "web.step.all_loaded": "All racers loaded — 3, 2, 1, GO!",
    "web.step.assembling": "Assembling karts, characters & sound bank...",
    "web.step.compiling": "Compiling 3D circuit geometry, physics & textures...",
    "web.step.downloading": "Downloading {count} track & rider packs...",
    "web.step.fetching_ghost": "Fetching track ghost and preparing track...",
    "web.step.grid_ready": "Starting grid ready — 3, 2, 1, GO!",
    "web.step.preparing": "Preparing race grid and track cache...",
    "web.step.syncing": "Synchronizing starting grid & countdown lights...",
    "web.step.waiting_racers": "Waiting for all racers ({progress})...",
    "web.toast.error": "Error: {msg}",
    "web.perf_hint.webgl": "Running in WebGL compatibility mode. For smoother graphics, try the latest Chrome or a browser with WebGPU support.",
    "web.perf_hint.gpu_jitter": "Graphics rendering is taking longer than your display's VSync budget, which may cause stutter. Try switching to Chrome or a browser with WebGPU support.",
    "web.perf_hint.gpu_jitter_chrome": "Graphics rendering is exceeding your display's VSync budget, which may cause stutter. Make sure browser hardware acceleration is enabled for WebGPU.",
    "web.perf_hint.dismiss": "Got it",
    "web.unable_to_start_game_please_refresh_and_tr": "Unable to start game. Please refresh and try again.",
    "web.username_must_be_at_least_2_characters": "Username must be at least 2 characters."
  }
};

const BOOT_THEMES = {
  "zh-CN": {
    "village": "城镇",
    "forest": "森林",
    "desert": "沙漠",
    "ice": "冰河",
    "tomb": "墓地",
    "mine": "矿山",
    "northeu": "太空",
    "factory": "工厂",
    "pirate": "海盗",
    "china": "华夏",
    "castle": "城堡",
    "moonhill": "月光",
    "gold": "黄金",
    "fairy": "童话",
    "nymph": "精灵",
    "beach": "海滨",
    "wkc": "世界赛道",
    "world": "世界",
    "jurassic": "侏罗纪",
    "nemo": "积木",
    "sword": "刀剑",
    "abyss": "深海",
    "god": "神之国度",
    "olympos": "奥林匹斯",
    "camelot": "亚瑟传说",
    "fengshen": "封神传说",
    "maple": "冒险岛",
    "mabi": "洛奇",
    "brodi": "布罗帝",
    "mechanic": "机械战场",
    "steam": "蒸汽朋克",
    "transformer": "变形金刚",
    "park": "游乐园",
    "korea": "韩国",
    "xyy": "喜羊羊"
  },
  "en": {
    "village": "Village",
    "forest": "Forest",
    "desert": "Desert",
    "ice": "Ice",
    "tomb": "Tomb",
    "mine": "Mine",
    "northeu": "Northeu",
    "factory": "Factory",
    "pirate": "Pirate",
    "china": "China",
    "castle": "Castle",
    "moonhill": "Moonhill",
    "gold": "Golden",
    "fairy": "Fairyland",
    "nymph": "Nymph",
    "beach": "Beach",
    "wkc": "WKC",
    "world": "World",
    "jurassic": "Jurassic",
    "nemo": "Nemo",
    "sword": "Sword",
    "abyss": "Abyss",
    "god": "Myth",
    "olympos": "Olympus",
    "camelot": "Camelot",
    "fengshen": "Fengshen",
    "maple": "Maple",
    "mabi": "Mabinogi",
    "brodi": "Brodi",
    "mechanic": "Mechanic",
    "steam": "Steam",
    "transformer": "Transformer",
    "park": "Park",
    "korea": "Korea",
    "xyy": "Pleasant Goat"
  }
};

export function normalizeLang(raw) {
  const s = String(raw || "").trim();
  if (!s) return "zh-CN";
  const low = s.toLowerCase().replace("_", "-");
  if (low === "zh" || low === "cn" || low === "zh-cn" || low === "zh-hans") return "zh-CN";
  if (low === "en" || low.startsWith("en-")) return "en";
  return s;
}

const initialLang = (() => {
  try {
    const qp = new URLSearchParams(window.location.search).get("lang");
    if (qp && qp.trim()) {
      const norm = normalizeLang(qp);
      localStorage.setItem(LANG_STORAGE_KEY, norm);
      return norm;
    }
    const saved = localStorage.getItem(LANG_STORAGE_KEY);
    return saved ? normalizeLang(saved) : "zh-CN";
  } catch (_) {
    return "zh-CN";
  }
})();

const bundles = new Map();
const inflight = new Map();
let activeLang = initialLang;

export const i18n = {
  normalizeLang,

  getLang() {
    return activeLang;
  },

  isCjk(lang = activeLang) {
    return normalizeLang(lang).toLowerCase().startsWith("zh");
  },

  async load(lang = activeLang) {
    const code = normalizeLang(lang);
    if (bundles.has(code)) return bundles.get(code);
    if (inflight.has(code)) return inflight.get(code);
    const p = fetch(`/api/i18n/ui?lang=${encodeURIComponent(code)}`, { cache: "no-store" })
      .then((r) => (r.ok ? r.json() : null))
      .then((data) => {
        if (data && data.strings) {
          bundles.set(code, { strings: data.strings, themes: data.themes || {} });
          return bundles.get(code);
        }
        return null;
      })
      .catch(() => null)
      .finally(() => {
        inflight.delete(code);
      });
    inflight.set(code, p);
    return p;
  },

  async setLang(lang) {
    activeLang = normalizeLang(lang);
    try {
      localStorage.setItem(LANG_STORAGE_KEY, activeLang);
    } catch (_) {}
    await this.load(activeLang);
    return activeLang;
  },

  t(key, vars = null, lang = activeLang) {
    const code = normalizeLang(lang);
    const loaded = bundles.get(code)?.strings;
    let val =
      (loaded && Object.prototype.hasOwnProperty.call(loaded, key) ? loaded[key] : null) ??
      BOOT_STRINGS[code]?.[key] ??
      bundles.get("zh-CN")?.strings?.[key] ??
      bundles.get("en")?.strings?.[key] ??
      BOOT_STRINGS["zh-CN"]?.[key] ??
      BOOT_STRINGS["en"]?.[key] ??
      key;
    if (vars && typeof val === "string") {
      for (const [k, v] of Object.entries(vars)) {
        val = val.replaceAll(`{${k}}`, String(v ?? ""));
      }
    }
    return val;
  },

  themeName(prefix, lang = activeLang) {
    const code = normalizeLang(lang);
    const low = String(prefix || "").trim().toLowerCase();
    const map = bundles.get(code)?.themes;
    if (map && map[low]) return map[low];
    const boot = BOOT_THEMES[code] || BOOT_THEMES["zh-CN"];
    if (boot && boot[low]) return boot[low];
    return null;
  },
};

export default i18n;

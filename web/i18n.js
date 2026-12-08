// Unified Key-Based Web Localization Client (`LocaleTable`) backed by `/api/i18n/ui?lang=<code>`.
// Supports `"zh-CN"`, `"en"`, and any additional `<lang>.json` added under `content/locales/`.

const LANG_STORAGE_KEY = "kr_lang";

// First-paint & boot-flow fallback strings before `/api/i18n/ui` finishes loading.
const BOOT_STRINGS = {
  "zh-CN": {
    "web.doc_title": "跑跑卡丁车 · KartRider",
    "web.login.user_label": "车手昵称",
    "web.login.user_placeholder": "请输入昵称",
    "web.login.pass_label": "登录密码",
    "web.login.pass_placeholder": "选填",
    "web.login.submit": "进入游戏",
    "web.login.welcome": "欢迎回来，{name}！",
    "web.connecting": "正在连接...",
    "web.reconnecting": "正在重新连接...",
    "web.entering_boom_hill": "正在进入繁荣山丘...",
    "web.loading_tracks_themes": "正在加载赛道与主题...",
    "web.loading_track_theme": "正在加载赛道与主题资源...",
    "web.loading_tracks": "正在加载赛道数据...",
    "web.loading_themes": "正在加载主题资源...",
    "web.loading_soundtrack": "正在加载背景音乐...",
    "web.loading_sound_effects": "正在加载赛车音效...",
    "web.loading_riders": "正在加载车手角色...",
    "web.loading_karts": "正在加载卡丁车模型...",
    "web.loading_interface": "正在加载游戏界面...",
    "web.loading_race_items": "正在加载赛道道具...",
    "web.loading_game_content": "正在加载游戏内容...",
    "web.loading_race_circuit": "正在加载赛道",
    "web.race_transition.loading": "正在加载赛道",
    "web.step.preparing": "正在准备发车格与赛道缓存资源...",
    "web.chat.placeholder": "输入聊天内容并按回车发送...",
    "ui.mode.speed_indi": "个人竞速",
    "campaign.driver_license_loading": "驾照考试中心 · 加载中...",
    "campaign.story_mode_loading": "故事模式 · 加载中...",
    "campaign.loading_episode": "正在加载剧情与关卡...",
    "campaign.click_or_press_space_enter": "点击画面或按 Space / Enter 继续 ▸",
    "campaign.map": "地图",
    "campaign.skip": "跳过 ⏭",
    "campaign.close_2": "结束",
    "campaign.ep_tag": "第{step}话",
  },
  en: {
    "web.doc_title": "KartRider · PopKart",
    "web.login.user_label": "RIDER NAME",
    "web.login.user_placeholder": "Name",
    "web.login.pass_label": "PASSWORD",
    "web.login.pass_placeholder": "Optional",
    "web.login.submit": "PLAY",
    "web.login.welcome": "Welcome, {name}!",
    "web.connecting": "Connecting...",
    "web.reconnecting": "Reconnecting...",
    "web.entering_boom_hill": "Entering Boom Hill...",
    "web.loading_tracks_themes": "Loading tracks & themes...",
    "web.loading_track_theme": "Loading track & theme...",
    "web.loading_tracks": "Loading tracks...",
    "web.loading_themes": "Loading themes...",
    "web.loading_soundtrack": "Loading soundtrack...",
    "web.loading_sound_effects": "Loading sound effects...",
    "web.loading_riders": "Loading riders...",
    "web.loading_karts": "Loading karts...",
    "web.loading_interface": "Loading interface...",
    "web.loading_race_items": "Loading race items...",
    "web.loading_game_content": "Loading game content...",
    "web.loading_race_circuit": "LOADING RACE CIRCUIT",
    "web.race_transition.loading": "LOADING RACE CIRCUIT",
    "web.step.preparing": "Preparing race grid and track cache...",
    "web.chat.placeholder": "TYPE A MESSAGE AND PRESS ENTER...",
    "ui.mode.speed_indi": "SPEED SOLO",
    "campaign.driver_license_loading": "DRIVER LICENSE · LOADING...",
    "campaign.story_mode_loading": "STORY MODE · LOADING...",
    "campaign.loading_episode": "LOADING EPISODE...",
    "campaign.click_or_press_space_enter": "Click or press Space / Enter ▸",
    "campaign.map": "MAP",
    "campaign.skip": "SKIP ⏭",
    "campaign.close_2": "CLOSE",
    "campaign.ep_tag": "EP.{step}",
  },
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
    return null;
  },
};

export default i18n;

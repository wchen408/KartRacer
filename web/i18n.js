// Unified Key-Based Web Localization Client (`LocaleTable`) backed by `/api/i18n/ui?lang=<code>`.
// Supports `"zh-CN"`, `"en"`, and any additional `<lang>.json` added under `content/locales/`.

const LANG_STORAGE_KEY = "kr_lang";

// Minimal boot-time fallback for first-paint login DOM labels before `/api/i18n/ui` completes.
const BOOT_STRINGS = {
  "zh-CN": {
    "web.doc_title": "跑跑卡丁车 · KartRider",
    "web.login.user_label": "车手昵称",
    "web.login.user_placeholder": "请输入昵称",
    "web.login.pass_label": "登录密码",
    "web.login.pass_placeholder": "选填",
    "web.login.submit": "进入游戏",
    "web.race_transition.loading": "正在加载赛道",
    "web.chat.placeholder": "输入聊天内容并按回车发送...",
  },
  en: {
    "web.doc_title": "KartRider · PopKart",
    "web.login.user_label": "RIDER NAME",
    "web.login.user_placeholder": "Name",
    "web.login.pass_label": "PASSWORD",
    "web.login.pass_placeholder": "Optional",
    "web.login.submit": "PLAY",
    "web.race_transition.loading": "LOADING RACE CIRCUIT",
    "web.chat.placeholder": "TYPE A MESSAGE AND PRESS ENTER...",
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

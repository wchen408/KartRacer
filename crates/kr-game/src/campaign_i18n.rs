//! Shared generic campaign localization loader (`content/locales/index.json` +
//! `content/locales/campaign/<lang>.json`) with native disk overrides and auto-discovery
//! of additional `<lang>.json` files.
//!
//! Embedded only on non-`wasm32` targets so the WebAssembly runtime bundle stays lean
//! (browsers receive localized Story & License payloads over `/api/story/*` and `/api/license/*`).

use std::sync::OnceLock;

use kr_store::LocaleTable;
#[cfg(not(target_arch = "wasm32"))]
use kr_store::load_content_json;

#[cfg(not(target_arch = "wasm32"))]
const EMBED_LOCALE_INDEX: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/locales/index.json"));
#[cfg(not(target_arch = "wasm32"))]
const EMBED_CAMPAIGN_ZH: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../content/locales/campaign/zh-CN.json"
));
#[cfg(not(target_arch = "wasm32"))]
const EMBED_CAMPAIGN_EN: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../content/locales/campaign/en.json"
));

/// Returns the global campaign [`LocaleTable`] loaded from `content/locales/campaign/*.json`.
pub fn campaign_locales() -> &'static LocaleTable {
    static TABLE: OnceLock<LocaleTable> = OnceLock::new();
    TABLE.get_or_init(load_campaign_locales)
}

/// Builds a fresh campaign [`LocaleTable`] (preferring external `content/` files on native).
pub fn load_campaign_locales() -> LocaleTable {
    #[allow(unused_mut)]
    let mut table = LocaleTable::new("zh-CN");
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Ok(idx) = load_content_json("locales/index.json", EMBED_LOCALE_INDEX) {
            table.load_index_json(&idx);
        }
        let _ = table.load_bundle("zh-CN", "locales/campaign/zh-CN.json", EMBED_CAMPAIGN_ZH);
        let _ = table.load_bundle("en", "locales/campaign/en.json", EMBED_CAMPAIGN_EN);
        // Auto-discover any additional language JSONs dropped into `content/locales/campaign/`.
        table.discover_external_dir("locales/campaign");
    }
    table
}

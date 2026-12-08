//! Generic key-based localization (`LocaleTable`) supporting arbitrary language codes
//! (`"zh-CN"`, `"en"`, and any newly dropped `<lang>.json` bundle), nested JSON namespaces,
//! fallback chains, and `{placeholder}` template interpolation.

use std::collections::HashMap;

use crate::json::{JsonValue, load_content_json};

/// Metadata describing one registered language bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocaleMeta {
    pub code: String,
    pub native_name: String,
    pub aliases: Vec<String>,
    pub fallback: String,
}

/// Multi-language key-value localization table loaded from external JSON bundles.
#[derive(Debug, Clone, Default)]
pub struct LocaleTable {
    locales: Vec<LocaleMeta>,
    /// `canonical_lang_code -> (flat_dotted_key -> localized_string)`.
    bundles: HashMap<String, HashMap<String, String>>,
    /// `lowercased_alias -> canonical_lang_code`.
    alias_to_code: HashMap<String, String>,
    default_code: String,
}

impl LocaleTable {
    pub fn new(default_code: impl Into<String>) -> Self {
        Self {
            locales: Vec::new(),
            bundles: HashMap::new(),
            alias_to_code: HashMap::new(),
            default_code: default_code.into(),
        }
    }

    /// Registers a language's metadata (code, native name, aliases, fallback chain).
    pub fn register_locale(&mut self, meta: LocaleMeta) {
        let canon = meta.code.clone();
        self.alias_to_code
            .insert(canon.to_ascii_lowercase(), canon.clone());
        for a in &meta.aliases {
            self.alias_to_code
                .insert(a.trim().to_ascii_lowercase(), canon.clone());
        }
        if self.default_code.is_empty() {
            self.default_code = canon.clone();
        }
        if let Some(existing) = self.locales.iter_mut().find(|m| m.code == canon) {
            *existing = meta;
        } else {
            self.locales.push(meta);
        }
    }

    /// Loads locale metadata definitions from a manifest JSON (`locales/index.json`).
    pub fn load_index_json(&mut self, val: &JsonValue) {
        if let Some(def) = val.get_str("default") {
            if !def.trim().is_empty() {
                self.default_code = def.trim().to_string();
            }
        }
        if let Some(arr) = val.get_array("locales") {
            for item in arr {
                let Some(code) = item.get_str("code").filter(|s| !s.trim().is_empty()) else {
                    continue;
                };
                let native_name = item
                    .get_str("nativeName")
                    .unwrap_or(code)
                    .to_string();
                let aliases = item
                    .get("aliases")
                    .map(JsonValue::as_string_vec)
                    .unwrap_or_default();
                let fallback = item
                    .get_str("fallback")
                    .unwrap_or(self.default_code.as_str())
                    .to_string();
                self.register_locale(LocaleMeta {
                    code: code.to_string(),
                    native_name,
                    aliases,
                    fallback,
                });
            }
        }
    }

    /// Merges a JSON object (flat or nested) into `lang_code`'s translation dictionary.
    /// Nested objects are flattened using `.` separators (e.g. `{"lobby": {"play": "Play"}}`
    /// becomes `"lobby.play" -> "Play"`). Unregistered language codes (e.g. a newly dropped
    /// `ja.json` or `ko.json`) are automatically registered as distinct locales.
    pub fn merge_json(&mut self, lang_code: &str, val: &JsonValue) {
        let trimmed = lang_code.trim();
        if trimmed.is_empty() {
            return;
        }
        let low = trimmed.to_ascii_lowercase().replace('_', "-");
        let canon = if let Some(existing) = self.alias_to_code.get(&low) {
            existing.clone()
        } else {
            let fallback = self.default_code().to_string();
            self.register_locale(LocaleMeta {
                code: trimmed.to_string(),
                native_name: trimmed.to_string(),
                aliases: Vec::new(),
                fallback,
            });
            trimmed.to_string()
        };
        let map = self.bundles.entry(canon).or_default();
        flatten_json_strings("", val, map);
    }

    /// Convenience loader combining `load_content_json` + `merge_json`.
    pub fn load_bundle(
        &mut self,
        lang_code: &str,
        rel_path: &str,
        embedded_default: &'static str,
    ) -> Result<(), String> {
        let val = load_content_json(rel_path, embedded_default)?;
        self.merge_json(lang_code, &val);
        Ok(())
    }

    /// On native targets, scans `content/<dir_rel>/*.json` to auto-discover any additional
    /// user-supplied language bundles (e.g. `ja.json`, `ko.json`, `es.json`) without recompiling!
    #[cfg(not(target_arch = "wasm32"))]
    pub fn discover_external_dir(&mut self, dir_rel: &str) {
        let Some(root) = crate::json::external_content_root() else {
            return;
        };
        let dir = root.join(dir_rel.trim_start_matches('/'));
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if stem.eq_ignore_ascii_case("index") {
                continue;
            }
            if let Ok(txt) = std::fs::read_to_string(&path) {
                if let Ok(val) = JsonValue::parse(&txt) {
                    self.merge_json(stem, &val);
                }
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn discover_external_dir(&mut self, _dir_rel: &str) {}

    /// Resolves any language tag or alias (`"zh"`, `"zh-CN"`, `"en-US"`, `"ja"`) to its
    /// registered canonical language code (or returns the default code if unknown).
    pub fn normalize_lang<'a>(&'a self, raw: &'a str) -> &'a str {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return self.default_code();
        }
        let low = trimmed.to_ascii_lowercase().replace('_', "-");
        if let Some(canon) = self.alias_to_code.get(&low) {
            return canon.as_str();
        }
        // Prefix match (`zh-TW` -> `zh`, `en-GB` -> `en`).
        if let Some((prefix, _)) = low.split_once('-') {
            if let Some(canon) = self.alias_to_code.get(prefix) {
                return canon.as_str();
            }
        }
        if self.bundles.contains_key(trimmed) {
            return trimmed;
        }
        self.default_code()
    }

    /// Returns the index of `lang` in `locales` (for lock-free `AtomicUsize` active-language lookup).
    pub fn lang_index(&self, raw: &str) -> usize {
        let canon = self.normalize_lang(raw);
        self.locales
            .iter()
            .position(|m| m.code == canon)
            .unwrap_or(0)
    }

    /// Returns the canonical language code at `index` (falling back to default).
    pub fn code_at(&self, index: usize) -> &str {
        self.locales
            .get(index)
            .map(|m| m.code.as_str())
            .unwrap_or_else(|| self.default_code())
    }

    pub fn default_code(&self) -> &str {
        if self.default_code.is_empty() {
            "zh-CN"
        } else {
            self.default_code.as_str()
        }
    }

    pub fn locales(&self) -> &[LocaleMeta] {
        &self.locales
    }

    /// Looks up `key` in `lang`, walking `lang -> meta.fallback -> default_code`.
    pub fn try_get<'a>(&'a self, lang: &str, key: &str) -> Option<&'a str> {
        let canon = self.normalize_lang(lang);
        if let Some(v) = self.bundles.get(canon).and_then(|m| m.get(key)) {
            return Some(v.as_str());
        }
        if let Some(meta) = self.locales.iter().find(|m| m.code == canon) {
            if !meta.fallback.is_empty() && meta.fallback != canon {
                if let Some(v) = self.bundles.get(&meta.fallback).and_then(|m| m.get(key)) {
                    return Some(v.as_str());
                }
            }
        }
        let def = self.default_code();
        if def != canon {
            if let Some(v) = self.bundles.get(def).and_then(|m| m.get(key)) {
                return Some(v.as_str());
            }
        }
        None
    }

    /// Looks up `key` in `lang`, returning `fallback` when missing.
    pub fn get_or<'a>(&'a self, lang: &str, key: &str, fallback: &'a str) -> &'a str {
        self.try_get(lang, key).unwrap_or(fallback)
    }

    /// Looks up `key` in `lang`, falling back to the raw `key` itself so missing keys are obvious.
    pub fn get<'a>(&'a self, lang: &'a str, key: &'a str) -> &'a str {
        self.try_get(lang, key).unwrap_or(key)
    }

    /// Formats a localized template string by replacing `{name}` placeholders.
    pub fn fmt(&self, lang: &str, key: &str, args: &[(&str, &str)]) -> String {
        let mut out = self.get(lang, key).to_string();
        for &(k, v) in args {
            let needle = format!("{{{k}}}");
            if out.contains(&needle) {
                out = out.replace(&needle, v);
            }
        }
        out
    }

    /// Returns a flat map of every resolved string for `lang` (merged on top of fallback),
    /// serialized cleanly as JSON for `/api/i18n/ui?lang=...`.
    pub fn bundle_to_json(&self, lang: &str) -> String {
        let canon = self.normalize_lang(lang);
        let mut merged: Vec<(&String, &String)> = Vec::new();
        let mut seen: HashMap<&str, usize> = HashMap::new();

        let def = self.default_code();
        if let Some(def_map) = self.bundles.get(def) {
            for (k, v) in def_map {
                seen.insert(k.as_str(), merged.len());
                merged.push((k, v));
            }
        }
        if let Some(meta) = self.locales.iter().find(|m| m.code == canon) {
            if !meta.fallback.is_empty() && meta.fallback != def {
                if let Some(fb_map) = self.bundles.get(&meta.fallback) {
                    for (k, v) in fb_map {
                        if let Some(&idx) = seen.get(k.as_str()) {
                            merged[idx] = (k, v);
                        } else {
                            seen.insert(k.as_str(), merged.len());
                            merged.push((k, v));
                        }
                    }
                }
            }
        }
        if canon != def {
            if let Some(cur_map) = self.bundles.get(canon) {
                for (k, v) in cur_map {
                    if let Some(&idx) = seen.get(k.as_str()) {
                        merged[idx] = (k, v);
                    } else {
                        seen.insert(k.as_str(), merged.len());
                        merged.push((k, v));
                    }
                }
            }
        }
        merged.sort_by(|a, b| a.0.cmp(b.0));

        let mut s = String::with_capacity(merged.len() * 36 + 64);
        s.push_str("{\"lang\":\"");
        s.push_str(&crate::models::escape_json(canon));
        s.push_str("\",\"strings\":{");
        for (i, (k, v)) in merged.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push('"');
            s.push_str(&crate::models::escape_json(k));
            s.push_str("\":\"");
            s.push_str(&crate::models::escape_json(v));
            s.push('"');
        }
        s.push_str("}}");
        s
    }

    /// Exposes the raw string map for a canonical locale (used by CJK font coverage tests).
    pub fn raw_bundle(&self, lang: &str) -> Option<&HashMap<String, String>> {
        let canon = self.normalize_lang(lang);
        self.bundles.get(canon)
    }
}

fn flatten_json_strings(prefix: &str, val: &JsonValue, out: &mut HashMap<String, String>) {
    match val {
        JsonValue::Str(s) => {
            if !prefix.is_empty() {
                out.insert(prefix.to_string(), s.clone());
            }
        }
        JsonValue::Object(entries) => {
            for (k, v) in entries {
                let next = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten_json_strings(&next, v, out);
            }
        }
        JsonValue::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                let next = if prefix.is_empty() {
                    i.to_string()
                } else {
                    format!("{prefix}.{i}")
                };
                flatten_json_strings(&next, item, out);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_table_resolves_aliases_fallbacks_and_templates() {
        let mut tbl = LocaleTable::new("zh-CN");
        tbl.register_locale(LocaleMeta {
            code: "zh-CN".into(),
            native_name: "简体中文".into(),
            aliases: vec!["zh".into(), "cn".into()],
            fallback: "en".into(),
        });
        tbl.register_locale(LocaleMeta {
            code: "en".into(),
            native_name: "English".into(),
            aliases: vec!["en-US".into()],
            fallback: "zh-CN".into(),
        });
        tbl.merge_json(
            "zh-CN",
            &JsonValue::parse(r#"{"greet":"你好，{name}！","onlyZh":"仅中文"}"#).unwrap(),
        );
        tbl.merge_json(
            "en",
            &JsonValue::parse(r#"{"greet":"Hello, {name}!"}"#).unwrap(),
        );

        assert_eq!(tbl.normalize_lang("zh"), "zh-CN");
        assert_eq!(tbl.normalize_lang("en-GB"), "en");
        assert_eq!(tbl.fmt("zh", "greet", &[("name", "皮蛋")]), "你好，皮蛋！");
        assert_eq!(tbl.fmt("en", "greet", &[("name", "Dao")]), "Hello, Dao!");
        assert_eq!(tbl.get("en", "onlyZh"), "仅中文");

        // Dynamically dropping an unregistered 3rd language (`ja`) creates a separate locale
        // without overwriting `zh-CN` and falls back to `zh-CN` for untranslated keys.
        tbl.merge_json(
            "ja",
            &JsonValue::parse(r#"{"greet":"こんにちは、{name}！"}"#).unwrap(),
        );
        assert_eq!(tbl.normalize_lang("ja"), "ja");
        assert_eq!(tbl.normalize_lang("ja-JP"), "ja");
        assert_eq!(tbl.fmt("ja", "greet", &[("name", "ダオ")]), "こんにちは、ダオ！");
        assert_eq!(tbl.get("ja", "onlyZh"), "仅中文");
        assert_eq!(tbl.fmt("zh-CN", "greet", &[("name", "皮蛋")]), "你好，皮蛋！");
    }
}

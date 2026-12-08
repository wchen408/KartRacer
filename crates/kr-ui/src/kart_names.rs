//! Kart display name & engine-generation lookups backed by `content/catalog/karts.json`.

use kr_store::kart_catalog_cfg;

#[inline]
pub fn lookup_kart_name_by_id(kart_id: i16, lang: &str) -> Option<&'static str> {
    kart_catalog_cfg().lookup_name_by_id(kart_id, lang)
}

#[inline]
pub fn lookup_kart_name_by_folder(folder: &str, lang: &str) -> Option<&'static str> {
    kart_catalog_cfg().lookup_name_by_folder(folder, lang)
}

/// Returns `true` when `token` appears in uppercase ASCII/UTF-8 `text` as a standalone
/// engine-generation marker (`SR`, `Z7`, `PRO`, `R4`, `G3`, `E2`, `C1`, `HT`).
fn has_gen_token(text: &str, token: &str, allow_variant_suffix: bool) -> bool {
    let up = text.to_ascii_uppercase();
    let bytes = up.as_bytes();
    let tbytes = token.as_bytes();
    let tlen = tbytes.len();
    if tlen == 0 || bytes.len() < tlen {
        return false;
    }
    let mut start = 0usize;
    while let Some(rel) = up[start..].find(token) {
        let pos = start + rel;
        let before_ok = pos == 0 || !bytes[pos - 1].is_ascii_alphanumeric();
        let after_pos = pos + tlen;
        let after_ok = if after_pos >= bytes.len() {
            true
        } else {
            let next = bytes[after_pos];
            if !next.is_ascii_alphanumeric() {
                true
            } else if allow_variant_suffix {
                let tail = &up[after_pos..];
                let multi = ["GT", "SE", "LE", "XE", "X9", "PC"];
                let multi_ok = multi.iter().any(|suf| {
                    tail.starts_with(suf)
                        && tail
                            .as_bytes()
                            .get(suf.len())
                            .is_none_or(|b| !b.is_ascii_alphanumeric())
                });
                let single_ok =
                    matches!(next, b'X' | b'N' | b'W' | b'E' | b'B' | b'S' | b'Z' | b'T' | b'A')
                        && tail
                            .as_bytes()
                            .get(1)
                            .is_none_or(|b| !b.is_ascii_alphanumeric());
                multi_ok || single_ok
            } else {
                false
            }
        };
        if before_ok && after_ok {
            return true;
        }
        start = pos + 1;
    }
    false
}

fn detect_engine_gen_from_text(text: &str) -> Option<u8> {
    const TOKENS: &[(u8, &str, bool)] = &[
        (12, "V1", false),
        (9, "NEW", false),
        (8, "HT", false),
        (7, "Z7", true),
        (6, "SR", true),
        (5, "PRO", true),
        (4, "R4", true),
        (3, "G3", true),
        (2, "E2", true),
        (1, "C1", true),
    ];
    for &(engine_gen, tok, allow_suf) in TOKENS {
        if has_gen_token(text, tok, allow_suf) {
            return Some(engine_gen);
        }
    }
    None
}

/// Resolves a kart's canonical engine generation number (`1=C1 .. 7=Z7 .. 12=V1`, `0=special`).
pub fn kart_engine_gen(kart_id: i16, folder: &str, xml_grade: u8) -> u8 {
    if let Some(cn) = lookup_kart_name_by_id(kart_id, "zh-CN") {
        if let Some(g) = detect_engine_gen_from_text(cn) {
            return g;
        }
    }
    if let Some(en) = lookup_kart_name_by_id(kart_id, "en") {
        if let Some(g) = detect_engine_gen_from_text(en) {
            return g;
        }
    }
    if xml_grade > 0 {
        return xml_grade;
    }
    if let Some(g) = detect_engine_gen_from_text(folder) {
        return g;
    }
    0
}

#[inline]
pub fn kart_engine_gen_sort_key(engine_gen: u8) -> u8 {
    if engine_gen == 0 { u8::MAX } else { engine_gen }
}

#[inline]
pub fn kart_engine_gen_label(engine_gen: u8) -> &'static str {
    kart_catalog_cfg().engine_gen_label(engine_gen)
}

#[inline]
pub fn kart_engine_gen_badge_color(engine_gen: u8, owned: bool) -> [f32; 4] {
    kart_catalog_cfg().engine_gen_badge_color(engine_gen, owned)
}

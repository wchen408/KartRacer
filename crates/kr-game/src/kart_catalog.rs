//! Full `itemTable.xml` kart catalog synchronizing every shipped kart's 3D VFS model folder
//! (`KartRider/kart/<folder>/model.1s`), numeric `kart_id` (`kart_specs_1001.bin`), grade, and
//! default color ID so visuals and physics never drift out of sync.

use std::collections::{HashMap, HashSet};

use kr_proto::kart_spec::KART_SPEC_COUNT;
use kr_rho::Vfs;

use crate::course::{decode_xml_text, extract_xml_attr};

/// One playable kart entry linking its exact `itemTable.xml` `kart_id` to its VFS 3D folder.
#[derive(Debug, Clone)]
pub struct KartEntry {
    pub kart_id: i16,
    pub folder: String,
    pub grade: u8,
    pub sub_cat: u8,
    pub org_color_id: u8,
}

/// Complete catalog of shipped karts parsed from `KartRider/etc/itemTable.xml` and verified
/// against actual VFS `KartRider/kart/<folder>/model.1s` models and `kart_specs_1001.bin`.
#[derive(Debug, Clone, Default)]
pub struct KartCatalog {
    entries: Vec<KartEntry>,
    by_id: HashMap<i16, usize>,
    by_folder_lower: HashMap<String, usize>,
}

impl KartCatalog {
    pub fn load(vfs: &Vfs) -> Self {
        // 1) Scan VFS packs for every actual 3D kart directory containing `model.1s`, preserving exact case.
        let mut vfs_folders: HashMap<String, String> = HashMap::new();
        for pack in vfs.packs() {
            let prefix = pack.meta.vfs_prefix.trim_end_matches('/');
            for e in pack.archive.files() {
                let full = format!("{prefix}/{}", e.rel_path);
                let low = full.to_ascii_lowercase();
                if low.starts_with("kartrider/kart/") && low.ends_with("/model.1s") {
                    if let Some(seg) = full.split('/').nth(2) {
                        vfs_folders
                            .entry(seg.to_ascii_lowercase())
                            .or_insert_with(|| seg.to_string());
                    }
                }
            }
        }

        // When `kart.rho` exists in `aaa.pk` but has not been downloaded/mounted yet (e.g. WASM web
        // bootstrap), allow the curated starter karts from `itemTable.xml` to appear in the menu.
        let unmounted_kart_pack = vfs_folders.is_empty()
            && vfs
                .manifest()
                .archives
                .iter()
                .any(|a| a.file_name.eq_ignore_ascii_case("kart.rho"));
        let karts_cfg = kr_store::kart_catalog_cfg();
        let starter_karts = &karts_cfg.starter_folders;

        // 2) Parse `KartRider/etc/itemTable.xml` for `<kart id='...' name='...' .../>` records.
        let mut parsed: Vec<KartEntry> = Vec::new();
        let mut seen_ids: HashSet<i16> = HashSet::new();
        let mut seen_folders: HashSet<String> = HashSet::new();
        let xml_bytes = vfs
            .read("KartRider/etc/itemTable.xml")
            .or_else(|_| vfs.read("etc/itemTable.xml"));
        if let Ok(bytes) = xml_bytes {
            let txt = decode_xml_text(&bytes);
            for line in txt.lines() {
                if !line.contains("<kart ") {
                    continue;
                }
                let Some(id) = extract_xml_attr(line, "id").and_then(|s| s.trim().parse::<i16>().ok()) else {
                    continue;
                };
                if id < 0 || (id as usize) >= KART_SPEC_COUNT || seen_ids.contains(&id) {
                    continue;
                }
                let Some(raw_name) = extract_xml_attr(line, "name") else {
                    continue;
                };
                let trimmed = raw_name.trim();
                let low = trimmed.to_ascii_lowercase();
                let real_folder = if let Some(found) = vfs_folders.get(&low) {
                    found.clone()
                } else if unmounted_kart_pack
                    && starter_karts.iter().any(|s| s.eq_ignore_ascii_case(&low))
                {
                    trimmed.to_string()
                } else {
                    continue;
                };
                let grade = extract_xml_attr(line, "grade")
                    .and_then(|s| s.trim().parse::<u8>().ok())
                    .unwrap_or(0);
                let sub_cat = extract_xml_attr(line, "subCat")
                    .and_then(|s| s.trim().parse::<u8>().ok())
                    .unwrap_or(0);
                let org_color_id = extract_xml_attr(line, "orgColorId")
                    .and_then(|s| s.trim().parse::<u8>().ok())
                    .unwrap_or(0);
                seen_ids.insert(id);
                seen_folders.insert(low);
                parsed.push(KartEntry {
                    kart_id: id,
                    folder: real_folder.clone(),
                    grade,
                    sub_cat,
                    org_color_id,
                });
            }
        }

        // Always include the classic Practice Kart (`板车` / `practice0`, `kart_id = 0`) whenever
        // `practice0/model.1s` is present in VFS (or during unmounted web bootstrap), because
        // original `itemTable.xml` omits built-in `kart_id = 0` from the shop item table.
        if !seen_ids.contains(&0)
            && (vfs_folders.contains_key("practice0") || unmounted_kart_pack)
        {
            let folder = vfs_folders
                .get("practice0")
                .cloned()
                .unwrap_or_else(|| "practice0".to_string());
            seen_ids.insert(0);
            seen_folders.insert("practice0".to_string());
            parsed.push(KartEntry {
                kart_id: 0,
                folder,
                grade: 0,
                sub_cat: 0,
                org_color_id: 0,
            });
        }

        // 3) Order karts by engine generation (`1=C1, 2=E2, 3=G3, 4=R4, 5=PRO, 6=SR, 7=Z7, 8+=HT...`,
        //    unclassified `0` last), placing iconic flagship models first within each generation,
        //    then remaining models by ascending `kart_id`.
        let preferred_folders = &karts_cfg.preferred_folders;
        parsed.sort_by_key(|e| {
            let gen_key = if e.grade == 0 { u8::MAX } else { e.grade };
            let pref_rank = preferred_folders
                .iter()
                .position(|p| e.folder.eq_ignore_ascii_case(p))
                .unwrap_or(usize::MAX);
            (gen_key, pref_rank, e.kart_id)
        });
        let mut entries = parsed;

        // Fallback if VFS had no `itemTable.xml`
        if entries.is_empty() {
            entries.push(KartEntry {
                kart_id: 0,
                folder: "practice0".to_string(),
                grade: 0,
                sub_cat: 0,
                org_color_id: 0,
            });
        }

        let mut by_id = HashMap::with_capacity(entries.len());
        let mut by_folder_lower = HashMap::with_capacity(entries.len());
        for (idx, e) in entries.iter().enumerate() {
            by_id.insert(e.kart_id, idx);
            by_folder_lower
                .entry(e.folder.to_ascii_lowercase())
                .or_insert(idx);
        }

        Self {
            entries,
            by_id,
            by_folder_lower,
        }
    }

    pub fn playable(&self) -> &[KartEntry] {
        &self.entries
    }

    pub fn by_id(&self, kart_id: i16) -> Option<&KartEntry> {
        self.by_id.get(&kart_id).map(|&i| &self.entries[i])
    }

    pub fn by_folder(&self, folder: &str) -> Option<&KartEntry> {
        self.by_folder_lower
            .get(&folder.to_ascii_lowercase())
            .map(|&i| &self.entries[i])
    }

    /// Finds a kart by numeric `kart_id` (e.g. `"114"`), exact folder name (`"cotton7"`),
    /// or case-insensitive prefix/substring match.
    pub fn find(&self, query: &str) -> Option<&KartEntry> {
        let q = query.trim();
        if let Ok(id) = q.parse::<i16>() {
            if let Some(e) = self.by_id(id) {
                return Some(e);
            }
        }
        let low = q.to_ascii_lowercase();
        if let Some(e) = self.by_folder(&low) {
            return Some(e);
        }
        self.entries
            .iter()
            .find(|e| e.folder.to_ascii_lowercase().starts_with(&low))
            .or_else(|| {
                self.entries
                    .iter()
                    .find(|e| e.folder.to_ascii_lowercase().contains(&low))
            })
    }
}

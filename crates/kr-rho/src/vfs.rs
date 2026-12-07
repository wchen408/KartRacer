//! Unified KartRider Virtual Filesystem (VFS) backed by `aaa.pk` + `.rho` packs.

use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;

use crate::binxml::{BinXmlNode, PkArchiveEntry, PkManifest};
use crate::krp::{KRP_MAGIC, KrpArchive};
use crate::rho::{RhoArchive, RhoError, RhoFileEntry};

/// Unified archive backend supporting both classic `.rho` and expansion `.krp` (`KRP1`) packs.
#[derive(Debug)]
pub enum PackArchive {
    Rho(RhoArchive),
    Krp(KrpArchive),
}

impl PackArchive {
    pub fn files(&self) -> impl Iterator<Item = &RhoFileEntry> {
        let iter: Box<dyn Iterator<Item = &RhoFileEntry> + '_> = match self {
            PackArchive::Rho(a) => Box::new(a.files()),
            PackArchive::Krp(a) => Box::new(a.files()),
        };
        iter
    }

    pub fn read_file_bytes(&self, rel_path: &str) -> Result<Vec<u8>, RhoError> {
        match self {
            PackArchive::Rho(a) => a.read_file_bytes(rel_path),
            PackArchive::Krp(a) => a.read_file_bytes(rel_path),
        }
    }

    pub fn read_entry(&self, entry: &RhoFileEntry) -> Result<Vec<u8>, RhoError> {
        match self {
            PackArchive::Rho(a) => a.read_entry(entry),
            PackArchive::Krp(a) => a.read_file_bytes(&entry.rel_path),
        }
    }
}

/// Mounted pack archive within the VFS.
#[derive(Debug)]
pub struct MountedPack {
    pub meta: PkArchiveEntry,
    pub path: PathBuf,
    pub archive: PackArchive,
}

/// Returns the KartRider workspace root directory (containing `Cargo.toml` and `assets/packs/`).
///
/// Resolution order:
/// 1. Current working directory if it contains `assets/packs/aaa.pk` (or legacy `data/aaa.pk`)
/// 2. Ancestors of the running executable (`target/release/kartrider` -> `<repo>`)
/// 3. Compile-time workspace root (`<CARGO_MANIFEST_DIR>/../..` of `kr-rho`)
#[cfg(not(target_arch = "wasm32"))]
pub fn workspace_root() -> PathBuf {
    let has_packs = |dir: &Path| {
        dir.join("assets").join("packs").join("aaa.pk").is_file()
            || dir.join("data").join("aaa.pk").is_file()
    };
    if let Ok(cwd) = std::env::current_dir() {
        if has_packs(&cwd) {
            return cwd;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors().skip(1) {
            if has_packs(anc) {
                return anc.to_path_buf();
            }
        }
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Resolves the KartRider pack directory (`assets/packs/`) containing `aaa.pk`, `extra.pk`, `.rho`, and `.krp` packs.
///
/// Resolution order:
/// 1. `KR_DATA_DIR` environment variable (if set and contains `aaa.pk`)
/// 2. `./assets/packs` (or legacy `./data`) relative to the current working directory
/// 3. `<ancestor>/assets/packs` (or macOS `<ancestor>/Resources/assets/packs` / legacy `data`) from the executable
/// 4. `<workspace_root>/assets/packs` (compile-time repo root)
#[cfg(not(target_arch = "wasm32"))]
pub fn default_data_dir() -> PathBuf {
    let find_under = |base: &Path| -> Option<PathBuf> {
        for rel in [
            Path::new("assets/packs"),
            Path::new("Resources/assets/packs"),
            Path::new("data"),
            Path::new("Resources/data"),
        ] {
            let p = base.join(rel);
            if p.join("aaa.pk").is_file() {
                return Some(p);
            }
        }
        None
    };
    if let Ok(env_dir) = std::env::var("KR_DATA_DIR") {
        let p = PathBuf::from(env_dir);
        if p.join("aaa.pk").is_file() {
            return p;
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        if let Some(p) = find_under(&cwd) {
            return p;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors().skip(1) {
            if let Some(p) = find_under(anc) {
                return p;
            }
        }
    }
    if let Some(repo) = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
    {
        if let Some(p) = find_under(repo) {
            return p;
        }
    }
    PathBuf::from("assets/packs")
}

/// Resolves a writable directory for test render captures and verification artifacts.
/// Uses `KR_TEST_OUT_DIR` if set, otherwise `<workspace_root>/target/test-artifacts`.
#[cfg(not(target_arch = "wasm32"))]
pub fn default_test_output_dir() -> PathBuf {
    let dir = std::env::var("KR_TEST_OUT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| workspace_root().join("target").join("test-artifacts"));
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Locates an optional sibling P3587 expansion directory (`<data_dir>/../data_p3587` or `<data_dir>`)
/// containing `extra.pk`.
#[cfg(not(target_arch = "wasm32"))]
pub fn extra_data_dir_for(data_dir: &Path) -> Option<PathBuf> {
    if data_dir.join("extra.pk").is_file() {
        return Some(data_dir.to_path_buf());
    }
    if let Some(parent) = data_dir.parent() {
        let sib = parent.join("data_p3587");
        if sib.join("extra.pk").is_file() {
            return Some(sib);
        }
    }
    None
}

/// Parses an `extra.pk` TSV manifest (`file_name\tvfs_prefix\tkey` per line, `#` comments ignored).
pub fn parse_extra_manifest(bytes: &[u8]) -> Result<Vec<PkArchiveEntry>, RhoError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| RhoError::InvalidBinXml("extra.pk is not valid UTF-8".into()))?;
    let mut out = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let Some(file_name) = parts.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(vfs_prefix) = parts.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let key = parts
            .next()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let media_size = parts
            .next()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(0);
        out.push(PkArchiveEntry {
            vfs_prefix: vfs_prefix.to_string(),
            file_name: file_name.to_string(),
            key,
            data_hash: 0,
            media_size,
        });
    }
    Ok(out)
}

/// Complete read-only virtual filesystem across `data/aaa.pk` and `.rho` packs.
#[derive(Debug)]
pub struct Vfs {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    data_dir: PathBuf,
    manifest: PkManifest,
    packs: Vec<MountedPack>,
    by_filename: HashMap<String, usize>,
    by_filename_lower: HashMap<String, usize>,
    vfs_index: HashMap<String, (usize, String)>,
    vfs_index_lower: HashMap<String, (usize, String)>,
    memory_files: HashMap<String, Vec<u8>>,
}

fn index_archive_entries(
    entry: &PkArchiveEntry,
    archive: &PackArchive,
    idx: usize,
    vfs_index: &mut HashMap<String, (usize, String)>,
    vfs_index_lower: &mut HashMap<String, (usize, String)>,
) {
    // Store both `KartRider/...` and stripped `track/...` forms in the lookup index.
    let prefix_with_root = entry.vfs_prefix.trim_end_matches('/');
    let prefix_no_root = prefix_with_root
        .strip_prefix("KartRider/")
        .unwrap_or(prefix_with_root);

    for file in archive.files() {
        let rel = &file.rel_path;
        let full_key = format!("{prefix_with_root}/{rel}");
        let short_key = if prefix_no_root.is_empty() {
            rel.clone()
        } else {
            format!("{prefix_no_root}/{rel}")
        };
        vfs_index_lower.insert(full_key.to_ascii_lowercase(), (idx, rel.clone()));
        vfs_index_lower.insert(short_key.to_ascii_lowercase(), (idx, rel.clone()));
        vfs_index.insert(full_key, (idx, rel.clone()));
        vfs_index.insert(short_key, (idx, rel.clone()));
    }
}

impl Vfs {
    /// Mount an `aaa.pk` manifest with no packs loaded yet (for progressive WebAssembly mounting).
    pub fn from_pk_bytes(pk_bytes: &[u8]) -> Result<Self, RhoError> {
        let manifest = PkManifest::parse(pk_bytes)?;
        let cap = manifest.archives.len();
        Ok(Self {
            data_dir: PathBuf::new(),
            manifest,
            packs: Vec::with_capacity(cap),
            by_filename: HashMap::with_capacity(cap),
            by_filename_lower: HashMap::with_capacity(cap),
            vfs_index: HashMap::new(),
            vfs_index_lower: HashMap::new(),
            memory_files: HashMap::new(),
        })
    }

    /// Appends additional `.krp`/`.rho` pack entries from an `extra.pk` manifest (deduplicated by filename).
    pub fn merge_extra_manifest(&mut self, extra_pk_bytes: &[u8]) -> Result<usize, RhoError> {
        let entries = parse_extra_manifest(extra_pk_bytes)?;
        let mut added = 0usize;
        for entry in entries {
            if !self
                .manifest
                .archives
                .iter()
                .any(|a| a.file_name.eq_ignore_ascii_case(&entry.file_name))
            {
                self.manifest.archives.push(entry);
                added += 1;
            }
        }
        Ok(added)
    }

    /// Mount `data_dir` using `data_dir/aaa.pk`, plus any optional sibling `data_p3587/extra.pk` expansion.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_data_dir(data_dir: impl AsRef<Path>) -> Result<Self, RhoError> {
        let data_dir = data_dir.as_ref().to_path_buf();
        let pk_bytes = fs::read(data_dir.join("aaa.pk"))?;
        let mut manifest = PkManifest::parse(&pk_bytes)?;

        let mut packs = Vec::with_capacity(manifest.archives.len());
        let mut by_filename = HashMap::with_capacity(manifest.archives.len());
        let mut by_filename_lower = HashMap::with_capacity(manifest.archives.len());
        let mut vfs_index = HashMap::new();
        let mut vfs_index_lower = HashMap::new();

        for entry in &manifest.archives {
            let path = data_dir.join(&entry.file_name);
            let archive = PackArchive::Rho(RhoArchive::open(&path, entry.key)?);
            let idx = packs.len();
            index_archive_entries(entry, &archive, idx, &mut vfs_index, &mut vfs_index_lower);
            by_filename_lower.insert(entry.file_name.to_ascii_lowercase(), idx);
            by_filename.insert(entry.file_name.clone(), idx);
            packs.push(MountedPack {
                meta: entry.clone(),
                path,
                archive,
            });
        }

        // Automatically overlay sibling `data_p3587/extra.pk` (or `data_dir/extra.pk`) if present.
        if let Some(extra_dir) = extra_data_dir_for(&data_dir) {
            if let Ok(extra_bytes) = fs::read(extra_dir.join("extra.pk")) {
                if let Ok(extra_entries) = parse_extra_manifest(&extra_bytes) {
                    for entry in extra_entries {
                        let path = extra_dir.join(&entry.file_name);
                        if !path.is_file() {
                            continue;
                        }
                        let archive = if entry.file_name.to_ascii_lowercase().ends_with(".krp") {
                            PackArchive::Krp(KrpArchive::open(&path, entry.key)?)
                        } else {
                            PackArchive::Rho(RhoArchive::open(&path, entry.key)?)
                        };
                        let idx = packs.len();
                        index_archive_entries(
                            &entry,
                            &archive,
                            idx,
                            &mut vfs_index,
                            &mut vfs_index_lower,
                        );
                        by_filename_lower.insert(entry.file_name.to_ascii_lowercase(), idx);
                        by_filename.insert(entry.file_name.clone(), idx);
                        if !manifest
                            .archives
                            .iter()
                            .any(|a| a.file_name.eq_ignore_ascii_case(&entry.file_name))
                        {
                            manifest.archives.push(entry.clone());
                        }
                        packs.push(MountedPack {
                            meta: entry,
                            path,
                            archive,
                        });
                    }
                }
            }
        }

        Ok(Self {
            data_dir,
            manifest,
            packs,
            by_filename,
            by_filename_lower,
            vfs_index,
            vfs_index_lower,
            memory_files: HashMap::new(),
        })
    }

    /// Mount an in-memory `.rho` or `.krp` pack matching an entry in `self.manifest` (idempotent if already mounted).
    pub fn mount_pack_bytes(&mut self, file_name: &str, bytes: Vec<u8>) -> Result<bool, RhoError> {
        let lower_name = file_name.to_ascii_lowercase();
        if self.by_filename_lower.contains_key(&lower_name) {
            return Ok(false);
        }
        let entry = self
            .manifest
            .archives
            .iter()
            .find(|a| a.file_name.eq_ignore_ascii_case(file_name))
            .cloned()
            .ok_or_else(|| RhoError::FileNotFound(file_name.to_string()))?;
        let archive = if bytes.starts_with(KRP_MAGIC) {
            PackArchive::Krp(KrpArchive::from_bytes(bytes, entry.key)?)
        } else {
            PackArchive::Rho(RhoArchive::from_bytes(bytes, entry.key)?)
        };
        let idx = self.packs.len();
        index_archive_entries(
            &entry,
            &archive,
            idx,
            &mut self.vfs_index,
            &mut self.vfs_index_lower,
        );
        self.by_filename_lower.insert(lower_name, idx);
        self.by_filename.insert(entry.file_name.clone(), idx);
        self.packs.push(MountedPack {
            path: PathBuf::from(&entry.file_name),
            meta: entry,
            archive,
        });
        Ok(true)
    }

    pub fn has_pack(&self, file_name: &str) -> bool {
        self.by_filename_lower
            .contains_key(&file_name.to_ascii_lowercase())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn manifest(&self) -> &PkManifest {
        &self.manifest
    }

    pub fn packs(&self) -> &[MountedPack] {
        &self.packs
    }

    pub fn total_files(&self) -> usize {
        self.packs.iter().map(|p| p.archive.files().count()).sum()
    }

    pub fn pack_by_filename(&self, file_name: &str) -> Option<&MountedPack> {
        self.by_filename
            .get(file_name)
            .or_else(|| self.by_filename_lower.get(&file_name.to_ascii_lowercase()))
            .map(|&idx| &self.packs[idx])
    }

    /// Inserts a single lightweight virtual file in memory (e.g. browser-fetched podium `.1s`/`.png`
    /// assets so WASM does not have to download the entire 59 MB `stuff.rho` archive).
    pub fn insert_memory_file(&mut self, vfs_path: &str, bytes: Vec<u8>) {
        let normalized = vfs_path.replace('\\', "/");
        let trimmed = normalized.trim_start_matches('/');
        let short = trimmed.strip_prefix("KartRider/").unwrap_or(trimmed);
        let full = if trimmed.starts_with("KartRider/") {
            trimmed.to_string()
        } else {
            format!("KartRider/{short}")
        };
        self.memory_files.insert(short.to_ascii_lowercase(), bytes.clone());
        self.memory_files.insert(full.to_ascii_lowercase(), bytes);
    }

    /// Fast O(1) presence check without decompressing the underlying block.
    pub fn contains(&self, vfs_path: &str) -> bool {
        let normalized = vfs_path.replace('\\', "/");
        let trimmed = normalized.trim_start_matches('/');
        let lower = trimmed.to_ascii_lowercase();
        self.memory_files.contains_key(&lower)
            || self.vfs_index.contains_key(trimmed)
            || self.vfs_index_lower.contains_key(&lower)
    }

    /// Resolve a virtual path (e.g. `track/village/R01/track_cn.1s` or `KartRider/kart/Brutus_Z7/param.bml`).
    pub fn read(&self, vfs_path: &str) -> Result<Vec<u8>, RhoError> {
        let normalized = vfs_path.replace('\\', "/");
        let trimmed = normalized.trim_start_matches('/');
        let lower = trimmed.to_ascii_lowercase();
        if let Some(bytes) = self.memory_files.get(&lower) {
            return Ok(bytes.clone());
        }
        if let Some((idx, rel)) = self.vfs_index.get(trimmed) {
            return self.packs[*idx].archive.read_file_bytes(rel);
        }
        if let Some((idx, rel)) = self.vfs_index_lower.get(&lower) {
            return self.packs[*idx].archive.read_file_bytes(rel);
        }
        Err(RhoError::FileNotFound(vfs_path.to_string()))
    }

    /// Read and parse a `.bml` file from a virtual path.
    pub fn read_bml(&self, vfs_path: &str) -> Result<BinXmlNode, RhoError> {
        let bytes = self.read(vfs_path)?;
        BinXmlNode::parse(&bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mounts_shipped_data_and_reads_assets() {
        let data_dir = default_data_dir();
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(&data_dir).expect("open_data_dir failed");
        assert!(vfs.packs().len() >= 407);
        assert!(vfs.total_files() >= 26636);

        let track = vfs
            .read("track/village_R01/track_cn.1s")
            .expect("missing village_R01 track_cn.1s");
        assert!(track.starts_with(&[0xaa, 0x47, 0x98, 0x05]));

        let castle = vfs
            .read("track/castle_S01/track.1s")
            .expect("missing castle_S01 track.1s");
        assert!(castle.starts_with(&[0xaa, 0x47, 0x98, 0x05]));

        if extra_data_dir_for(&data_dir).is_some() {
            for extra_id in ["fengshen_R01", "maple_R01", "world_R01", "abyss_R01", "camelot_R01"] {
                let bytes = vfs
                    .read(&format!("track/{extra_id}/track.1s"))
                    .unwrap_or_else(|e| panic!("missing expansion track {extra_id}: {e}"));
                assert!(bytes.starts_with(&[0xaa, 0x47, 0x98, 0x05]));
            }
        }

        let bml = vfs
            .read_bml("kart/Brutus_Z7/param.bml")
            .expect("missing Brutus_Z7 param.bml");
        assert_eq!(bml.tag, "BodyParam");
        assert_eq!(bml.attr("ForwardAccelForce"), Some("140.0"));
    }
}

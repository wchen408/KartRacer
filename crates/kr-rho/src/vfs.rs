//! Unified KartRider Virtual Filesystem (VFS) backed by `aaa.pk` + `.rho` packs.

use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;

use crate::binxml::{BinXmlNode, PkArchiveEntry, PkManifest};
use crate::rho::{RhoArchive, RhoError};

/// Mounted pack archive within the VFS.
#[derive(Debug)]
pub struct MountedPack {
    pub meta: PkArchiveEntry,
    pub path: PathBuf,
    pub archive: RhoArchive,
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
    archive: &RhoArchive,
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

    /// Mount `data_dir` using `data_dir/aaa.pk` (or overriding filename).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_data_dir(data_dir: impl AsRef<Path>) -> Result<Self, RhoError> {
        let data_dir = data_dir.as_ref().to_path_buf();
        let pk_bytes = fs::read(data_dir.join("aaa.pk"))?;
        let manifest = PkManifest::parse(&pk_bytes)?;

        let mut packs = Vec::with_capacity(manifest.archives.len());
        let mut by_filename = HashMap::with_capacity(manifest.archives.len());
        let mut by_filename_lower = HashMap::with_capacity(manifest.archives.len());
        let mut vfs_index = HashMap::new();
        let mut vfs_index_lower = HashMap::new();

        for entry in &manifest.archives {
            let path = data_dir.join(&entry.file_name);
            let archive = RhoArchive::open(&path, entry.key)?;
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

    /// Mount an in-memory `.rho` pack matching an entry in `self.manifest` (idempotent if already mounted).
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
        let archive = RhoArchive::from_bytes(bytes, entry.key)?;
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
        let data_dir = Path::new("/Users/t/.gemini/antigravity/scratch/KartRider-Native/data");
        if !data_dir.join("aaa.pk").exists() {
            return;
        }
        let vfs = Vfs::open_data_dir(data_dir).expect("open_data_dir failed");
        assert_eq!(vfs.packs().len(), 407);
        assert_eq!(vfs.total_files(), 26636);

        let track = vfs
            .read("track/village_R01/track_cn.1s")
            .expect("missing village_R01 track_cn.1s");
        assert!(track.starts_with(&[0xaa, 0x47, 0x98, 0x05]));

        let castle = vfs
            .read("track/castle_S01/track.1s")
            .expect("missing castle_S01 track.1s");
        assert!(castle.starts_with(&[0xaa, 0x47, 0x98, 0x05]));

        let bml = vfs
            .read_bml("kart/Brutus_Z7/param.bml")
            .expect("missing Brutus_Z7 param.bml");
        assert_eq!(bml.tag, "BodyParam");
        assert_eq!(bml.attr("ForwardAccelForce"), Some("140.0"));
    }
}

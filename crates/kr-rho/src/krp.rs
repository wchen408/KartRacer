//! Compact zlib-backed KartRider expansion pack (`.krp` / `KRP1`) archive reader.
//!
//! Designed for fast, zero-copy lazy streaming of additional tracks, themes, and BGMs
//! ported from newer Tiancity PopKart clients (e.g. P3587) without modifying the base
//! `data/` `.rho` archives.
//!
//! Binary layout (all integers little-endian):
//! - `0..4`: magic `b"KRP1"`
//! - `4..8`: `u32` entry count `N`
//! - `8..12`: `u32` flags (`bit 0` = XOR keystream mask applied to payload bytes)
//! - `12..16`: `u32` `data_offset` (byte offset from start of file where payload data begins)
//! - `16..data_offset`: `N` sequential table records:
//!   - `u16` `rel_path_len` + UTF-8 `rel_path` (using `/` separators)
//!   - `u8` `compression` (`0` = raw, `1` = zlib)
//!   - `u32` `offset` (relative to `data_offset`)
//!   - `u32` `stored_size`
//!   - `u32` `uncompressed_size`
//! - `data_offset..`: raw or zlib-compressed file payloads (optionally masked via `mask_bytes`).

use std::collections::HashMap;
use std::io::Read;
#[cfg(not(target_arch = "wasm32"))]
use std::fs::File;
#[cfg(all(not(target_arch = "wasm32"), unix))]
use std::os::unix::fs::FileExt;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

use flate2::read::ZlibDecoder;

use crate::rho::{RhoError, RhoFileEntry, RhoFileType};

pub const KRP_MAGIC: &[u8; 4] = b"KRP1";
pub const KRP_FLAG_MASKED: u32 = 1;

#[derive(Debug, Clone)]
struct KrpEntry {
    meta: RhoFileEntry,
    compression: u8,
    offset: u64,
    stored_size: usize,
}

#[derive(Debug)]
enum KrpBacking {
    /// Ephemeral file handle used only while reading the header/index during `open()`.
    #[cfg(not(target_arch = "wasm32"))]
    File(File),
    /// On-demand path backing (0 persistent FDs — safe under macOS LaunchServices `NOFILE=256`).
    #[cfg(not(target_arch = "wasm32"))]
    Path(PathBuf),
    Memory(Vec<u8>),
}

impl KrpBacking {
    fn read_exact_at(&self, buf: &mut [u8], offset: u64) -> Result<(), RhoError> {
        match self {
            #[cfg(all(not(target_arch = "wasm32"), unix))]
            KrpBacking::File(file) => {
                file.read_exact_at(buf, offset)?;
                Ok(())
            }
            #[cfg(all(not(target_arch = "wasm32"), not(unix)))]
            KrpBacking::File(file) => {
                use std::io::{Seek, SeekFrom};
                let mut f = file.try_clone()?;
                f.seek(SeekFrom::Start(offset))?;
                f.read_exact(buf)?;
                Ok(())
            }
            #[cfg(all(not(target_arch = "wasm32"), unix))]
            KrpBacking::Path(path) => {
                let file = File::open(path)?;
                file.read_exact_at(buf, offset)?;
                Ok(())
            }
            #[cfg(all(not(target_arch = "wasm32"), not(unix)))]
            KrpBacking::Path(path) => {
                use std::io::{Seek, SeekFrom};
                let mut f = File::open(path)?;
                f.seek(SeekFrom::Start(offset))?;
                f.read_exact(buf)?;
                Ok(())
            }
            KrpBacking::Memory(bytes) => {
                let start = offset as usize;
                let end = start
                    .checked_add(buf.len())
                    .ok_or_else(|| RhoError::InvalidHeader("KRP1 offset overflow"))?;
                if end > bytes.len() {
                    return Err(RhoError::InvalidHeader("KRP1 truncated payload"));
                }
                buf.copy_from_slice(&bytes[start..end]);
                Ok(())
            }
        }
    }
}

/// Fast XOR keystream mask (SplitMix32-style deterministic keystream keyed by `pack_key ^ entry_idx`).
pub fn xor_mask_in_place(buf: &mut [u8], key: u32, entry_idx: u32) {
    let mut state = key.wrapping_mul(0x9e37_79b9) ^ entry_idx.wrapping_mul(0x85eb_ca6b) ^ 0x4b52_5031;
    let mut i = 0usize;
    while i + 4 <= buf.len() {
        state = state.wrapping_add(0x9e37_79b9);
        let mut z = state;
        z = (z ^ (z >> 16)).wrapping_mul(0x85eb_ca6b);
        z = (z ^ (z >> 13)).wrapping_mul(0xc2b2_ae35);
        z ^= z >> 16;
        let k = z.to_le_bytes();
        buf[i] ^= k[0];
        buf[i + 1] ^= k[1];
        buf[i + 2] ^= k[2];
        buf[i + 3] ^= k[3];
        i += 4;
    }
    if i < buf.len() {
        state = state.wrapping_add(0x9e37_79b9);
        let mut z = state;
        z = (z ^ (z >> 16)).wrapping_mul(0x85eb_ca6b);
        z = (z ^ (z >> 13)).wrapping_mul(0xc2b2_ae35);
        z ^= z >> 16;
        let k = z.to_le_bytes();
        for (j, b) in buf[i..].iter_mut().enumerate() {
            *b ^= k[j];
        }
    }
}

/// Read-only `.krp` (`KRP1`) pack archive (file-backed on native, memory-backed on WASM).
#[derive(Debug)]
pub struct KrpArchive {
    backing: KrpBacking,
    key: u32,
    masked: bool,
    data_offset: u64,
    entries: Vec<KrpEntry>,
    files_meta: Vec<RhoFileEntry>,
    index: HashMap<String, usize>,
    index_lower: HashMap<String, usize>,
}

impl KrpArchive {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(path: impl AsRef<Path>, key: u32) -> Result<Self, RhoError> {
        let path_buf = path.as_ref().to_path_buf();
        let file = File::open(&path_buf)?;
        let file_len = file.metadata()?.len();
        let mut archive = Self::parse_backing(KrpBacking::File(file), file_len, key)?;
        archive.backing = KrpBacking::Path(path_buf);
        Ok(archive)
    }

    pub fn from_bytes(bytes: Vec<u8>, key: u32) -> Result<Self, RhoError> {
        let len = bytes.len() as u64;
        Self::parse_backing(KrpBacking::Memory(bytes), len, key)
    }

    fn parse_backing(backing: KrpBacking, total_len: u64, key: u32) -> Result<Self, RhoError> {
        if total_len < 16 {
            return Err(RhoError::InvalidHeader("KRP1 shorter than 16 bytes"));
        }
        let mut hdr = [0u8; 16];
        backing.read_exact_at(&mut hdr, 0)?;
        if &hdr[0..4] != KRP_MAGIC {
            return Err(RhoError::InvalidMagic(u32::from_le_bytes(
                hdr[0..4].try_into().unwrap(),
            )));
        }
        let count = u32::from_le_bytes(hdr[4..8].try_into().unwrap()) as usize;
        let flags = u32::from_le_bytes(hdr[8..12].try_into().unwrap());
        let data_offset = u32::from_le_bytes(hdr[12..16].try_into().unwrap()) as u64;
        if data_offset < 16 || data_offset > total_len {
            return Err(RhoError::InvalidHeader("KRP1 invalid data_offset"));
        }
        let table_len = (data_offset - 16) as usize;
        let mut table = vec![0u8; table_len];
        backing.read_exact_at(&mut table, 16)?;

        let mut pos = 0usize;
        let mut entries = Vec::with_capacity(count);
        let mut files_meta = Vec::with_capacity(count);
        let mut index = HashMap::with_capacity(count);
        let mut index_lower = HashMap::with_capacity(count);

        for i in 0..count {
            if pos + 2 > table.len() {
                return Err(RhoError::InvalidDirectory("KRP1 truncated path len".into()));
            }
            let plen = u16::from_le_bytes([table[pos], table[pos + 1]]) as usize;
            pos += 2;
            if pos + plen + 13 > table.len() {
                return Err(RhoError::InvalidDirectory("KRP1 truncated record".into()));
            }
            let rel_path = String::from_utf8(table[pos..pos + plen].to_vec())
                .map_err(|_| RhoError::InvalidDirectory("KRP1 invalid UTF-8 path".into()))?;
            pos += plen;
            let compression = table[pos];
            pos += 1;
            let offset = u32::from_le_bytes(table[pos..pos + 4].try_into().unwrap()) as u64;
            let stored_size = u32::from_le_bytes(table[pos + 4..pos + 8].try_into().unwrap()) as usize;
            let uncompressed_size = u32::from_le_bytes(table[pos + 8..pos + 12].try_into().unwrap());
            pos += 12;

            let name = rel_path.rsplit('/').next().unwrap_or(&rel_path).to_string();
            let ext = name
                .rsplit_once('.')
                .map(|(_, e)| e.to_string())
                .unwrap_or_default();

            let meta = RhoFileEntry {
                rel_path: rel_path.clone(),
                name,
                ext_u32: 0,
                ext,
                file_type: RhoFileType::Raw,
                block_id: i as u32,
                size: uncompressed_size,
            };
            index_lower.insert(rel_path.to_ascii_lowercase(), i);
            index.insert(rel_path, i);
            files_meta.push(meta.clone());
            entries.push(KrpEntry {
                meta,
                compression,
                offset,
                stored_size,
            });
        }

        Ok(Self {
            backing,
            key,
            masked: (flags & KRP_FLAG_MASKED) != 0,
            data_offset,
            entries,
            files_meta,
            index,
            index_lower,
        })
    }

    pub fn files(&self) -> impl Iterator<Item = &RhoFileEntry> {
        self.files_meta.iter()
    }

    pub fn read_file_bytes(&self, rel_path: &str) -> Result<Vec<u8>, RhoError> {
        let idx = self
            .index
            .get(rel_path)
            .or_else(|| self.index_lower.get(&rel_path.to_ascii_lowercase()))
            .copied()
            .ok_or_else(|| RhoError::FileNotFound(rel_path.to_string()))?;
        let entry = &self.entries[idx];
        let mut raw = vec![0u8; entry.stored_size];
        self.backing
            .read_exact_at(&mut raw, self.data_offset + entry.offset)?;
        if self.masked {
            xor_mask_in_place(&mut raw, self.key, idx as u32);
        }
        match entry.compression {
            0 => Ok(raw),
            1 => {
                let mut dec = ZlibDecoder::new(raw.as_slice());
                let mut out = Vec::with_capacity(entry.meta.size as usize);
                dec.read_to_end(&mut out)
                    .map_err(|e| RhoError::Decompress(format!("KRP1 zlib failed: {e}")))?;
                Ok(out)
            }
            other => Err(RhoError::Decompress(format!(
                "KRP1 unsupported compression tag {other}"
            ))),
        }
    }
}

//! `.rho` (`Rh layer spec 1.1`) archive reader and block extractor.
//!
//! Reverse-engineered from `kartrider_unpacked.exe`:
//! - Header / block table loader: `FUN_008734c0`, `FUN_00870090`, `FUN_008737b0`
//! - Block read / inflate / cipher / Adler-32: `FUN_008738d0`
//! - Directory tree deserializer: `FUN_008703a0`
//! - `RhoFile` & `RhoFile5` (256-byte split): `FUN_0086f390`, `FUN_0086f720`, `FUN_0086f7b0`

use std::collections::HashMap;
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::fs::File;
use std::io::{self, Read};
#[cfg(all(not(target_arch = "wasm32"), unix))]
use std::os::unix::fs::FileExt;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

use flate2::read::ZlibDecoder;

use crate::binxml::BinXmlNode;
use crate::crypto::{adler32_header, adler32_raw, decrypt_stream, decrypt_xor64, name_hash};

/// Expected magic at `in_ECX + 0x24` (`header_dec[0x1c..0x20]`, checked in `FUN_00870090`).
pub const RHO_MAGIC: u32 = 0xfc1f_9778;
/// Expected format version (`header_dec[0x04..0x08]`, checked in `FUN_008734c0`).
pub const RHO_VERSION: u32 = 0x1_0001;
/// Directory block key offset (`FUN_00870090` / `FUN_008703a0`).
pub const RHO_DIR_KEY_OFFSET: u32 = 0x2593_a9f1;
/// File key offset (`FUN_0086f390`: `-0x756de654` mod 2^32).
pub const RHO_FILE_KEY_OFFSET: u32 = 0x8a92_19ac;

#[derive(Debug)]
pub enum RhoError {
    Io(io::Error),
    InvalidHeader(&'static str),
    InvalidMagic(u32),
    ChecksumMismatch {
        context: String,
        expected: u32,
        actual: u32,
    },
    Decompress(String),
    BlockNotFound(u32),
    FileNotFound(String),
    InvalidDirectory(String),
    InvalidUtf16,
    InvalidBinXml(String),
}

impl fmt::Display for RhoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::InvalidHeader(msg) => write!(f, "invalid .rho header: {msg}"),
            Self::InvalidMagic(m) => write!(f, "invalid .rho magic 0x{m:08x}"),
            Self::ChecksumMismatch {
                context,
                expected,
                actual,
            } => write!(
                f,
                "checksum mismatch in {context}: expected 0x{expected:08x}, got 0x{actual:08x}"
            ),
            Self::Decompress(msg) => write!(f, "zlib error: {msg}"),
            Self::BlockNotFound(bid) => write!(f, "block 0x{bid:08x} not found"),
            Self::FileNotFound(p) => write!(f, "file not found: {p}"),
            Self::InvalidDirectory(msg) => write!(f, "invalid directory block: {msg}"),
            Self::InvalidUtf16 => write!(f, "invalid UTF-16LE string"),
            Self::InvalidBinXml(msg) => write!(f, "invalid BinXml: {msg}"),
        }
    }
}

impl std::error::Error for RhoError {}

impl From<io::Error> for RhoError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

/// 32-byte `.rho` block descriptor (`FUN_008734c0` / `FUN_008738d0`).
#[derive(Debug, Clone, Copy)]
pub struct BlockDescriptor {
    pub id: u32,
    pub offset_sectors: u32,
    pub compressed_size: u32,
    pub uncompressed_size: u32,
    pub flags: u32,
    pub adler32: u32,
    pub reserved0: u32,
    pub reserved1: u32,
}

impl BlockDescriptor {
    fn from_bytes(b: &[u8; 32]) -> Self {
        Self {
            id: u32::from_le_bytes(b[0..4].try_into().unwrap()),
            offset_sectors: u32::from_le_bytes(b[4..8].try_into().unwrap()),
            compressed_size: u32::from_le_bytes(b[8..12].try_into().unwrap()),
            uncompressed_size: u32::from_le_bytes(b[12..16].try_into().unwrap()),
            flags: u32::from_le_bytes(b[16..20].try_into().unwrap()),
            adler32: u32::from_le_bytes(b[20..24].try_into().unwrap()),
            reserved0: u32::from_le_bytes(b[24..28].try_into().unwrap()),
            reserved1: u32::from_le_bytes(b[28..32].try_into().unwrap()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RhoFileType {
    Raw,
    Encrypted3,
    Encrypted4,
    Split5,
    BinXml6,
    Other(u32),
}

impl From<u32> for RhoFileType {
    fn from(value: u32) -> Self {
        match value {
            1 => Self::Raw,
            3 => Self::Encrypted3,
            4 => Self::Encrypted4,
            5 => Self::Split5,
            6 => Self::BinXml6,
            other => Self::Other(other),
        }
    }
}

impl RhoFileType {
    pub fn is_keyed(self) -> bool {
        matches!(
            self,
            Self::Encrypted3 | Self::Encrypted4 | Self::Split5 | Self::BinXml6
        )
    }

    pub fn raw_id(self) -> u32 {
        match self {
            Self::Raw => 1,
            Self::Encrypted3 => 3,
            Self::Encrypted4 => 4,
            Self::Split5 => 5,
            Self::BinXml6 => 6,
            Self::Other(v) => v,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RhoFileEntry {
    pub rel_path: String,
    pub name: String,
    pub ext_u32: u32,
    pub ext: String,
    pub file_type: RhoFileType,
    pub block_id: u32,
    pub size: u32,
}

impl RhoFileEntry {
    pub fn full_name(&self) -> String {
        if self.ext.is_empty() {
            self.name.clone()
        } else {
            format!("{}.{}", self.name, self.ext)
        }
    }
}

#[derive(Debug, Clone)]
pub struct RhoDir {
    pub name: String,
    pub subdirs: Vec<RhoDir>,
    pub files: Vec<RhoFileEntry>,
}

#[derive(Debug)]
enum RhoSource {
    /// Ephemeral open file handle used only during initial header/directory parsing.
    #[cfg(not(target_arch = "wasm32"))]
    File(File),
    /// On-demand path backing (0 persistent OS file descriptors so mounting 700+ packs works
    /// cleanly even under macOS LaunchServices' default `RLIMIT_NOFILE = 256`).
    #[cfg(not(target_arch = "wasm32"))]
    Path(PathBuf),
    Bytes(Vec<u8>),
}

impl RhoSource {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        match self {
            #[cfg(all(not(target_arch = "wasm32"), unix))]
            Self::File(f) => f.read_exact_at(buf, offset),
            #[cfg(all(not(target_arch = "wasm32"), not(unix)))]
            Self::File(f) => {
                use std::io::{Seek, SeekFrom};
                let mut f = f;
                f.seek(SeekFrom::Start(offset))?;
                f.read_exact(buf)
            }
            #[cfg(all(not(target_arch = "wasm32"), unix))]
            Self::Path(path) => {
                let f = File::open(path)?;
                f.read_exact_at(buf, offset)
            }
            #[cfg(all(not(target_arch = "wasm32"), not(unix)))]
            Self::Path(path) => {
                use std::io::{Seek, SeekFrom};
                let mut f = File::open(path)?;
                f.seek(SeekFrom::Start(offset))?;
                f.read_exact(buf)
            }
            Self::Bytes(b) => {
                let start = offset as usize;
                let end = start
                    .checked_add(buf.len())
                    .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "offset overflow"))?;
                if end > b.len() {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "read past in-memory archive",
                    ));
                }
                buf.copy_from_slice(&b[start..end]);
                Ok(())
            }
        }
    }
}

#[derive(Debug)]
pub struct RhoArchive {
    source: RhoSource,
    archive_key: u32,
    comment: String,
    blocks: HashMap<u32, BlockDescriptor>,
    root: RhoDir,
    files_by_path: HashMap<String, RhoFileEntry>,
}

impl RhoArchive {
    /// Open a `.rho` archive lazily from disk (reads header/dir once, then drops the OS FD
    /// so mounting hundreds of packs never exhausts `RLIMIT_NOFILE = 256` on macOS Finder launch).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(path: impl AsRef<Path>, key: u32) -> Result<Self, RhoError> {
        let path_buf = path.as_ref().to_path_buf();
        let file = File::open(&path_buf)?;
        let mut archive = Self::from_source(RhoSource::File(file), key)?;
        archive.source = RhoSource::Path(path_buf);
        Ok(archive)
    }

    /// Parse a `.rho` archive backed by an in-memory buffer.
    pub fn from_bytes(bytes: Vec<u8>, key: u32) -> Result<Self, RhoError> {
        Self::from_source(RhoSource::Bytes(bytes), key)
    }

    fn from_source(source: RhoSource, key: u32) -> Result<Self, RhoError> {
        let mut hdr_raw = [0u8; 0x100];
        source.read_exact_at(0, &mut hdr_raw)?;

        // Must have UTF-16LE NUL terminators at wchar[0x1f] and wchar[0x3f].
        if hdr_raw[0x3e..0x40] != [0, 0] || hdr_raw[0x7e..0x80] != [0, 0] {
            return Err(RhoError::InvalidHeader("missing UTF-16LE header NUL terminators"));
        }
        let spec = decode_utf16_nul(&hdr_raw[0..0x40])?;
        if spec != "Rh layer spec 1.1" {
            return Err(RhoError::InvalidHeader("unexpected layer spec signature"));
        }
        let comment = decode_utf16_nul(&hdr_raw[0x40..0x80])?;

        let meta_dec = decrypt_stream(&hdr_raw[0x80..0x100], key);
        let expected_chk = u32::from_le_bytes(meta_dec[0..4].try_into().unwrap());
        if expected_chk != 0 {
            let actual_chk = adler32_header(&meta_dec[4..]);
            if actual_chk != expected_chk {
                return Err(RhoError::ChecksumMismatch {
                    context: "header".into(),
                    expected: expected_chk,
                    actual: actual_chk,
                });
            }
        }

        let version = u32::from_le_bytes(meta_dec[4..8].try_into().unwrap());
        if version != RHO_VERSION {
            return Err(RhoError::InvalidHeader("unexpected format version"));
        }
        let magic = u32::from_le_bytes(meta_dec[0x1c..0x20].try_into().unwrap());
        if magic != RHO_MAGIC {
            return Err(RhoError::InvalidMagic(magic));
        }

        let block_count = u32::from_le_bytes(meta_dec[8..12].try_into().unwrap()) as usize;
        let block_key_xor = u32::from_le_bytes(meta_dec[12..16].try_into().unwrap());
        let mut table_buf = vec![0u8; block_count * 32];
        source.read_exact_at(0x100, &mut table_buf)?;

        let mut blocks = HashMap::with_capacity(block_count);
        let blk_seed_base = key ^ block_key_xor;
        for bi in 0..block_count {
            let slice = &table_buf[bi * 32..(bi + 1) * 32];
            let dec = if blk_seed_base == 0 {
                slice.to_vec()
            } else {
                decrypt_stream(slice, blk_seed_base.wrapping_add(bi as u32))
            };
            let arr: [u8; 32] = dec.try_into().unwrap();
            let desc = BlockDescriptor::from_bytes(&arr);
            blocks.insert(desc.id, desc);
        }

        let dir_key = key.wrapping_add(RHO_DIR_KEY_OFFSET);
        let mut files_by_path = HashMap::new();
        let root = read_directory_recursive(
            &source,
            &blocks,
            u32::MAX,
            dir_key,
            String::new(),
            String::new(),
            &mut files_by_path,
        )?;

        Ok(Self {
            source,
            archive_key: key,
            comment,
            blocks,
            root,
            files_by_path,
        })
    }

    pub fn archive_key(&self) -> u32 {
        self.archive_key
    }

    pub fn comment(&self) -> &str {
        &self.comment
    }

    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    pub fn root(&self) -> &RhoDir {
        &self.root
    }

    /// All file entries indexed by relative archive path (`dir/sub/file.ext`).
    pub fn files(&self) -> impl Iterator<Item = &RhoFileEntry> {
        self.files_by_path.values()
    }

    pub fn get_entry(&self, rel_path: &str) -> Option<&RhoFileEntry> {
        let norm = rel_path.trim_start_matches('/');
        self.files_by_path.get(norm).or_else(|| {
            let lower = norm.to_ascii_lowercase();
            self.files_by_path
                .iter()
                .find(|(k, _)| k.to_ascii_lowercase() == lower)
                .map(|(_, v)| v)
        })
    }

    /// Read and decrypt/decompress a file by relative path inside this archive.
    pub fn read_file_bytes(&self, rel_path: &str) -> Result<Vec<u8>, RhoError> {
        let entry = self
            .get_entry(rel_path)
            .ok_or_else(|| RhoError::FileNotFound(rel_path.to_string()))?;
        self.read_entry(entry)
    }

    /// Read a `.bml` file directly into a parsed `BinXmlNode`.
    pub fn read_bml(&self, rel_path: &str) -> Result<BinXmlNode, RhoError> {
        let bytes = self.read_file_bytes(rel_path)?;
        BinXmlNode::parse(&bytes)
    }

    /// Read and verify an archive entry (`RhoFile` & `RhoFile5` 256-byte split support).
    pub fn read_entry(&self, entry: &RhoFileEntry) -> Result<Vec<u8>, RhoError> {
        let fkey = if entry.file_type.is_keyed() {
            name_hash(&entry.name)
                .wrapping_add(entry.ext_u32)
                .wrapping_add(RHO_FILE_KEY_OFFSET)
                .wrapping_add(self.archive_key)
        } else {
            0
        };

        let size = entry.size as usize;
        let part1 = read_block(&self.source, &self.blocks, entry.block_id, fkey)?;
        if entry.file_type == RhoFileType::Split5 && size > 0x100 {
            let head_len = 0x100.min(part1.len());
            let tail_needed = size - head_len;
            let part2 = read_block(
                &self.source,
                &self.blocks,
                entry.block_id.wrapping_add(1),
                0,
            )?;
            if part2.len() < tail_needed {
                return Err(RhoError::InvalidDirectory(format!(
                    "{}: second block too small ({} < {})",
                    entry.rel_path,
                    part2.len(),
                    tail_needed
                )));
            }
            let mut out = Vec::with_capacity(size);
            out.extend_from_slice(&part1[..head_len]);
            out.extend_from_slice(&part2[..tail_needed]);
            Ok(out)
        } else {
            if part1.len() < size {
                return Err(RhoError::InvalidDirectory(format!(
                    "{}: block too small ({} < {})",
                    entry.rel_path,
                    part1.len(),
                    size
                )));
            }
            Ok(part1[..size].to_vec())
        }
    }
}

fn read_block(
    source: &RhoSource,
    blocks: &HashMap<u32, BlockDescriptor>,
    block_id: u32,
    block_key: u32,
) -> Result<Vec<u8>, RhoError> {
    let desc = blocks
        .get(&block_id)
        .ok_or(RhoError::BlockNotFound(block_id))?;

    if desc.flags == 0 {
        return Ok(vec![0u8; desc.uncompressed_size as usize]);
    }

    let mut raw = vec![0u8; desc.compressed_size as usize];
    let byte_off = (desc.offset_sectors as u64) * 0x100;
    source.read_exact_at(byte_off, &mut raw)?;

    let mut buf = if (desc.flags & 2) != 0 {
        let mut dec = ZlibDecoder::new(raw.as_slice());
        let mut out = Vec::with_capacity(desc.uncompressed_size as usize);
        dec.read_to_end(&mut out)
            .map_err(|e| RhoError::Decompress(format!("block 0x{block_id:08x}: {e}")))?;
        out
    } else {
        raw
    };

    if buf.len() != desc.uncompressed_size as usize {
        return Err(RhoError::Decompress(format!(
            "block 0x{block_id:08x}: expected {} bytes, got {}",
            desc.uncompressed_size,
            buf.len()
        )));
    }

    if (desc.flags & 4) != 0 {
        buf = decrypt_xor64(&buf, block_key);
    }

    if (desc.flags & 1) != 0 {
        let actual = adler32_raw(0, &buf);
        if actual != desc.adler32 {
            return Err(RhoError::ChecksumMismatch {
                context: format!("block 0x{block_id:08x}"),
                expected: desc.adler32,
                actual,
            });
        }
    }

    Ok(buf)
}

fn read_directory_recursive(
    source: &RhoSource,
    blocks: &HashMap<u32, BlockDescriptor>,
    block_id: u32,
    dir_key: u32,
    name: String,
    prefix: String,
    files_by_path: &mut HashMap<String, RhoFileEntry>,
) -> Result<RhoDir, RhoError> {
    let buf = read_block(source, blocks, block_id, dir_key)?;
    let mut pos = 0usize;

    let subdir_count = read_u32_buf(&buf, &mut pos)? as usize;
    let mut subdirs = Vec::with_capacity(subdir_count);
    for _ in 0..subdir_count {
        let dname = read_utf16_z(&buf, &mut pos)?;
        let sub_bid = read_u32_buf(&buf, &mut pos)?;
        let sub_prefix = if prefix.is_empty() {
            format!("{dname}/")
        } else {
            format!("{prefix}{dname}/")
        };
        subdirs.push(read_directory_recursive(
            source,
            blocks,
            sub_bid,
            dir_key,
            dname,
            sub_prefix,
            files_by_path,
        )?);
    }

    let file_count = read_u32_buf(&buf, &mut pos)? as usize;
    let mut files = Vec::with_capacity(file_count);
    for _ in 0..file_count {
        let fname = read_utf16_z(&buf, &mut pos)?;
        let ext_u32 = read_u32_buf(&buf, &mut pos)?;
        let ftype_raw = read_u32_buf(&buf, &mut pos)?;
        let fbid = read_u32_buf(&buf, &mut pos)?;
        let fsize = read_u32_buf(&buf, &mut pos)?;
        let ext_bytes = ext_u32.to_le_bytes();
        let ext_len = ext_bytes.iter().position(|&b| b == 0).unwrap_or(4);
        let ext = String::from_utf8_lossy(&ext_bytes[..ext_len]).into_owned();
        let rel_path = if ext.is_empty() {
            format!("{prefix}{fname}")
        } else {
            format!("{prefix}{fname}.{ext}")
        };
        let entry = RhoFileEntry {
            rel_path: rel_path.clone(),
            name: fname,
            ext_u32,
            ext,
            file_type: RhoFileType::from(ftype_raw),
            block_id: fbid,
            size: fsize,
        };
        files_by_path.insert(rel_path, entry.clone());
        files.push(entry);
    }

    if pos != buf.len() {
        return Err(RhoError::InvalidDirectory(format!(
            "dir '{prefix}': parsed {pos} of {} bytes",
            buf.len()
        )));
    }

    Ok(RhoDir {
        name,
        subdirs,
        files,
    })
}

fn read_u32_buf(buf: &[u8], pos: &mut usize) -> Result<u32, RhoError> {
    if *pos + 4 > buf.len() {
        return Err(RhoError::InvalidDirectory("unexpected EOF reading u32".into()));
    }
    let v = u32::from_le_bytes(buf[*pos..*pos + 4].try_into().unwrap());
    *pos += 4;
    Ok(v)
}

fn read_utf16_z(buf: &[u8], pos: &mut usize) -> Result<String, RhoError> {
    let mut units = Vec::new();
    loop {
        if *pos + 2 > buf.len() {
            return Err(RhoError::InvalidDirectory(
                "unterminated UTF-16LE directory string".into(),
            ));
        }
        let u = u16::from_le_bytes([buf[*pos], buf[*pos + 1]]);
        *pos += 2;
        if u == 0 {
            break;
        }
        units.push(u);
    }
    String::from_utf16(&units).map_err(|_| RhoError::InvalidUtf16)
}

fn decode_utf16_nul(slice: &[u8]) -> Result<String, RhoError> {
    let mut units = Vec::new();
    for pair in slice.chunks_exact(2) {
        let u = u16::from_le_bytes([pair[0], pair[1]]);
        if u == 0 {
            break;
        }
        units.push(u);
    }
    String::from_utf16(&units).map_err(|_| RhoError::InvalidUtf16)
}

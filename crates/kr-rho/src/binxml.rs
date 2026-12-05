//! KartRider Binary XML (`.bml` / `aaa.pk` payload) parser.

use std::io::Read;

use flate2::read::ZlibDecoder;

use crate::rho::RhoError;

/// A node in KartRider's binary XML tree (`.bml` or decompressed `aaa.pk`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinXmlNode {
    pub tag: String,
    pub text: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<BinXmlNode>,
}

impl BinXmlNode {
    /// Parse a `.bml` / binary XML buffer in full, verifying exact consumption.
    pub fn parse(data: &[u8]) -> Result<Self, RhoError> {
        let mut cur = Cursor(data, 0);
        let root = Self::parse_node(&mut cur)?;
        if cur.1 != data.len() {
            return Err(RhoError::InvalidBinXml(format!(
                "trailing {} bytes after root node",
                data.len() - cur.1
            )));
        }
        Ok(root)
    }

    fn parse_node(cur: &mut Cursor<'_>) -> Result<Self, RhoError> {
        let tag = cur.read_wstr()?;
        let text = cur.read_wstr()?;
        let attr_count = cur.read_u32()? as usize;
        if attr_count > 100_000 {
            return Err(RhoError::InvalidBinXml("unreasonable attribute count".into()));
        }
        let mut attrs = Vec::with_capacity(attr_count);
        for _ in 0..attr_count {
            let k = cur.read_wstr()?;
            let v = cur.read_wstr()?;
            attrs.push((k, v));
        }
        let child_count = cur.read_u32()? as usize;
        if child_count > 1_000_000 {
            return Err(RhoError::InvalidBinXml("unreasonable child count".into()));
        }
        let mut children = Vec::with_capacity(child_count);
        for _ in 0..child_count {
            children.push(Self::parse_node(cur)?);
        }
        Ok(Self {
            tag,
            text,
            attrs,
            children,
        })
    }

    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn attr_u32(&self, key: &str) -> Option<u32> {
        self.attr(key).and_then(|v| v.parse::<u32>().ok())
    }

    pub fn child(&self, tag: &str) -> Option<&BinXmlNode> {
        self.children.iter().find(|c| c.tag == tag)
    }

    pub fn children_named<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a BinXmlNode> {
        self.children.iter().filter(move |c| c.tag == tag)
    }
}

/// Parsed `aaa.pk` pack manifest (`FUN_0086cfc0`).
#[derive(Debug, Clone)]
pub struct PkArchiveEntry {
    pub vfs_prefix: String,
    pub file_name: String,
    pub key: u32,
    pub data_hash: u32,
    pub media_size: u64,
}

#[derive(Debug, Clone)]
pub struct PkManifest {
    pub root: BinXmlNode,
    pub archives: Vec<PkArchiveEntry>,
}

impl PkManifest {
    /// Parse `aaa.pk`: 14-byte header (`u32 body_len`, `u32`, `u32`, `u16 flags`) + zlib stream of `BinXmlNode`.
    pub fn parse(data: &[u8]) -> Result<Self, RhoError> {
        if data.len() < 14 {
            return Err(RhoError::InvalidBinXml("aaa.pk shorter than 14 bytes".into()));
        }
        let mut dec = ZlibDecoder::new(&data[14..]);
        let mut xml_bytes = Vec::new();
        dec.read_to_end(&mut xml_bytes)
            .map_err(|e| RhoError::Decompress(format!("aaa.pk zlib failed: {e}")))?;

        let root = BinXmlNode::parse(&xml_bytes)?;
        let mut archives = Vec::new();
        collect_archives(&root, "", &mut archives)?;
        Ok(Self { root, archives })
    }
}

fn collect_archives(
    node: &BinXmlNode,
    prefix: &str,
    out: &mut Vec<PkArchiveEntry>,
) -> Result<(), RhoError> {
    let name = node.attr("name").unwrap_or("");
    let next_prefix = if prefix.is_empty() {
        name.to_string()
    } else if name.is_empty() {
        prefix.to_string()
    } else {
        format!("{prefix}/{name}")
    };

    if node.tag == "RhoFolder" {
        let file_name = node
            .attr("fileName")
            .ok_or_else(|| RhoError::InvalidBinXml("RhoFolder missing fileName".into()))?
            .to_string();
        let key = node.attr_u32("key").unwrap_or(0);
        let data_hash = node.attr_u32("dataHash").unwrap_or(0);
        let media_size = node
            .attr("mediaSize")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        out.push(PkArchiveEntry {
            vfs_prefix: next_prefix.clone(),
            file_name,
            key,
            data_hash,
            media_size,
        });
    }

    for child in &node.children {
        collect_archives(child, &next_prefix, out)?;
    }
    Ok(())
}

struct Cursor<'a>(&'a [u8], usize);

impl<'a> Cursor<'a> {
    fn read_u32(&mut self) -> Result<u32, RhoError> {
        let end = self.1.checked_add(4).ok_or_else(|| RhoError::InvalidBinXml("overflow".into()))?;
        if end > self.0.len() {
            return Err(RhoError::InvalidBinXml("unexpected EOF reading u32".into()));
        }
        let v = u32::from_le_bytes(self.0[self.1..end].try_into().unwrap());
        self.1 = end;
        Ok(v)
    }

    fn read_wstr(&mut self) -> Result<String, RhoError> {
        let chars = self.read_u32()? as usize;
        let bytes = chars
            .checked_mul(2)
            .ok_or_else(|| RhoError::InvalidBinXml("string length overflow".into()))?;
        let end = self
            .1
            .checked_add(bytes)
            .ok_or_else(|| RhoError::InvalidBinXml("string offset overflow".into()))?;
        if end > self.0.len() {
            return Err(RhoError::InvalidBinXml("unexpected EOF reading UTF-16LE string".into()));
        }
        let units: Vec<u16> = self.0[self.1..end]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        self.1 = end;
        String::from_utf16(&units).map_err(|_| RhoError::InvalidUtf16)
    }
}

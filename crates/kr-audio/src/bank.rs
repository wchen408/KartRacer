//! Audio asset index and lazy clip cache backed by `kr_rho::Vfs`.

use std::collections::HashMap;
use std::sync::Arc;

use kr_rho::Vfs;

use crate::decoder::{AudioClip, AudioError, IncrementalAudioDecoder, decode_audio_bytes};

/// Sound asset catalog over all `.ogg` and `.flac` files in the mounted `.rho` packs.
pub struct AudioBank {
    /// Lowercase normalized VFS path (`sound/...` without `KartRider/`) -> actual VFS path.
    paths_lower: HashMap<String, String>,
    /// Decoded PCM clip cache.
    cache: HashMap<String, Arc<AudioClip>>,
}

impl AudioBank {
    /// Index every `.ogg` and `.flac` entry present across the mounted VFS packs.
    pub fn from_vfs(vfs: &Vfs) -> Self {
        let mut this = Self {
            paths_lower: HashMap::new(),
            cache: HashMap::new(),
        };
        this.index_vfs(vfs);
        this
    }

    /// Register any `.ogg`/`.flac` paths from newly mounted VFS packs without clearing decoded clips.
    pub fn index_vfs(&mut self, vfs: &Vfs) {
        for pack in vfs.packs() {
            let prefix = pack
                .meta
                .vfs_prefix
                .trim_end_matches('/')
                .strip_prefix("KartRider/")
                .unwrap_or(pack.meta.vfs_prefix.trim_end_matches('/'));
            for entry in pack.archive.files() {
                let ext = entry.ext.to_ascii_lowercase();
                if ext == "ogg" || ext == "flac" {
                    let full = if prefix.is_empty() {
                        entry.rel_path.clone()
                    } else {
                        format!("{prefix}/{}", entry.rel_path)
                    };
                    self.paths_lower.insert(full.to_ascii_lowercase(), full);
                }
            }
        }
    }

    pub fn asset_count(&self) -> usize {
        self.paths_lower.len()
    }

    pub fn all_paths(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self.paths_lower.values().map(String::as_str).collect();
        out.sort_unstable();
        out
    }

    /// Resolve a logical or partial path (`sound/fx/etc/count_go`, `sound/bgm/village/village_01.ogg`,
    /// or `sound/fx/kart/engine_pro/motor`) to a full VFS audio path.
    pub fn resolve_path(&self, query: &str) -> Option<&str> {
        let norm = query
            .replace('\\', "/")
            .trim_start_matches('/')
            .strip_prefix("KartRider/")
            .unwrap_or(query.trim_start_matches('/'))
            .to_ascii_lowercase();
        if let Some(hit) = self.paths_lower.get(&norm) {
            return Some(hit.as_str());
        }
        for ext in [".ogg", ".flac"] {
            let candidate = format!("{norm}{ext}");
            if let Some(hit) = self.paths_lower.get(&candidate) {
                return Some(hit.as_str());
            }
        }
        None
    }

    /// Returns `true` if the resolved audio asset is already decoded in the PCM cache.
    pub fn is_cached(&self, query: &str) -> bool {
        self.resolve_path(query)
            .is_some_and(|resolved| self.cache.contains_key(resolved))
    }

    /// Inserts a pre-decoded clip into the PCM cache under the canonical resolved VFS key.
    pub fn insert_cached(&mut self, query: &str, clip: Arc<AudioClip>) {
        if let Some(resolved) = self.resolve_path(query).map(str::to_string) {
            self.cache.insert(resolved, clip);
        }
    }

    /// Opens an [`IncrementalAudioDecoder`] for `query` so callers can decode large BGM files
    /// incrementally across frames without blocking the main/worker loop.
    pub fn open_incremental(
        &self,
        vfs: &Vfs,
        query: &str,
    ) -> Result<(String, IncrementalAudioDecoder), AudioError> {
        let resolved = self
            .resolve_path(query)
            .ok_or_else(|| AudioError::NotFound(query.to_string()))?
            .to_string();
        let ext = resolved
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase());
        let bytes = vfs.read(&resolved)?;
        let dec = IncrementalAudioDecoder::open(ext.as_deref(), bytes)?;
        Ok((resolved, dec))
    }

    /// Load and decode (with caching) an audio clip by VFS path or extensionless logical key.
    pub fn load(&mut self, vfs: &Vfs, query: &str) -> Result<Arc<AudioClip>, AudioError> {
        let resolved = self
            .resolve_path(query)
            .ok_or_else(|| AudioError::NotFound(query.to_string()))?
            .to_string();
        if let Some(cached) = self.cache.get(&resolved) {
            return Ok(Arc::clone(cached));
        }
        let ext = resolved
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase());
        let bytes = vfs.read(&resolved)?;
        let clip = Arc::new(decode_audio_bytes(ext.as_deref(), bytes)?);
        self.cache.insert(resolved, Arc::clone(&clip));
        Ok(clip)
    }

    /// Find matching BGM tracks for a theme name (`village`, `castle`, `forest`, etc.).
    pub fn bgm_tracks_for_theme(&self, theme: &str) -> Vec<String> {
        let prefix = format!("sound/bgm/{}/", theme.to_ascii_lowercase());
        let mut tracks: Vec<String> = self
            .paths_lower
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix))
            .map(|(_, v)| v.clone())
            .collect();
        tracks.sort();
        tracks
    }

    /// Resolve kart engine or booster cue (`motor`, `booster`, `boosterStart`, `boosterPlay`, `boosterDrift`)
    /// with fallback to `engine_common`.
    pub fn resolve_kart_engine(&self, engine_model: &str, cue: &str) -> Option<&str> {
        let candidate = format!("sound/fx/kart/engine_{engine_model}/{cue}");
        if let Some(p) = self.resolve_path(&candidate) {
            return Some(p);
        }
        let fallback = format!("sound/fx/kart/engine_common/{cue}");
        self.resolve_path(&fallback)
    }

    /// Resolve `ToDummy` `"sound_*"` track ambient cue by filename stem (inside `sound/fx/surround/` or `sound/fx/scene/`).
    pub fn resolve_ambient(&self, filename: &str) -> Option<&str> {
        for dir in ["sound/fx/surround", "sound/fx/scene", "sound/fx/road"] {
            let key = format!("{dir}/{filename}");
            if let Some(p) = self.resolve_path(&key) {
                return Some(p);
            }
        }
        None
    }
}

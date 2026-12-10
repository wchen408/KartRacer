//! Pure-Rust `.ogg` (Vorbis) and `.flac` decoder over `Vfs` audio buffers.

use std::fmt;
use std::io::Cursor;
use std::sync::Arc;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Decoded interleaved PCM audio clip in normalized `[-1.0, 1.0]` `f32`.
/// Stored as `Arc<Vec<f32>>` so large BGM tracks (`3–4 MB` Ogg -> `~60–80 MB` PCM) finalize in
/// O(1) without a synchronous copy spike when moving into `Arc`.
#[derive(Clone)]
pub struct AudioClip {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Arc<Vec<f32>>,
}

impl AudioClip {
    pub fn frame_count(&self) -> usize {
        if self.channels == 0 {
            0
        } else {
            self.samples.len() / self.channels as usize
        }
    }

    pub fn duration_secs(&self) -> f32 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.frame_count() as f32 / self.sample_rate as f32
        }
    }

    /// Sample `[left, right]` at fractional frame index with linear interpolation.
    pub fn sample_stereo_linear(&self, frame_pos: f64, looping: bool) -> [f32; 2] {
        let frames = self.frame_count();
        let ch = self.channels as usize;
        if frames == 0 || ch == 0 {
            return [0.0, 0.0];
        }
        let max_f = frames as f64;
        let p = if looping {
            frame_pos.rem_euclid(max_f)
        } else if frame_pos < 0.0 || frame_pos >= max_f {
            return [0.0, 0.0];
        } else {
            frame_pos
        };
        let i0 = p.floor() as usize;
        let frac = (p - i0 as f64) as f32;
        let i1 = if i0 + 1 < frames {
            i0 + 1
        } else if looping {
            0
        } else {
            i0
        };
        let read_pair = |idx: usize| -> [f32; 2] {
            let base = idx * ch;
            let l = self.samples[base];
            let r = if ch >= 2 { self.samples[base + 1] } else { l };
            [l, r]
        };
        let a = read_pair(i0);
        let b = read_pair(i1);
        [a[0] + (b[0] - a[0]) * frac, a[1] + (b[1] - a[1]) * frac]
    }
}

impl fmt::Debug for AudioClip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AudioClip")
            .field("sample_rate", &self.sample_rate)
            .field("channels", &self.channels)
            .field("frames", &self.frame_count())
            .finish()
    }
}

#[derive(Debug)]
pub enum AudioError {
    Rho(kr_rho::RhoError),
    NotFound(String),
    Decode(String),
    Device(String),
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioError::Rho(e) => write!(f, "rho audio error: {e}"),
            AudioError::NotFound(p) => write!(f, "audio asset not found: {p}"),
            AudioError::Decode(e) => write!(f, "audio decode error: {e}"),
            AudioError::Device(e) => write!(f, "audio device error: {e}"),
        }
    }
}

impl std::error::Error for AudioError {}

impl From<kr_rho::RhoError> for AudioError {
    fn from(value: kr_rho::RhoError) -> Self {
        AudioError::Rho(value)
    }
}

/// Incremental `.ogg` / `.flac` decoder that processes a bounded number of packets per step so
/// late-arriving cold-network BGM packs (`450 KB`–`4.2 MB`) NEVER stall a live race frame.
pub struct IncrementalAudioDecoder {
    format: Box<dyn symphonia::core::formats::FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::Decoder>,
    track_id: u32,
    sample_rate: u32,
    channels: u16,
    out: Vec<f32>,
    sample_buf: Option<SampleBuffer<f32>>,
    finished: bool,
}

impl IncrementalAudioDecoder {
    pub fn open(ext_hint: Option<&str>, bytes: Vec<u8>) -> Result<Self, AudioError> {
        let mut hint = Hint::new();
        if let Some(ext) = ext_hint {
            hint.with_extension(ext);
        } else if bytes.starts_with(b"OggS") {
            hint.with_extension("ogg");
        } else if bytes.starts_with(b"fLaC") {
            hint.with_extension("flac");
        }

        let est_cap = bytes.len().saturating_mul(6).min(8 * 1024 * 1024);
        let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .map_err(|e| AudioError::Decode(format!("probe failed: {e}")))?;

        let format = probed.format;
        let track = format
            .default_track()
            .ok_or_else(|| AudioError::Decode("no default audio track".into()))?;
        let track_id = track.id;
        let sample_rate = track.codec_params.sample_rate.unwrap_or(0);
        let channels = track
            .codec_params
            .channels
            .map(|c| c.count() as u16)
            .unwrap_or(0);

        let decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())
            .map_err(|e| AudioError::Decode(format!("codec init failed: {e}")))?;

        Ok(Self {
            format,
            decoder,
            track_id,
            sample_rate,
            channels,
            out: Vec::with_capacity(est_cap),
            sample_buf: None,
            finished: false,
        })
    }

    fn finalize_clip(&mut self) -> Result<AudioClip, AudioError> {
        self.finished = true;
        if self.out.is_empty() || self.sample_rate == 0 || self.channels == 0 {
            return Err(AudioError::Decode("decoded empty PCM stream".into()));
        }
        Ok(AudioClip {
            sample_rate: self.sample_rate,
            channels: self.channels,
            samples: Arc::new(std::mem::take(&mut self.out)),
        })
    }

    /// Decodes up to `max_packets` audio packets. Returns `Ok(None)` while decoding is still in
    /// progress, or `Ok(Some(clip))` once EOF is reached (O(1) zero-copy finalization).
    pub fn step_packets(&mut self, max_packets: usize) -> Result<Option<AudioClip>, AudioError> {
        if self.finished {
            return Err(AudioError::Decode("incremental decoder already finished".into()));
        }
        let mut decoded_packets = 0usize;
        while decoded_packets < max_packets {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return self.finalize_clip().map(Some);
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(e) => {
                    self.finished = true;
                    return Err(AudioError::Decode(format!("packet read failed: {e}")));
                }
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            decoded_packets += 1;
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    if self.sample_rate == 0 {
                        self.sample_rate = spec.rate;
                    }
                    if self.channels == 0 {
                        self.channels = spec.channels.count() as u16;
                    }
                    let need_cap = decoded.capacity() as u64;
                    let buf = match &mut self.sample_buf {
                        Some(sb) if sb.capacity() >= decoded.capacity() * spec.channels.count() => {
                            sb
                        }
                        slot => {
                            *slot = Some(SampleBuffer::<f32>::new(need_cap, spec));
                            slot.as_mut().expect("just inserted")
                        }
                    };
                    buf.copy_interleaved_ref(decoded);
                    self.out.extend_from_slice(buf.samples());
                }
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::IoError(_)) => {
                    return self.finalize_clip().map(Some);
                }
                Err(e) => {
                    self.finished = true;
                    return Err(AudioError::Decode(format!("decode failed: {e}")));
                }
            }
        }
        Ok(None)
    }
}

/// Decode raw `.ogg` or `.flac` bytes (e.g. read from `Vfs`) into interleaved `f32` PCM.
pub fn decode_audio_bytes(ext_hint: Option<&str>, bytes: Vec<u8>) -> Result<AudioClip, AudioError> {
    let mut dec = IncrementalAudioDecoder::open(ext_hint, bytes)?;
    loop {
        if let Some(clip) = dec.step_packets(usize::MAX)? {
            return Ok(clip);
        }
    }
}

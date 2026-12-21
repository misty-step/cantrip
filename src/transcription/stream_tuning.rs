//! Parakeet streaming geometry. Buffered streams honor explicit environment
//! overrides; otherwise the native model chooses its default geometry.

use std::path::Path;

use transcribe_cpp::{ParakeetBufferedStreamOptions, StreamExtension, StreamOptions};

use crate::transcription::gguf_header;

/// What a model's GGUF says about its Parakeet stream geometry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum StreamMenus {
    /// A buffered model's own chunk and right menus, in encoder frames.
    Buffered {
        /// Milliseconds per encoder frame, divided as the native resolver
        /// does (`subsampling_factor * hop_length * 1000 / sample_rate`).
        frame_ms: i32,
        chunk_frames: Vec<i32>,
        right_frames: Vec<i32>,
    },
    /// A cache-aware model's `att_context_right` choices, in encoder frames
    /// and the order its GGUF lists them (the first is the model's default).
    /// It takes no buffered extension; a chunk is `right + 1` frames.
    CacheAware { right_frames: Vec<i32> },
    /// The header was read and carries neither menu, so there is nothing to
    /// fit a request to.
    NotBuffered,
}

impl StreamMenus {
    /// Reads the menus from the GGUF at `path`; `None` when its header cannot
    /// be read.
    pub(crate) fn read(path: &Path) -> Option<Self> {
        gguf_header::read(path)
            .ok()
            .map(|header| Self::from_header(&header))
    }

    /// The menus `header` carries, as [`Self::read`] reads them.
    fn from_header(header: &gguf_header::GgufHeader) -> Self {
        Self::buffered(header)
            .or_else(|| Self::cache_aware(header))
            .unwrap_or(Self::NotBuffered)
    }

    /// The cache-aware menu, when the header has `(left, right)` pairs.
    fn cache_aware(header: &gguf_header::GgufHeader) -> Option<Self> {
        let pairs = header
            .int32_arrays
            .get("stt.parakeet.encoder.att_context_size_choices")?;
        if pairs.is_empty() || !pairs.len().is_multiple_of(2) {
            return None;
        }
        let mut right_frames: Vec<i32> = Vec::new();
        for &right in pairs.iter().skip(1).step_by(2) {
            if right >= 0 && !right_frames.contains(&right) {
                right_frames.push(right);
            }
        }
        (!right_frames.is_empty()).then_some(Self::CacheAware { right_frames })
    }

    /// The buffered menus, when the header has all of them.
    fn buffered(header: &gguf_header::GgufHeader) -> Option<Self> {
        let scalar = |key: &str| header.u32s.get(key).copied().map(i64::from);
        let subsampling = scalar("stt.parakeet.encoder.subsampling_factor")?;
        let hop = scalar("stt.frontend.hop_length")?;
        let sample_rate = scalar("stt.frontend.sample_rate")?.max(1);
        let frame_ms = subsampling.checked_mul(hop)?.checked_mul(1_000)? / sample_rate;
        let frame_ms = i32::try_from(frame_ms).ok().filter(|ms| *ms > 0)?;
        let menu = |key: &str| {
            header
                .int32_arrays
                .get(key)
                .cloned()
                .filter(|frames| !frames.is_empty())
        };
        Some(Self::Buffered {
            frame_ms,
            chunk_frames: menu("stt.parakeet.encoder.att_chunk_chunk_choices")?,
            right_frames: menu("stt.parakeet.encoder.att_chunk_right_choices")?,
        })
    }
}

/// What one process asks a Parakeet stream for. Two readings that differ
/// describe different geometry, so a cached probe is refreshed when they do
/// not match; see [`StreamCache`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct StreamTuning {
    /// `HEX_STREAM_CHUNK_MS`, when it parses.
    chunk_ms: Option<i32>,
    /// `HEX_STREAM_RIGHT_MS`, when it parses.
    right_ms: Option<i32>,
}

impl StreamTuning {
    /// The stream geometry requested by this process.
    pub(crate) fn current() -> Self {
        let read = |name: &str| {
            std::env::var(name)
                .ok()
                .and_then(|value| value.parse::<i32>().ok())
        };
        Self {
            chunk_ms: read("HEX_STREAM_CHUNK_MS"),
            right_ms: read("HEX_STREAM_RIGHT_MS"),
        }
    }

    /// The tuning a model uses: only a Parakeet model has geometry to tune, so
    /// every other architecture keeps the default (no extension) and is never
    /// re-probed.
    pub(crate) fn for_model(parakeet: bool, current: Self) -> Self {
        if parakeet { current } else { Self::default() }
    }

    /// A chunk alone sets the right context too.
    fn extension(self) -> Option<StreamExtension> {
        if self.chunk_ms.is_none() && self.right_ms.is_none() {
            return None;
        }
        Some(StreamExtension::ParakeetBuffered(
            ParakeetBufferedStreamOptions {
                left_ms: None,
                chunk_ms: self.chunk_ms,
                right_ms: self.right_ms.or(self.chunk_ms),
            },
        ))
    }

    /// The stream options this tuning asks for.
    pub(crate) fn options(self) -> StreamOptions {
        StreamOptions {
            family: self.extension(),
            ..Default::default()
        }
    }
}

/// What a model streams with, and the tuning its geometry belongs to.
///
/// Only a probe that ran past the device and capability gates may start a
/// stream, so `tuning` stays `None` until one has. A failed re-probe keeps
/// the working geometry, and remembers the tuning that failed so the next
/// capture does not pay for the same probe again.
#[derive(Debug, Default)]
pub(crate) struct StreamCache {
    stream: Option<StreamOptions>,
    tuning: Option<StreamTuning>,
    rejected: Option<StreamTuning>,
}

impl StreamCache {
    /// The geometry this model streams with, `None` when it cannot stream.
    pub(crate) fn stream(&self) -> Option<&StreamOptions> {
        self.stream.as_ref()
    }

    /// Whether `tuning` asks for a probe: one already ran, neither it nor the
    /// tuning that failed is this one.
    pub(crate) fn wants(&self, tuning: StreamTuning) -> bool {
        self.tuning.is_some() && self.tuning != Some(tuning) && self.rejected != Some(tuning)
    }

    /// Records a probe. A geometry replaces the cached one; a failure keeps
    /// the working geometry and the tuning it belongs to, and only remembers
    /// that `tuning` failed. Returns whether the geometry changed.
    pub(crate) fn record(&mut self, tuning: StreamTuning, probed: Option<StreamOptions>) -> bool {
        match probed {
            Some(stream) => {
                self.stream = Some(stream);
                self.tuning = Some(tuning);
                self.rejected = None;
                true
            }
            None => {
                self.rejected = Some(tuning);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcription::gguf_header::tests::{GgufParts, gguf_with, read_header};

    /// Unified English's published menus, as its GGUF carries them.
    fn unified() -> StreamMenus {
        StreamMenus::Buffered {
            frame_ms: 80,
            chunk_frames: vec![1, 2, 7, 13],
            right_frames: vec![0, 1, 2, 3, 4, 7, 13],
        }
    }

    fn short_chunk() -> StreamTuning {
        StreamTuning {
            chunk_ms: Some(560),
            ..StreamTuning::default()
        }
    }

    fn env() -> StreamTuning {
        StreamTuning {
            chunk_ms: Some(160),
            ..StreamTuning::default()
        }
    }

    #[test]
    fn the_frame_size_and_menus_come_from_the_gguf_header() {
        let header = read_header(gguf_with(&GgufParts {
            u32s: &[
                ("stt.parakeet.encoder.subsampling_factor", 8),
                ("stt.frontend.hop_length", 160),
                ("stt.frontend.sample_rate", 16_000),
            ],
            int32_arrays: &[
                (
                    "stt.parakeet.encoder.att_chunk_chunk_choices",
                    &[1, 2, 7, 13],
                ),
                (
                    "stt.parakeet.encoder.att_chunk_right_choices",
                    &[0, 1, 2, 3, 4, 7, 13],
                ),
            ],
            ..GgufParts::default()
        }));
        assert_eq!(StreamMenus::from_header(&header), unified());
    }

    #[test]
    fn a_cache_aware_models_context_pairs_come_from_the_gguf_header() {
        let header = read_header(gguf_with(&GgufParts {
            u32s: &[("stt.parakeet.encoder.subsampling_factor", 8)],
            int32_arrays: &[(
                "stt.parakeet.encoder.att_context_size_choices",
                &[56, 13, 56, 6, 56, 3, 56, 0],
            )],
            ..GgufParts::default()
        }));
        assert_eq!(
            StreamMenus::from_header(&header),
            StreamMenus::CacheAware {
                right_frames: vec![13, 6, 3, 0]
            }
        );
        // An odd-length array is not a list of pairs.
        let odd = read_header(gguf_with(&GgufParts {
            int32_arrays: &[(
                "stt.parakeet.encoder.att_context_size_choices",
                &[56, 13, 56],
            )],
            ..GgufParts::default()
        }));
        assert_eq!(StreamMenus::from_header(&odd), StreamMenus::NotBuffered);
    }

    #[test]
    fn a_read_header_without_any_menu_takes_no_extension() {
        let header = read_header(gguf_with(&GgufParts {
            u32s: &[("stt.parakeet.encoder.subsampling_factor", 8)],
            ..GgufParts::default()
        }));
        assert_eq!(StreamMenus::from_header(&header), StreamMenus::NotBuffered);
    }

    #[test]
    fn env_overrides_keep_right_following_chunk() {
        let wire = |tuning: StreamTuning| match tuning.extension() {
            Some(StreamExtension::ParakeetBuffered(options)) => {
                Some((options.chunk_ms, options.right_ms))
            }
            _ => None,
        };
        // A chunk alone still sets the right context, as it always has.
        assert_eq!(wire(env()), Some((Some(160), Some(160))));
        assert_eq!(
            wire(StreamTuning {
                chunk_ms: Some(560),
                right_ms: Some(320),
            }),
            Some((Some(560), Some(320)))
        );
        // A right alone keeps the model's default chunk.
        assert_eq!(
            wire(StreamTuning {
                right_ms: Some(320),
                ..StreamTuning::default()
            }),
            Some((None, Some(320)))
        );
        assert_eq!(wire(short_chunk()), Some((Some(560), Some(560))));
        assert_eq!(wire(StreamTuning::default()), None);
    }

    #[test]
    fn a_non_parakeet_model_keeps_the_default_tuning() {
        assert_eq!(
            StreamTuning::for_model(false, short_chunk()),
            StreamTuning::default()
        );
        assert_eq!(
            StreamTuning::for_model(false, env()),
            StreamTuning::default()
        );
        assert_eq!(StreamTuning::for_model(true, short_chunk()), short_chunk());
    }

    #[test]
    fn nothing_probes_before_the_gated_probe() {
        let cache = StreamCache::default();
        assert_eq!(cache.stream(), None);
        assert!(!cache.wants(short_chunk()));
        assert!(!cache.wants(StreamTuning::default()));
    }

    #[test]
    fn the_same_tuning_does_not_probe_again() {
        let mut cache = StreamCache::default();
        assert!(cache.record(StreamTuning::default(), Some(StreamOptions::default())));
        assert!(!cache.wants(StreamTuning::default()));
        assert!(cache.wants(short_chunk()));
    }

    #[test]
    fn a_failed_probe_keeps_the_working_geometry_and_is_not_retried() {
        let mut cache = StreamCache::default();
        let working = StreamOptions::default();
        assert!(cache.record(StreamTuning::default(), Some(working.clone())));
        // The requested geometry cannot stream here: nothing changes.
        assert!(!cache.record(short_chunk(), None));
        assert_eq!(cache.stream(), Some(&working));
        assert!(
            !cache.wants(short_chunk()),
            "the same failed tuning is not retried"
        );
        assert!(
            !cache.wants(StreamTuning::default()),
            "the working one is kept"
        );
        // A different choice does ask again.
        assert!(cache.wants(env()));
    }

    #[test]
    fn a_later_probe_replaces_the_geometry() {
        let mut cache = StreamCache::default();
        cache.record(StreamTuning::default(), Some(StreamOptions::default()));
        let faster = StreamOptions {
            family: Some(StreamExtension::ParakeetBuffered(
                ParakeetBufferedStreamOptions {
                    left_ms: None,
                    chunk_ms: Some(560),
                    right_ms: Some(560),
                },
            )),
            ..Default::default()
        };
        assert!(cache.record(short_chunk(), Some(faster.clone())));
        assert_eq!(cache.stream(), Some(&faster));
        assert!(!cache.wants(short_chunk()));
    }
}

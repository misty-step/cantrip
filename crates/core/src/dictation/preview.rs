use super::{recognition::ProviderKeys, *};

impl Dictation {
    pub(super) fn start_previews(&self, generation: u64) {
        let this = self.clone();
        std::thread::spawn(move || this.preview(generation));
    }

    fn preview(&self, generation: u64) {
        let (id, terms, selected, model) = {
            let g = self.lock();
            let Some(take) = &g.take else { return };
            if g.generation != generation {
                return;
            }
            (
                take.id.clone(),
                take.cfg.vocabulary.clone(),
                take.cfg.engine.transcription_provider,
                take.cfg.engine.transcription_model.clone(),
            )
        };
        let path = self.deps.staging.dictation_audio(&id);
        if selected == crate::settings::TranscriptionProvider::Local {
            return;
        }
        let mut keys = ProviderKeys::load(self.deps.secrets.as_ref(), selected.cloud());
        if let Some(selected) = selected.cloud() {
            keys.available.retain(|(p, _)| *p == selected)
        }
        let mut live = keys
            .available
            .first()
            .and_then(|(provider, key)| self.deps.openrouter.live_words(*provider, key));
        if keys.available.is_empty() {
            return;
        }
        let mut cursor = 0;
        loop {
            let samples = {
                let g = self.lock();
                if g.generation != generation {
                    return;
                }
                let Phase::Recording(rec) = &g.phase else {
                    return;
                };
                let signal = rec.signal().unwrap();
                let samples = signal.lock().unwrap().samples;
                samples
            };
            let window = |start, end| {
                Tape::open(&path)
                    .and_then(|mut t| t.window(start, end))
                    .ok()
            };
            let started = Instant::now();
            let text = if let Some(stream) = live.as_mut() {
                // Keep up with the live edge after a slow handshake. The final
                // recognizer will independently read every sample from zero.
                let start = cursor.max(samples.saturating_sub(32000));
                let bytes = if start < samples {
                    window(start, samples)
                } else {
                    None
                };
                cursor = samples;
                match stream.partial(bytes.as_ref().map_or(&[], |w| &w[44..])) {
                    Ok(None) => None,
                    Ok(Some(text)) => {
                        let provider = keys.available[0].0;
                        let model = if provider == Provider::ElevenLabs {
                            "scribe_v2_realtime"
                        } else {
                            provider.model()
                        };
                        if self
                            .deps
                            .staging
                            .append_attempt(
                                &id,
                                provider.name(),
                                model,
                                &text,
                                started,
                                None,
                                "live",
                            )
                            .is_err()
                        {
                            return;
                        }
                        Some(text)
                    }
                    Err(_) => {
                        let provider = keys.available[0].0;
                        let model = if provider == Provider::ElevenLabs {
                            "scribe_v2_realtime"
                        } else {
                            provider.model()
                        };
                        if self
                            .deps
                            .staging
                            .append_attempt(
                                &id,
                                provider.name(),
                                model,
                                "",
                                started,
                                Some("disconnected"),
                                "live",
                            )
                            .is_err()
                        {
                            return;
                        }
                        live = None;
                        None
                    }
                }
            } else if samples >= cursor + 32000 {
                // Batch-only providers preview
                // a small rolling window. Only one request can be in flight.
                cursor = samples;
                window(samples.saturating_sub(96000), samples).and_then(|wav| {
                    if chunker::active_speech_secs(&wav) == 0.0 {
                        return None;
                    }
                    keys.available.iter().find_map(|(provider, key)| {
                        let model = if *provider == Provider::OpenRouter
                            && model == "google/gemini-4-neon"
                        {
                            &model
                        } else {
                            provider.model()
                        };
                        let start = Instant::now();
                        let result = self
                            .deps
                            .openrouter
                            .recognize_model(*provider, model, key, &wav, &terms);
                        let raw = result.as_deref().unwrap_or("");
                        let error = if result.is_err() {
                            Some("preview failed".to_owned())
                        } else {
                            check_transcript(raw, 0.0).err().map(|e| e.to_string())
                        };
                        self.deps
                            .staging
                            .append_attempt(
                                &id,
                                provider.name(),
                                model,
                                raw,
                                start,
                                error.as_deref(),
                                "preview",
                            )
                            .ok()?;
                        result.ok().filter(|_| error.is_none())
                    })
                })
            } else {
                None
            };
            if let Some(text) = text.filter(|s| check_transcript(s, 0.0).is_ok()) {
                let mut g = self.lock();
                if g.generation != generation || !matches!(g.phase, Phase::Recording(_)) {
                    return;
                }
                let words: Vec<_> = text.split_whitespace().rev().take(8).collect();
                let words = words.into_iter().rev().collect::<Vec<_>>().join(" ");
                g.partial = Some(words.chars().take(80).collect());
                drop(g);
                self.notify();
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

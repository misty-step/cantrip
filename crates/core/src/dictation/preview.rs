use super::{recognition::ProviderKeys, *};

impl Dictation {
    pub(super) fn start_previews(&self, generation: u64) {
        let this = self.clone();
        std::thread::spawn(move || this.preview(generation));
    }

    fn preview(&self, generation: u64) {
        let (id, terms, report) = {
            let g = self.lock();
            let Some(take) = &g.take else { return };
            if g.generation != generation {
                return;
            }
            (
                take.id.clone(),
                take.cfg.vocabulary.clone(),
                take.readiness.clone(),
            )
        };
        let path = self.deps.staging.dictation_audio(&id);
        let Some(report) = report else { return };
        let Some(active) = report.armed().next() else {
            return;
        };
        let Some(provider) = Provider::ALL
            .into_iter()
            .find(|p| p.name() == active.provider)
        else {
            return;
        };
        let mut engine = self.deps.openrouter.clone();
        engine.transcription_model.clone_from(&active.model);
        let mut keys = ProviderKeys::load(self.deps.secrets.as_ref(), Some(provider));
        keys.available
            .retain(|(p, _)| report.armed().any(|b| b.provider == p.name()));
        let mut live = keys
            .available
            .first()
            .and_then(|(provider, key)| engine.live_words(*provider, key));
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
                    Ok(text) => text,
                    Err(_) => {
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
                        engine
                            .recognize(*provider, key, &wav, &terms)
                            .ok()
                            .filter(|s| check_transcript(s, 0.0).is_ok())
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

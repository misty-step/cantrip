use super::*;

pub(super) struct ProviderKeys {
    pub(super) available: Vec<(Provider, String)>,
    pub(super) unreadable: bool,
}

impl ProviderKeys {
    pub(super) fn load(secrets: &dyn SecretStore, first: Option<Provider>) -> Self {
        let mut providers = Provider::ALL;
        providers.sort_by_key(|p| Some(*p) != first);
        let mut keys = Self {
            available: vec![],
            unreadable: false,
        };
        for provider in providers {
            match secrets.provider_key(provider) {
                Ok(Some(key)) if !key.trim().is_empty() => keys.available.push((provider, key)),
                Err(_) => keys.unreadable = true,
                _ => (),
            }
        }
        keys
    }
}

impl Worker {
    pub(super) fn produce(
        &self,
        id: &str,
        cfg: &TakeConfig,
        provider: Option<Provider>,
    ) -> Result<Produced, String> {
        let start = Instant::now();
        let deps = &self.controller.deps;
        let mut item = self.update(|| self.staging().begin_processing(id))?;
        let path = self.staging().dictation_audio(id);
        let mut tape = Tape::open(&path).map_err(|_| "Cannot read tape")?;
        if tape.samples == 0 {
            return Err("No recorded audio".into());
        }
        let keys = ProviderKeys::load(deps.secrets.as_ref(), provider);
        let total =
            std::iter::successors(tape.next_bounds(0), |&(_, end)| tape.next_bounds(end)).count();
        let mut cursor = 0;
        for chunk in &item.chunks {
            if tape.next_bounds(cursor) != Some((chunk.start, chunk.end)) {
                return Err("Saved chunk bounds do not match tape".into());
            }
            cursor = chunk.end;
        }

        while let Some((start, end)) = tape.next_bounds(cursor) {
            if total > 1 {
                self.show(Hud::ChunkProgress {
                    completed: item.chunks.len(),
                    total,
                })?
            }
            let bytes = tape
                .window(start, end)
                .map_err(|_| "Cannot read tape window")?;
            let active = chunker::active_speech_secs(&bytes);
            let mut accepted = None;
            let mut offline_only = !keys.unreadable;
            let mut reason = FIX_KEY_UNREADABLE.to_owned();
            for (index, (provider, key)) in keys.available.iter().enumerate() {
                drop(self.current()?);
                match deps
                    .openrouter
                    .recognize(*provider, key, &bytes, &cfg.vocabulary)
                {
                    Ok(text) => match check_transcript(&text, active) {
                        Ok(()) => {
                            accepted = Some(text);
                            break;
                        }
                        Err(error) => {
                            offline_only = false;
                            reason = format!("{} · {error}", provider.name())
                        }
                    },
                    Err(error) => {
                        offline_only &= matches!(error, SpeechError::Offline(_));
                        reason = match error {
                            SpeechError::Empty => format!("{} · no words", provider.name()),
                            SpeechError::Http { status, .. } => {
                                format!("{} · HTTP {status}", provider.name())
                            }
                            _ => format!("{} transcription failed", provider.name()),
                        };
                    }
                }
                item.incident = true;
                self.update(|| self.staging().write_item(&item))?;
                if let Some((next, _)) = keys.available.get(index + 1) {
                    self.show(Hud::ProviderRetry {
                        reason: reason.clone(),
                        next: next.name().into(),
                    })?
                }
            }
            let on_device = accepted.is_none();
            let text = match accepted {
                Some(text) => text,
                None if offline_only => {
                    drop(self.current()?);
                    let text = if total == 1 {
                        offline::recognize_locally(deps.local.as_ref(), &path)?
                    } else {
                        use std::io::Write;
                        let mut file = tempfile::Builder::new()
                            .suffix(".wav")
                            .tempfile_in(self.staging().root())
                            .map_err(|_| "Cannot stage local chunk")?;
                        file.write_all(&bytes)
                            .map_err(|_| "Cannot stage local chunk")?;
                        offline::recognize_locally(deps.local.as_ref(), file.path())?
                    };
                    check_transcript(&text, active).map_err(|e| format!("On-device · {e}"))?;

                    text
                }
                None => return Err(reason),
            };
            item.chunks.push(AcceptedChunk {
                start,
                end,
                text,
                on_device,
                active_ms: (active * 1000.0).round() as u64,
            });
            self.update(|| self.staging().write_item(&item))?;
            cursor = end;
        }
        let local = item.chunks.iter().any(|chunk| chunk.on_device);
        let all_local = item.chunks.iter().all(|c| c.on_device);
        let raw = chunker::stitch_chunks(&item.chunks);
        let mut produced = Produced {
            text: raw,
            note: all_local.then_some(HudNote::OnDevice),
            transcribe_ms: ms(start.elapsed()),
            rewrite_ms: None,
        };
        if cfg.post_processing && cfg.mode != Mode::Raw && !local {
            let start = Instant::now();
            let key = keys
                .available
                .iter()
                .find(|(p, _)| *p == Provider::OpenRouter);
            // Rewrite only the new words in each accepted window, up to
            // REWRITE_CONCURRENCY windows at once, each under its own
            // REWRITE_TIMEOUT (a window waiting for a transport slot still
            // held by a timed-out request spends its own deadline waiting). A window whose rewrite errs, times out, is
            // truncated or mangled keeps its raw words; every other window
            // stays cleaned, and the parts join in window order.
            let cleaned = key.map(|(_, key)| {
                let parts: Vec<_> = chunker::unique_parts(&item.chunks)
                    .filter(|(_, unique)| !unique.is_empty())
                    .collect();
                let rewritten = chunker::map_ordered(
                    &parts,
                    chunker::REWRITE_CONCURRENCY,
                    |&(chunk, unique)| {
                        drop(self.current().ok()?);
                        let text = deps
                            .openrouter
                            .rewrite(key, cfg.mode, unique, &cfg.vocabulary, REWRITE_TIMEOUT)
                            .ok()?;
                        check_transcript(&text, chunk.active_ms as f64 / 1000.0).ok()?;
                        Some(text)
                    },
                );
                let all_clean = rewritten.iter().all(Option::is_some);
                let text = parts
                    .iter()
                    .zip(rewritten)
                    .map(|(&(_, unique), part)| part.unwrap_or_else(|| unique.to_owned()))
                    .collect::<Vec<_>>()
                    .join(" ");
                (text, all_clean)
            });
            match cleaned {
                Some((text, true)) => produced.text = text,
                // Any raw window is reported; the rest stay cleaned.
                Some((text, false)) => {
                    produced.text = text;
                    produced.note = Some(HudNote::RawCleanupSkipped)
                }
                None => produced.note = Some(HudNote::RawCleanupSkipped),
            }
            produced.rewrite_ms = Some(ms(start.elapsed()));
        }
        if local && !all_local && cfg.post_processing && cfg.mode != Mode::Raw {
            produced.note = Some(HudNote::RawCleanupSkipped)
        }
        // Write-ahead history: raw and final text are durable before any
        // handoff, so a crash or failed delivery is always a 1-click re-paste.
        item.raw_text = Some(chunker::stitch_chunks(&item.chunks));
        item.text = Some(produced.text.clone());
        self.update(|| self.staging().write_item(&item))?;
        Ok(produced)
    }
}

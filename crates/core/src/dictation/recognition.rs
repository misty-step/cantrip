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
        let settings = &cfg.settings;
        let mut engine = deps.openrouter.clone();
        engine
            .transcription_model
            .clone_from(&settings.transcription_model);
        engine
            .post_processing_model
            .clone_from(&settings.post_processing_model);
        let report = self
            .current()?
            .take
            .as_ref()
            .and_then(|t| t.readiness.clone());
        if let Some(model) = report.as_ref().and_then(|r| r.rewrite_model.as_ref()) {
            engine.post_processing_model.clone_from(model)
        }
        let mut keys = ProviderKeys::load(
            deps.secrets.as_ref(),
            provider.or(settings.transcription_provider.cloud()),
        );
        let rewrite_key = keys
            .available
            .iter()
            .find(|(p, _)| *p == Provider::OpenRouter)
            .map(|(_, key)| key.clone());
        if let Some(r) = &report {
            keys.available
                .retain(|(p, _)| r.armed().any(|b| b.provider == p.name()));
        }
        let local_armed = report
            .as_ref()
            .is_none_or(|r| r.armed().any(|b| b.provider == "local"));
        let prefer_local = local_armed
            && provider.is_none()
            && settings.transcription_provider == crate::settings::TranscriptionProvider::Local;
        let mut models = Vec::new();
        let mut router_model_replaced = false;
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
            let mut local_text = None;
            let recognize_local = || -> Result<String, String> {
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
                Ok(text)
            };
            if prefer_local {
                local_text = recognize_local().ok();
            }

            let mut reason = FIX_KEY_UNREADABLE.to_owned();
            for (index, (provider, key)) in keys.available.iter().enumerate() {
                drop(self.current()?);
                if local_text.is_some() {
                    break;
                }
                let model = report
                    .as_ref()
                    .and_then(|r| r.armed().find(|b| b.provider == provider.name()))
                    .map(|b| b.model.as_str())
                    .unwrap_or_else(|| provider.model(&settings.transcription_model));
                engine.transcription_model = model.into();
                let mut reply = engine.recognize(*provider, key, &bytes, &cfg.vocabulary);
                if *provider == Provider::OpenRouter
                    && matches!(reply, Err(SpeechError::Http { status: 404, .. }))
                    && model != crate::speech::ROUTER_FALLBACK
                {
                    router_model_replaced = true;
                    engine.transcription_model = crate::speech::ROUTER_FALLBACK.into();
                    reply = engine.recognize(*provider, key, &bytes, &cfg.vocabulary);
                }
                match reply {
                    Ok(text) => match check_transcript(&text, active) {
                        Ok(()) => {
                            models.push(format!(
                                "{} {}",
                                provider.name(),
                                provider.model(&engine.transcription_model)
                            ));
                            accepted = Some(text);
                            break;
                        }
                        Err(error) => reason = format!("{} · {error}", provider.name()),
                    },
                    Err(error) => {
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
                None if local_text.is_some() => local_text.unwrap(),
                None if local_armed
                    && !prefer_local
                    && (keys.available.is_empty() && !keys.unreadable
                        || deps.local.availability() == crate::ports::LocalAvailability::Ready) =>
                {
                    recognize_local()?
                }
                None => return Err(reason),
            };
            if on_device {
                models.push(format!("On-Device {}", deps.local.model_name()))
            }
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
            models,
            text: raw,
            note: all_local.then_some(HudNote::OnDevice),
            transcribe_ms: ms(start.elapsed()),
            rewrite_ms: None,
        };
        if router_model_replaced && engine.post_processing_model == crate::speech::REWRITE_MODEL {
            engine.post_processing_model = crate::speech::ROUTER_FALLBACK.into();
        }
        if cfg.post_processing && cfg.mode != Mode::Raw && !local {
            let start = Instant::now();
            // Rewrite only the new words in each accepted window. The
            // entire cleanup shares one deadline and succeeds as a unit.
            let cleaned = rewrite_key.as_deref().and_then(|key| {
                let mut parts = Vec::new();
                for (chunk, unique) in chunker::unique_parts(&item.chunks) {
                    if unique.is_empty() {
                        continue;
                    }
                    drop(self.current().ok()?);
                    let remaining = REWRITE_TIMEOUT.checked_sub(start.elapsed())?;
                    let text = engine
                        .rewrite(key, cfg.mode, unique, &cfg.vocabulary, remaining)
                        .ok()?;
                    check_transcript(&text, chunk.active_ms as f64 / 1000.0).ok()?;
                    parts.push(text);
                }
                Some(parts.join(" "))
            });
            if let Some(text) = cleaned {
                produced.text = text
            } else {
                produced.note = Some(HudNote::RawCleanupSkipped)
            }
            produced.rewrite_ms = Some(ms(start.elapsed()));
        }
        if local && !all_local && cfg.post_processing && cfg.mode != Mode::Raw {
            produced.note = Some(HudNote::RawCleanupSkipped)
        }
        Ok(produced)
    }
}

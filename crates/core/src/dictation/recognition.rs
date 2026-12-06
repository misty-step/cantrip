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
        let selection = cfg.engine.transcription_provider;
        let keys = ProviderKeys::load(deps.secrets.as_ref(), provider.or(selection.cloud()));
        let local_ready = deps.local.availability() == crate::ports::LocalAvailability::Ready;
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
            let mut reason = if keys.unreadable {
                FIX_KEY_UNREADABLE.to_owned()
            } else {
                "No armed transcription engine".into()
            };
            let mut clouds = keys
                .available
                .iter()
                .filter(|(p, _)| {
                    selection != crate::settings::TranscriptionProvider::Local
                        && provider
                            .or(selection.cloud())
                            .is_none_or(|selected| selected == *p)
                })
                .peekable();
            while let Some((provider, key)) = clouds.next() {
                drop(self.current()?);
                let model = if *provider == Provider::OpenRouter
                    && cfg.engine.transcription_model == "google/gemini-4-neon"
                {
                    cfg.engine.transcription_model.as_str()
                } else {
                    provider.model()
                };
                let attempt = Instant::now();
                let reply =
                    deps.openrouter
                        .recognize_model(*provider, model, key, &bytes, &cfg.vocabulary);
                let error = match &reply {
                    Ok(text) => check_transcript(text, active).err().map(|e| e.to_string()),
                    Err(error) => Some(error.summary()),
                };
                self.staging()
                    .append_attempt(
                        id,
                        provider.name(),
                        model,
                        reply.as_deref().unwrap_or(""),
                        attempt,
                        error.as_deref(),
                        "final",
                    )
                    .map_err(|_| "Cannot save transcription artifact")?;
                if let Some(error) = error {
                    reason = format!("{} · {error}", provider.name());
                    item.incident = true;
                    self.update(|| self.staging().write_item(&item))?;
                    let next = if local_ready {
                        Some("Local Parakeet")
                    } else {
                        clouds.peek().map(|(p, _)| p.name())
                    };
                    if let Some(next) = next {
                        self.show(Hud::ProviderRetry {
                            reason: reason.clone(),
                            next: next.into(),
                        })?
                    }
                    if local_ready {
                        break;
                    }
                } else {
                    item.model = format!("{provider:?} · {model}");
                    accepted = reply.ok();
                    break;
                }
            }
            let on_device = accepted.is_none();
            let text = match accepted {
                Some(text) => text,
                None if local_ready => {
                    drop(self.current()?);
                    let attempt = Instant::now();
                    let result = if total == 1 {
                        offline::recognize_locally(deps.local.as_ref(), &path)
                    } else {
                        use std::io::Write;
                        let mut file = tempfile::Builder::new()
                            .suffix(".wav")
                            .tempfile_in(self.staging().root())
                            .map_err(|_| "Cannot stage local chunk")?;
                        file.write_all(&bytes)
                            .map_err(|_| "Cannot stage local chunk")?;
                        offline::recognize_locally(deps.local.as_ref(), file.path())
                    };
                    let error = match &result {
                        Ok(text) => check_transcript(text, active).err().map(|e| e.to_string()),
                        Err(e) => Some(e.clone()),
                    };
                    self.staging()
                        .append_attempt(
                            id,
                            "local",
                            crate::settings::LOCAL_MODEL,
                            result.as_deref().unwrap_or(""),
                            attempt,
                            error.as_deref(),
                            "final",
                        )
                        .map_err(|_| "Cannot save transcription artifact")?;
                    if let Some(reason) = error {
                        return Err(reason);
                    }
                    item.model = format!("Local · {}", crate::settings::LOCAL_MODEL);
                    result?
                }
                None => return Err(reason),
            };
            item.chunks.push(AcceptedChunk {
                engine: item.model.clone(),
                start,
                end,
                text,
                on_device,
                active_ms: (active * 1000.0).round() as u64,
            });
            self.update(|| self.staging().write_item(&item))?;
            cursor = end;
        }
        let all_local = item.chunks.iter().all(|c| c.on_device);
        let raw = chunker::stitch_chunks(&item.chunks);
        let mut produced = Produced {
            text: raw.clone(),
            note: all_local.then_some(HudNote::OnDevice),
            transcribe_ms: ms(start.elapsed()),
            rewrite_ms: None,
        };
        item.output_model = "Off (Raw)".into();
        if cfg.post_processing
            && cfg.mode != Mode::Raw
            && keys
                .available
                .iter()
                .any(|(p, _)| *p == Provider::OpenRouter)
        {
            let start = Instant::now();
            let key = keys
                .available
                .iter()
                .find(|(p, _)| *p == Provider::OpenRouter);
            // Rewrite only the new words in each accepted window. The
            // entire cleanup shares one deadline and succeeds as a unit.
            let cleaned = (|| -> Result<Option<String>, String> {
                let Some((_, key)) = key else { return Ok(None) };
                let mut parts = Vec::new();
                for (chunk, unique) in chunker::unique_parts(&item.chunks) {
                    if unique.is_empty() {
                        continue;
                    }
                    drop(self.current()?);
                    let Some(remaining) = REWRITE_TIMEOUT.checked_sub(start.elapsed()) else {
                        return Ok(None);
                    };
                    let pass = Instant::now();
                    let result = deps.openrouter.rewrite_candidate(
                        &cfg.engine.post_processing_model,
                        key,
                        cfg.mode,
                        unique,
                        &cfg.vocabulary,
                        remaining,
                    );
                    let output = result.as_ref().map_or("", |(text, _)| text.as_str());
                    let valid = result.as_ref().is_ok_and(|(_, status)| status.is_ok())
                        && check_transcript(output, chunk.active_ms as f64 / 1000.0).is_ok();
                    self.postpass(
                        id,
                        cfg.mode,
                        &cfg.engine.post_processing_model,
                        unique,
                        output,
                        pass,
                        valid,
                    )?;
                    if !valid {
                        return Ok(None);
                    }
                    parts.push(output.to_owned());
                }
                Ok(Some(parts.join(" ")))
            })()?;
            if let Some(text) = cleaned {
                item.output_model = format!(
                    "{} · {}",
                    cfg.mode.label(),
                    cfg.engine.post_processing_model
                );
                produced.text = text
            } else {
                produced.note = Some(HudNote::RawCleanupSkipped)
            }
            produced.rewrite_ms = Some(ms(start.elapsed()));
        }
        if produced.rewrite_ms.is_none() || produced.note == Some(HudNote::RawCleanupSkipped) {
            self.postpass(id, Mode::Raw, "none", &raw, &raw, Instant::now(), true)?;
        }
        item.output = produced.text.clone();
        self.update(|| self.staging().write_item(&item))?;
        Ok(produced)
    }
}

impl Worker {
    #[allow(clippy::too_many_arguments)]
    fn postpass(
        &self,
        id: &str,
        mode: Mode,
        model: &str,
        input: &str,
        output: &str,
        start: Instant,
        ok: bool,
    ) -> Result<(), String> {
        let record = serde_json::json!({
            "pass_id": crate::staging::unique_suffix(),
            "timestamp": unix_now(),
            "mode": mode,
            "provider": if mode == Mode::Raw {"local"} else {"openrouter"},
            "model": model,
            "input_text": input,
            "output_text": output,
            "latency_ms": ms(start.elapsed()),
            "status": if ok {"ok"} else {"failed"}
        });
        self.staging()
            .append_artifact(id, "postproc", &record)
            .map_err(|_| "Cannot save post-processing artifact".into())
    }
}

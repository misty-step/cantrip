//! One session per sheet. Workers never retain Ui or a settings path. Closing
//! the sheet drops its receivers, so a late speech response cannot edit cleanup.
use super::*;
use crate::cantrip::config::PostProcMode;
use std::sync::mpsc::{self, Receiver, TryRecvError};

type Reply = Result<Vec<Model>, Failure>;

#[derive(Default)]
pub(in crate::rune_ui) struct State {
    pub(super) query: TextEdit,
    pub(super) highlight: controls::Highlight,
    pub(super) filter: Option<Provider>,
    pub(super) sources: Vec<Source>,
    pub(super) message: Option<&'static str>,
    pub(super) active: Option<String>,
    pub(super) cleanup: Option<PostProcMode>,
    pub(super) limit: usize,
    saved: Vec<String>,
}

pub(super) struct Source {
    pub provider: Provider,
    pub result: Option<Reply>,
    pending: Option<Receiver<Reply>>,
}

impl State {
    pub(super) fn matches(&self) -> Vec<&Model> {
        let query = self.query.text.to_lowercase();
        let mut hits: Vec<_> = self
            .sources
            .iter()
            .filter(|s| self.filter.is_none_or(|p| p == s.provider))
            .filter_map(|s| s.result.as_ref()?.as_ref().ok())
            .flatten()
            .filter(|m| {
                if query.trim().is_empty() {
                    return true;
                }
                let index =
                    format!("{} {} {}", provider_name(m.provider), m.name, m.id).to_lowercase();
                query.split_whitespace().all(|word| index.contains(word))
            })
            .collect();
        // Keep the user's existing routes easy to find without passing off
        // absent or retired models as newly discovered results.
        hits.sort_by_cached_key(|m| {
            let key = m.selection();
            (
                self.active.as_ref() != Some(&key),
                self.saved
                    .iter()
                    .position(|s| s == &key)
                    .unwrap_or(usize::MAX),
            )
        });
        hits
    }
}

pub(in crate::rune_ui::picker) fn start(ui: &mut Ui, task: Task) {
    let cfg = ui.cantrip_config();
    let google = format!("gemini:{}", cfg.transcription.model);
    let router = cfg.transcription.openrouter_model;
    let pp = &cfg.post_processing;
    let (active, saved, cleanup) = match task {
        Task::Cleanup => (
            Some(pp.effective_target().0.to_owned()),
            pp.model_choices().into_iter().map(str::to_owned).collect(),
            Some(pp.mode),
        ),
        Task::Speech => (
            match ui.settings.transcription.model {
                TranscriptionModelId::GeminiTranscribe1 => Some(google.clone()),
                TranscriptionModelId::OpenRouterAudio => Some(router.clone()),
                _ => None,
            },
            vec![google, router],
            None,
        ),
    };
    ui.picker.catalog = State {
        active,
        saved,
        cleanup,
        limit: PAGE,
        ..State::default()
    };
    refresh(ui);
}

pub(super) fn refresh(ui: &mut Ui) {
    let task = if ui.picker.catalog.cleanup.is_some() {
        Task::Cleanup
    } else {
        Task::Speech
    };
    ui.picker.catalog.message = None;
    ui.picker.catalog.highlight = Default::default();
    ui.picker.catalog.limit = PAGE;
    // Repeated presses only reissue completed requests.
    for provider in [Provider::Gemini, Provider::OpenRouter] {
        let live = ui.live();
        let wake = ui.modes.waker.clone();
        let sources = &mut ui.picker.catalog.sources;
        if sources
            .iter()
            .any(|s| s.provider == provider && s.pending.is_some())
        {
            continue;
        }
        sources.retain(|s| s.provider != provider);
        let mut source = Source {
            provider,
            result: None,
            pending: None,
        };
        if live {
            let (tx, rx) = mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("cantrip-model-list".into())
                .spawn(move || {
                    let _ = tx.send(catalog::discover(provider, task));
                    if let Some(wake) = wake {
                        wake();
                    }
                });
            if spawned.is_ok() {
                source.pending = Some(rx);
            } else {
                source.result = Some(Err(Failure::Unavailable));
            }
        } else {
            source.result = Some(Ok(fixture(provider, task)));
        }
        sources.push(source);
    }
    ui.picker
        .catalog
        .sources
        .sort_by_key(|s| s.provider != Provider::Gemini);
}

pub(in crate::rune_ui) fn poll(ui: &mut Ui) -> bool {
    let mut changed = false;
    for source in &mut ui.picker.catalog.sources {
        let Some(rx) = &source.pending else { continue };
        source.result = Some(match rx.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Disconnected) => Err(Failure::Unavailable),
        });
        source.pending = None;
        changed = true;
    }
    changed
}

pub(super) fn choose(ui: &mut Ui, model: &Model) {
    if !ui.live() {
        super::super::close(ui);
        return;
    }
    let Some(path) = Config::path() else {
        ui.picker.catalog.message = Some(tr("Could not save model"));
        return;
    };
    let result = if let Some(mode) = ui.picker.catalog.cleanup {
        config::set_postproc_model(&path, mode, &model.selection())
    } else {
        config::set_speech_model(&path, model)
    };
    if result.is_err() {
        ui.picker.catalog.message = Some(tr("Could not save model"));
        return;
    }
    if ui.picker.catalog.cleanup.is_none() {
        ui.send(Request::ChooseModel {
            model: match model.provider {
                Provider::Gemini => TranscriptionModelId::GeminiTranscribe1,
                Provider::OpenRouter => TranscriptionModelId::OpenRouterAudio,
            },
            language: super::super::language(ui).to_owned(),
        });
    }
    super::super::close(ui);
}

// Immutable data only for detached --snap scenes and UI tests.
fn fixture(provider: Provider, task: Task) -> Vec<Model> {
    let choices: &[(&str, &str)] = match (provider, task) {
        (Provider::Gemini, Task::Speech) => &[
            ("gemini-transcribe-1", "Gemini Transcribe 1"),
            ("gemini-3.8-flash", "Gemini 3.8 Flash"),
            ("gemini-2.5-pro", "Gemini 2.5 Pro"),
        ],
        (Provider::Gemini, Task::Cleanup) => &[
            ("gemini-3.8-flash", "Gemini 3.8 Flash"),
            ("gemini-2.5-pro", "Gemini 2.5 Pro"),
        ],
        (Provider::OpenRouter, Task::Speech) => &[
            ("google/gemini-3.8-flash", "Gemini 3.8 Flash"),
            ("openai/gpt-audio", "GPT Audio"),
        ],
        (Provider::OpenRouter, Task::Cleanup) => &[
            ("openai/gpt-6.1-terra", "GPT-6.1 Terra"),
            ("thinkingmachines/inkling-2-small", "Inkling 2 Small"),
            ("google/gemini-3.8-flash", "Gemini 3.8 Flash"),
            ("anthropic/claude-sonnet", "Claude Sonnet"),
        ],
    };
    choices
        .iter()
        .map(|(id, name)| Model {
            provider,
            id: (*id).into(),
            name: (*name).into(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_ui::scenes::mac_fixture;

    #[test]
    fn cantrip_search_filters_before_paging_and_preserves_provider_identity() {
        let mut ui = mac_fixture();
        start(&mut ui, Task::Speech);
        let state = &mut ui.picker.catalog;
        state.query.text = "GeMiNi FLASH".into();
        let models = state.matches();
        assert_eq!(models.len(), 2);
        assert_ne!(models[0].selection(), models[1].selection());
        state.filter = Some(Provider::Gemini);
        assert_eq!(state.matches()[0].selection(), "gemini:gemini-3.8-flash");
        state.sources[0].result = Some(Ok((0..120)
            .map(|n| Model {
                provider: Provider::Gemini,
                id: format!("gemini-test-{n}"),
                name: format!("Sample {n}"),
            })
            .collect()));
        state.query.text = "119".into();
        assert_eq!(state.matches()[0].id, "gemini-test-119");
        state.query.text = "no such model".into();
        assert!(state.matches().is_empty());
    }

    #[test]
    fn cantrip_catalog_isolates_slow_failed_and_closed_requests() {
        let mut ui = mac_fixture();
        start(&mut ui, Task::Speech);
        let (tx, rx) = mpsc::channel();
        let source = &mut ui.picker.catalog.sources[0];
        source.result = None;
        source.pending = Some(rx);
        assert!(!poll(&mut ui));
        assert!(
            ui.picker
                .catalog
                .matches()
                .iter()
                .all(|m| m.provider == Provider::OpenRouter)
        );
        drop(tx);
        assert!(poll(&mut ui));
        assert_eq!(
            ui.picker.catalog.sources[0].result,
            Some(Err(Failure::Unavailable))
        );
        assert_eq!(ui.picker.catalog.matches().len(), 2);
        let (tx, rx) = mpsc::channel();
        ui.picker.catalog.sources[1].pending = Some(rx);
        super::super::super::on_close(&mut ui);
        start(&mut ui, Task::Cleanup);
        assert!(
            tx.send(Ok(fixture(Provider::OpenRouter, Task::Speech)))
                .is_err()
        );
        assert!(!poll(&mut ui));
        assert!(
            ui.picker
                .catalog
                .matches()
                .iter()
                .all(|m| !m.id.contains("transcribe") && !m.id.contains("audio"))
        );
    }
}

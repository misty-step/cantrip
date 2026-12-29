//! Synthetic Cantrip settings shared by all desktop previews.

use super::*;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(in crate::rune_ui) enum CantripPreview {
    #[default]
    Normal,
    Motion,
    SetupRequired,
    Recovery,
}

pub(in crate::rune_ui) fn cantrip_fixture(ui: &mut Ui) {
    *ui = mac_fixture();
    ui.history.activity.audio_ms = [180_000, 600_000, 0, 840_000, 420_000, 120_000, 540_000];
    #[cfg(test)]
    {
        ui.cantrip_fixture = true;
    }
    ui.settings.transcription.model =
        crate::transcription::models::TranscriptionModelId::GeminiTranscribe1;
    ui.preview_config.transcription.model = "gemini-transcribe-1".into();
    let pp = &mut ui.preview_config.post_processing;
    pp.clean_selection = "openai/gpt-6.1-terra".into();
    pp.elevate_selection = "thinkingmachines/inkling-2-small".into();
    pp.clean
        .reasoning
        .insert(pp.clean_selection.clone(), "low".into());
    pp.elevate
        .reasoning
        .insert(pp.elevate_selection.clone(), "medium".into());
    ui.build_preview = Some(crate::rune_ui::sidebar::BuildKind::Release);
}

pub(super) fn meetings(ui: &mut Ui) {
    cantrip_fixture(ui);
    ui.pane = Pane::Meetings;
}

pub(super) fn meeting_live(ui: &mut Ui) {
    meetings(ui);
    ui.meetings.select("preview-live".into());
}

pub(super) fn meeting_setup(ui: &mut Ui) {
    meetings(ui);
    ui.settings.meetings.enabled = false;
    ui.platform.system_audio = false;
}

pub(super) fn meeting_empty(ui: &mut Ui) {
    meetings(ui);
    ui.meetings = meetings::MeetingsPane::default();
}

#[cfg(all(target_os = "macos", hex_capture))]
pub(super) fn phone_history(ui: &mut Ui) {
    cantrip_fixture(ui);
    ui.pane = Pane::History;
    ui.history = history::HistoryPane::fixture();
    ui.history.selected = None;
    ui.captures = captures::CapturesPane::fixture_empty();
    ui.settings.capture.enabled = false;
    ui.settings.labs.screenshots = false;
    ui.history.unified.enabled = true;
    ui.history.shared_fixture();
}

#[cfg(target_os = "linux")]
pub(super) fn account(ui: &mut Ui) {
    cantrip_fixture(ui);
    ui.platform.caps = platform::Capabilities::LINUX;
    crate::rune_ui::account::open(ui);
}

pub(super) fn history_shared(ui: &mut Ui) {
    cantrip_fixture(ui);
    ui.platform.caps = platform::Capabilities::LINUX;
    ui.pane = Pane::History;
    ui.history = history::HistoryPane::fixture();
    ui.history.selected = None;
    ui.history.shared_fixture();
}

pub(super) fn setup_required(ui: &mut Ui) {
    cantrip_fixture(ui);
    ui.cantrip_preview = CantripPreview::SetupRequired;
    ui.settings.dictation_hotkey = HotkeyBinding {
        modifiers: Default::default(),
        key: None,
    };
}

pub(super) fn api_keys(ui: &mut Ui) {
    cantrip_fixture(ui);
    crate::rune_ui::api_keys::open(ui);
}

pub(super) fn settings_recording(ui: &mut Ui) {
    cantrip_fixture(ui);
    ui.view.as_mut().unwrap().listener.status = crate::desktop::host::ListenerStatus::Recording;
}

pub(super) fn transcribing(ui: &mut Ui) {
    cantrip_fixture(ui);
    ui.view.as_mut().unwrap().listener.status = crate::desktop::host::ListenerStatus::Transcribing;
}

pub(super) fn history_summary(ui: &mut Ui) {
    cantrip_fixture(ui);
    ui.pane = Pane::History;
    ui.history = history::HistoryPane::summary_fixture();
}

pub(super) fn summary_settings(ui: &mut Ui) {
    cantrip_fixture(ui);
    ui.settings.meetings.enabled = true;
    ui.settings.meetings.summaries = crate::app_settings::MeetingSummaries::Helium;
    ui.pane = Pane::Meetings;
    ui.meetings.view = meetings::View::Settings;
}

pub(super) fn history_audio(ui: &mut Ui) {
    cantrip_fixture(ui);
    ui.pane = Pane::History;
    ui.history = history::HistoryPane::audio_fixture();
}

pub(super) fn history_fallback(ui: &mut Ui) {
    cantrip_fixture(ui);
    ui.pane = Pane::History;
    ui.history = history::HistoryPane::fallback_fixture();
}

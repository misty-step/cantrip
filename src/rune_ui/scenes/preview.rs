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
    ui.history.unified.phone_fixture();
}

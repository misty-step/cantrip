//! Meetings' one setup screen, shown until Meetings is on: what it does,
//! the three things worth deciding first (System audio, what happens when
//! a call starts, Calendar), and Turn on Meetings as its one action. Each
//! row acts in place, so nothing waits for a second screen.

use crate::rune_ui::lists::row_button;
use rune::{El, col, row, text};

use super::super::cantrip_theme::{Sky, filaments};
use super::super::controls::{ButtonKind, METRICS, Paint, button, card, icon_row, icon_toggle_row};
use super::super::lists::{allowed, permission_control, setup_header};
use super::super::platform::{CalendarRequest, PlatformRequest};
use super::super::{Ui, icons};
use crate::app_settings::{MeetingPolicy, MeetingRetention};
use crate::calendar::CalendarAccess;
use crate::desktop::i18n::{tr, tr_fill};
use crate::desktop::onboarding::{PermissionAction, PermissionKind};

fn cloud_audio(ui: &Ui) -> Option<&'static str> {
    use crate::transcription::models::TranscriptionModelId::{GeminiTranscribe1, OpenRouterAudio};
    if matches!(
        ui.settings.transcription.model,
        GeminiTranscribe1 | OpenRouterAudio
    ) && (!ui.live() || !crate::cantrip::offline::forced())
        && ui.cantrip_config().allows_cloud_audio()
    {
        Some(tr(
            "Cloud speech providers can receive your microphone and call audio.",
        ))
    } else {
        None
    }
}

pub(super) fn cloud_notice(ui: &Ui, p: Paint) -> Option<El> {
    let copy = cloud_audio(ui)?;
    if !p.is_cantrip() {
        return Some(super::super::controls::note(
            "meeting-cloud-audio",
            copy,
            p.muted(),
        ));
    }
    Some(
        row()
            .key("meeting-cloud-audio")
            .gap(8.)
            .center_y()
            .pt(12.)
            .child(
                rune::icon(&rune_theme_opencode::icons::CLOUD_UPLOAD, METRICS.icon)
                    .key("cloud")
                    .color(p.k.c.icon_muted)
                    .a11y_hidden(),
            )
            .child(
                text(copy)
                    .key("copy")
                    .font(p.description())
                    .color(p.muted())
                    .wrap()
                    .grow(1.),
            ),
    )
}

pub(super) fn signal(p: Paint, width: u32, height: u32, sky: Sky, animate: bool) -> El {
    rune::el()
        .key("meeting-signal")
        .size(width as f32, height as f32)
        .child(filaments(p.k, width, height, sky, animate))
        .a11y_hidden()
}

/// The print marks a fresh start. Keep enough room for all four setup
/// rows in a short window when Calendar is connected.
pub(super) fn intro(p: Paint, title: &str, hint: &str, compact: bool) -> El {
    col()
        .key("header")
        .center()
        .gap(8.)
        .w(METRICS.setup_w)
        .child(signal(
            p,
            if compact { 208 } else { 360 },
            if compact { 52 } else { 100 },
            Sky::Still,
            false,
        ))
        .child(
            text(title)
                .key("title")
                .role("heading")
                .level(1)
                .font(if compact {
                    p.display()
                } else {
                    super::super::cantrip_theme::WORDMARK
                })
                .color(p.text())
                .align(rune::Align::Center)
                .wrap(),
        )
        .child(
            text(hint)
                .key("hint")
                .font(p.row_title())
                .color(p.muted())
                .align(rune::Align::Center)
                .wrap()
                .w(METRICS.setup_w),
        )
}

/// The setup column: header, the setup card, Turn on Meetings, and where
/// transcripts are kept, centred in the pane.
pub(in crate::rune_ui) fn setup(ui: &Ui, p: Paint, compact: bool, layer: &mut Vec<El>) -> El {
    let title = tr("Transcribe your meetings");
    let hint = cloud_audio(ui)
        .unwrap_or_else(|| tr("Records your mic and call audio locally. No bots join your calls."));
    let header = if p.is_cantrip() {
        intro(p, title, hint, compact)
    } else {
        setup_header(p, super::super::sidebar::Pane::Meetings.icon(), title, hint)
    };
    let compact = p.is_cantrip() && compact;
    let column = col()
        .key("column")
        .w(METRICS.setup_w)
        .gap(if compact { 12. } else { METRICS.section_gap })
        .child(header)
        .child(card(p, "setup", rows(ui, p, layer)))
        .child(
            col()
                .key("foot")
                .center()
                .gap(METRICS.row_px)
                // What is kept, then the action that accepts it.
                .child(kept_note(ui, p))
                .child(button(
                    p,
                    "meetings-turn-on",
                    tr("Turn on Meetings"),
                    ButtonKind::Primary,
                    |ui: &mut Ui, _| {
                        ui.update(|settings| settings.meetings.enabled = true);
                    },
                )),
        );
    let content = if p.is_cantrip() {
        super::ld::fit_scroll_body(p.k, "setup-scroll", column)
    } else {
        column
    };
    col()
        .key("meetings-setup")
        .grow(1.0)
        .shrink()
        .center()
        .pb(if compact {
            0.
        } else {
            METRICS.section_gap * 2.0
        })
        .child(content)
}

/// System audio where the OS asks for it, When a call starts, and Calendar
/// where calendars are read (with its reminder once connected).
fn rows(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> Vec<El> {
    let mut rows = Vec::new();
    if ui.platform.caps.permissions {
        rows.push(system_audio_row(ui, p));
    }
    rows.push(call_start_row(ui, p, layer));
    if ui.platform.caps.calendar {
        rows.extend(calendar_rows(ui, p));
    }
    rows
}

fn system_audio_row(ui: &Ui, p: Paint) -> El {
    let permitted = ui.platform.system_audio;
    let stale = !permitted && ui.platform.stale(PermissionKind::SystemAudio);
    // A grant made here animates to Allowed; one made before shows settled,
    // like Calendar's Connected.
    let control = if permitted && !ui.platform.asked(PermissionKind::SystemAudio) {
        allowed(p, "setup-system-audio-allowed", tr("Allowed"))
    } else {
        permission_control(
            p,
            "setup-system-audio-allow",
            ui.platform
                .control_for(PermissionKind::SystemAudio, permitted),
            ButtonKind::Secondary,
            move |ui: &mut Ui| {
                ui.ask(if stale {
                    PlatformRequest::Permission(PermissionAction::ResetAndPrompt(
                        PermissionKind::SystemAudio,
                    ))
                } else {
                    PlatformRequest::SystemAudio
                });
            },
        )
    };
    icon_row(
        p,
        "setup-system-audio",
        &icons::SPEAKER,
        tr("System audio"),
        Some(if permitted {
            tr("Captures the other participants' audio")
        } else {
            tr("Required to hear the other participants")
        }),
        control,
    )
}

/// The default answer for every call, the same one Settings › Calls edits.
fn call_start_row(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let current = MeetingPolicy::ALL
        .iter()
        .position(|policy| *policy == ui.settings.meetings.default_policy)
        .unwrap_or(0);
    let control = super::super::general::pick_select(
        ui,
        p,
        "setup-call-start",
        tr("When a call starts"),
        MeetingPolicy::ALL
            .iter()
            .map(|policy| tr(policy.label()))
            .collect(),
        current,
        |ui, index| {
            ui.update(|settings| {
                settings
                    .meetings
                    .set_default_policy(MeetingPolicy::ALL[index])
            });
        },
        layer,
    );
    icon_row(
        p,
        "setup-call-start",
        &super::super::icons::CALL,
        tr("When a call starts"),
        None,
        control,
    )
}

fn calendar_rows(ui: &Ui, p: Paint) -> Vec<El> {
    let view = &ui.platform.calendar;
    let calendar = &ui.settings.meetings.calendar;
    let connected = calendar.connected && view.access == CalendarAccess::FullAccess;
    let control = if connected {
        allowed(p, "setup-calendar-connected", tr("Connected"))
    } else if view.access.blocked() {
        row_button(
            p,
            "setup-calendar-privacy",
            tr("Open settings"),
            ButtonKind::Secondary,
            |ui: &mut Ui, _| {
                ui.ask(PlatformRequest::Calendar(
                    CalendarRequest::OpenPrivacySettings,
                ))
            },
        )
    } else {
        row_button(
            p,
            "setup-calendar-connect",
            if view.connecting {
                tr("Connecting…")
            } else {
                tr("Connect")
            },
            ButtonKind::Secondary,
            |ui: &mut Ui, _| {
                if !ui.platform.calendar.connecting {
                    ui.ask(PlatformRequest::Calendar(CalendarRequest::Connect));
                }
            },
        )
    };
    let mut rows = vec![icon_row(
        p,
        "setup-calendar",
        &icons::CALENDAR,
        tr("Calendar"),
        Some(tr("Names meetings and adds attendees")),
        control,
    )];
    if connected {
        rows.push(icon_toggle_row(
            p,
            "setup-calendar-remind",
            &icons::BELL,
            tr("Remind me before meetings"),
            tr("Shows a reminder with Record and Join buttons"),
            calendar.remind,
            |ui: &mut Ui| {
                let remind = !ui.settings.meetings.calendar.remind;
                ui.update(|settings| settings.meetings.calendar.remind = remind);
            },
        ));
    }
    rows
}

/// Where transcripts stay and for how long, under the action.
pub(super) fn kept_note(ui: &Ui, p: Paint) -> El {
    let mac = ui.platform.caps.os == super::super::platform::Os::Macos;
    let kept = ui
        .settings
        .meetings
        .retention
        .unwrap_or(MeetingRetention::DEFAULT);
    let copy = match (mac, kept) {
        (true, MeetingRetention::Forever) => tr("Meetings stay on this Mac.").to_owned(),
        (false, MeetingRetention::Forever) => tr("Meetings stay on this computer.").to_owned(),
        (true, kept) => tr_fill(
            "Transcripts stay on this Mac for {}, then move to the Trash.",
            tr(kept.label()),
        ),
        (false, kept) => tr_fill(
            "Transcripts stay on this computer for {}, then move to the Trash.",
            tr(kept.label()),
        ),
    };
    row()
        .key("where-kept")
        .gap(6.0)
        .center_y()
        .child(
            rune::icon(&rune_theme_opencode::icons::LOCK, 12.0)
                .color(p.k.c.icon_faint)
                .a11y_hidden(),
        )
        .child(text(copy).font(p.k.ty.small).color(p.faint()))
}

#[cfg(test)]
mod tests {
    use crate::rune_ui::accessibility_tests::runtime;
    use rune::accesskit::Action;

    #[test]
    fn cantrip_first_recording_has_one_start_and_one_pending_state() {
        let mut rt = runtime("cantrip-meetings-empty");
        assert!(rt.find("import-meeting").is_some());
        assert!(rt.accessibility_action("start-meeting", Action::Click, None));
        rt.settle_all();
        rt.frame(0.);
        assert!(rt.find("meeting-busy").is_some());
        assert!(rt.find("start-meeting").is_none());
        assert!(rt.find("import-meeting").is_none());
    }

    #[test]
    fn cantrip_active_signal_survives_review_and_ends_on_stop() {
        let mut rt = runtime("cantrip-meetings-live");
        assert!(rt.find("meeting-signal").is_some());
        assert!(rt.accessibility_action("meeting-preview-notes", Action::Click, None));
        rt.settle_all();
        rt.frame(0.);
        assert!(rt.find("summary-label").is_some());
        assert!(rt.find("meeting-signal").is_some());
        assert!(rt.accessibility_action("stop-meeting", Action::Click, None));
        rt.settle_all();
        rt.frame(0.);
        assert!(rt.find("meeting-signal").is_none());
        assert!(rt.find("meeting-busy").is_some());
    }
}

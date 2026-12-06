//! The recording HUD pill: compact, ~32 px tall, auto width, one calm surface
//! with a hairline border. Indicators are painted (not font glyphs) so they look
//! the same with every system font.

use super::theme::{self, Palette};
use super::widgets;
use cantrip_core::surface::{mm_ss, Hud, Tone};
use eframe::egui::{self, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};

pub const PILL_H: f32 = 44.0;
const PAD_L: f32 = 12.0;
const PAD_R: f32 = 15.0;
const ICON: f32 = 14.0;
const GAP: f32 = 8.0;
const METER_W: f32 = 23.0;

/// Text pieces of one HUD state.
struct Parts {
    /// Main text without any leading glyph (the icon is painted).
    main: String,
    /// Mono prefix (meeting timer).
    timer: Option<String>,
    /// How the text was produced (`Raw (cleanup skipped)`), beside the outcome.
    note: Option<&'static str>,
    claim: Option<&'static str>,
    meter: bool,
}

fn parts(hud: &Hud) -> Parts {
    let claim = hud.claim();
    match hud {
        Hud::LiveInput { model, .. } => Parts {
            main: format!("Listening · {model}"),
            timer: None,
            note: None,
            claim,
            meter: true,
        },
        Hud::Meeting { elapsed_secs } => Parts {
            main: "Meeting".into(),
            timer: Some(mm_ss(*elapsed_secs)),
            note: None,
            claim,
            meter: false,
        },
        _ => {
            let t = hud.text();
            let main = t.strip_prefix("✓ ").unwrap_or(&t).to_string();
            Parts {
                main,
                timer: None,
                note: hud.note(),
                claim,
                meter: matches!(hud, Hud::Listening | Hud::LiveInput { .. }),
            }
        }
    }
}

fn main_font() -> FontId {
    theme::sans(theme::BODY)
}

fn claim_font() -> FontId {
    theme::sans(theme::SMALL)
}

/// Logical size of the pill for `hud`.
pub fn pill_size(_ctx: &egui::Context, _hud: &Hud) -> Vec2 {
    Vec2::new(344., PILL_H)
}

/// Paint the pill for `hud` with its top-left at `origin`; returns its rect.
pub fn paint_pill(ui: &Ui, p: &Palette, origin: Pos2, hud: &Hud, level: f32) -> Rect {
    let size = pill_size(ui.ctx(), hud);
    let rect = Rect::from_min_size(origin, size);
    let painter = ui.painter();
    let alarm = matches!(hud, Hud::DeadMicAlarm { .. });
    let fill = if alarm { theme::ALARM } else { p.hud_fill };
    let text = if alarm {
        egui::Color32::WHITE
    } else {
        p.hud_text
    };
    painter.rect(
        rect,
        CornerRadius::same((PILL_H / 2.0) as u8),
        fill,
        Stroke::new(1.0, p.hud_border),
        StrokeKind::Inside,
    );
    let parts = parts(hud);
    let cy = rect.center().y;
    let icon_c = Pos2::new(rect.left() + PAD_L + ICON / 2.0, cy);
    match hud.tone() {
        Tone::Alarm => widgets::warning(
            ui,
            icon_c,
            ICON,
            if alarm { egui::Color32::WHITE } else { p.amber },
            fill,
        ),
        Tone::Recording => widgets::dot(ui, icon_c, 4.0, p.green),
        Tone::Working => widgets::spinner(ui, icon_c, 5.5, p.hud_muted),
        Tone::Confirmed => widgets::check(ui, icon_c, ICON, p.green),
        Tone::Attention => widgets::warning(ui, icon_c, ICON, p.amber, p.hud_fill),
        Tone::Neutral => {
            painter.circle_stroke(icon_c, 4.5, Stroke::new(1.5, p.hud_muted));
        }
    }
    let mut x = rect.left() + PAD_L + ICON + GAP;
    if let Some(t) = &parts.timer {
        let g = painter.layout_no_wrap(t.clone(), theme::mono(theme::BODY), text);
        let w = g.size().x;
        painter.galley(Pos2::new(x, cy - g.size().y / 2.0), g, text);
        x += w + 6.0;
    }
    let detail = match hud {
        Hud::LiveInput { partial_text, .. } => partial_text.clone().unwrap_or_default(),
        _ => [parts.note, parts.claim]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · "),
    };
    let width = (rect.right() - PAD_R - x - if parts.meter { METER_W + 10. } else { 0. }).max(1.);
    let line = |s: String, font: FontId, color, center: f32| {
        let mut job = egui::text::LayoutJob::simple_singleline(s, font, color);
        job.wrap.max_rows = 1;
        job.wrap.max_width = width;
        let galley = painter.layout_job(job);
        painter.galley(Pos2::new(x, center - galley.size().y / 2.), galley, color);
    };
    line(
        parts.main,
        main_font(),
        text,
        if detail.is_empty() { cy } else { cy - 7.5 },
    );
    if !detail.is_empty() {
        line(detail, claim_font(), p.hud_muted, cy + 8.)
    }
    if parts.meter {
        x = rect.right() - PAD_R - METER_W;
        let shape = match hud {
            Hud::LiveInput { waveform, .. } => waveform.map(|p| f32::from(p) / 255.0),
            _ => [0.45, 0.75, 1.0, 0.75, 0.45].map(|v| v * (level * 3.0).clamp(0.08, 1.0)),
        };
        for (i, k) in shape.iter().enumerate() {
            let h = 3.0 + 11.0 * k;
            let bx = x + i as f32 * 5.0;
            let r = Rect::from_min_max(
                Pos2::new(bx, cy - h / 2.0),
                Pos2::new(bx + 3.0, cy + h / 2.0),
            );
            painter.rect_filled(r, CornerRadius::same(1), p.hud_muted);
        }
    }
    if hud.tone() == Tone::Working {
        let start = rect.right() - 48.;
        let range = 29.;
        let phase = if theme::reduced_motion() {
            0.5
        } else {
            ui.input(|i| i.time.fract()) as f32
        };
        painter.hline(start..=start + range, cy, Stroke::new(1., p.hud_border));
        let center = start + 4. + phase * (range - 8.);
        painter.hline(
            (center - 4.)..=(center + 4.),
            cy,
            Stroke::new(2., p.hud_muted),
        );
    }
    rect
}

/// Accessible description of the HUD (full text + note + claim).
pub fn describe(hud: &Hud) -> String {
    let mut s = hud.text();
    for extra in [hud.note(), hud.claim()].into_iter().flatten() {
        s.push_str(". ");
        s.push_str(extra);
    }
    s
}

//! The recording HUD pill: compact, ~32 px tall, auto width, one calm surface
//! with a hairline border. Indicators are painted (not font glyphs) so they look
//! the same with every system font. A dismissible pill (a failure, a notice:
//! [`Hud::is_dismissible`]) carries a painted `×` close button on its right
//! edge where the surface can take clicks.

use super::theme::{self, Palette};
use super::widgets;
use cantrip_core::surface::{mm_ss, Hud, Tone};
use eframe::egui::{self, Align2, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};

pub const PILL_H: f32 = 32.0;
const PAD_L: f32 = 12.0;
const PAD_R: f32 = 15.0;
const ICON: f32 = 14.0;
const GAP: f32 = 8.0;
const METER_W: f32 = 23.0;
/// The `×` button: gap, hairline, gap, a CLOSE_D circle, right pad.
const CLOSE_D: f32 = 18.0;
const CLOSE_PAD_R: f32 = 7.0;
const CLOSE_EXTRA: f32 = 10.0 + 1.0 + 8.0 + CLOSE_D + CLOSE_PAD_R - PAD_R;

/// How the `×` close button shows: absent, or present (hovered or not).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Close {
    None,
    Shown { hovered: bool },
}

impl Close {
    /// The button for `hud` on a surface that can (`clickable`) take clicks.
    pub fn for_hud(hud: &Hud, clickable: bool) -> Close {
        if clickable && hud.is_dismissible() {
            Close::Shown { hovered: false }
        } else {
            Close::None
        }
    }
}

/// Hit area of the `×` button of a pill drawn at `pill` (its right end).
pub fn close_rect(pill: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(pill.right() - CLOSE_PAD_R - CLOSE_D - 6.0, pill.top()),
        pill.right_bottom(),
    )
}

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

/// Logical size of the pill for `hud`, with room for the `×` when `close`.
pub fn pill_size(ctx: &egui::Context, hud: &Hud, close: Close) -> Vec2 {
    let p = fitted_parts(ctx, hud, close, MAX_PILL_W);
    measure(ctx, &p, close)
}

/// Widest pill, logical px; longer text ends in `…` so the `×` always fits.
pub const MAX_PILL_W: f32 = 520.0;

/// The pill's parts with the main text shortened (ending in `…`) until the
/// whole pill, `×` included, fits in `max_w`.
fn fitted_parts(ctx: &egui::Context, hud: &Hud, close: Close, max_w: f32) -> Parts {
    let mut p = parts(hud);
    let full: Vec<char> = p.main.chars().collect();
    let mut keep = full.len();
    while keep > 1 && measure(ctx, &p, close).x > max_w {
        keep -= 1;
        p.main = full[..keep]
            .iter()
            .collect::<String>()
            .trim_end()
            .to_string()
            + "…";
    }
    p
}

fn measure(ctx: &egui::Context, p: &Parts, close: Close) -> Vec2 {
    let w = ctx.fonts_mut(|f| {
        let mut w = PAD_L + ICON + GAP;
        if let Some(t) = &p.timer {
            w += f
                .layout_no_wrap(t.clone(), theme::mono(theme::BODY), egui::Color32::WHITE)
                .size()
                .x
                + 6.0;
        }
        w += f
            .layout_no_wrap(p.main.clone(), main_font(), egui::Color32::WHITE)
            .size()
            .x;
        if p.meter {
            w += 10.0 + METER_W;
        }
        if let Some(n) = p.note {
            w += 10.0
                + 1.0
                + 10.0
                + f.layout_no_wrap(n.to_string(), main_font(), egui::Color32::WHITE)
                    .size()
                    .x;
        }
        if let Some(c) = p.claim {
            w += 10.0
                + 1.0
                + 10.0
                + f.layout_no_wrap(c.to_string(), claim_font(), egui::Color32::WHITE)
                    .size()
                    .x;
        }
        w + PAD_R
            + if close == Close::None {
                0.0
            } else {
                CLOSE_EXTRA
            }
    });
    Vec2::new(w.ceil(), PILL_H)
}

/// Paint the pill for `hud` with its top-left at `origin`; returns its rect.
pub fn paint_pill(ui: &Ui, p: &Palette, origin: Pos2, hud: &Hud, level: f32, close: Close) -> Rect {
    paint_pill_within(ui, p, origin, hud, level, close, MAX_PILL_W)
}

/// [`paint_pill`] inside `max_w` (the HUD window's actual width): the text
/// truncates, the `×` never clips.
pub fn paint_pill_within(
    ui: &Ui,
    p: &Palette,
    origin: Pos2,
    hud: &Hud,
    level: f32,
    close: Close,
    max_w: f32,
) -> Rect {
    let parts = fitted_parts(ui.ctx(), hud, close, max_w.min(MAX_PILL_W));
    let size = measure(ui.ctx(), &parts, close);
    let rect = Rect::from_min_size(origin, size);
    let painter = ui.painter();
    let alarm = hud.tone() == Tone::Alarm;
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
    let cy = rect.center().y;
    let icon_c = Pos2::new(rect.left() + PAD_L + ICON / 2.0, cy);
    match hud.tone() {
        Tone::Alarm => widgets::warning(ui, icon_c, ICON, egui::Color32::WHITE, fill),
        Tone::Recording => widgets::dot(ui, icon_c, 5.0, p.red),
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
    let g = painter.layout_no_wrap(parts.main.clone(), main_font(), text);
    let w = g.size().x;
    painter.galley(Pos2::new(x, cy - g.size().y / 2.0), g, text);
    x += w;
    if parts.meter {
        x += 10.0;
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
        x += METER_W;
    }
    if let Some(n) = parts.note {
        x += 10.0;
        painter.vline(x, (cy - 8.0)..=(cy + 8.0), Stroke::new(1.0, p.hud_border));
        x += 11.0;
        let g = painter.layout_no_wrap(n.to_string(), main_font(), text);
        let w = g.size().x;
        painter.galley(Pos2::new(x, cy - g.size().y / 2.0), g, text);
        x += w;
    }
    if let Some(c) = parts.claim {
        x += 10.0;
        painter.vline(x, (cy - 8.0)..=(cy + 8.0), Stroke::new(1.0, p.hud_border));
        x += 11.0;
        painter.text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            c,
            claim_font(),
            p.hud_muted,
        );
    }
    if let Close::Shown { hovered } = close {
        let c = Pos2::new(rect.right() - CLOSE_PAD_R - CLOSE_D / 2.0, cy);
        let sep = c.x - CLOSE_D / 2.0 - 8.0;
        let line = if alarm {
            egui::Color32::from_white_alpha(110)
        } else {
            p.hud_border
        };
        painter.vline(sep, (cy - 8.0)..=(cy + 8.0), Stroke::new(1.0, line));
        let ring = if hovered {
            text.gamma_multiply(0.28)
        } else {
            text.gamma_multiply(0.12)
        };
        painter.circle_filled(c, CLOSE_D / 2.0, ring);
        let r = 3.6;
        let stroke = Stroke::new(1.6, text);
        painter.line_segment([c + Vec2::new(-r, -r), c + Vec2::new(r, r)], stroke);
        painter.line_segment([c + Vec2::new(-r, r), c + Vec2::new(r, -r)], stroke);
    }
    rect
}

/// Accessible name of the `×` button.
pub const CLOSE_LABEL: &str = "Dismiss";

/// Accessible description of the HUD (full text + note + claim).
pub fn describe(hud: &Hud) -> String {
    let mut s = hud.text();
    for extra in [hud.note(), hud.claim()].into_iter().flatten() {
        s.push_str(". ");
        s.push_str(extra);
    }
    s
}

#[cfg(test)]
mod fit_tests {
    use super::*;

    #[test]
    fn close_button_always_fits_and_text_truncates_with_ellipsis() {
        let hud = Hud::LoudError {
            reason: "HUD check ".repeat(30),
            take_id: String::new(),
        };
        let close = Close::Shown { hovered: false };
        let mut r = super::super::raster::PillRaster::new(None, None);
        let p = theme::palette(true);
        for max_w in [MAX_PILL_W, 278.0, 200.0] {
            let mut checked = false;
            r.render_surface(&p, 1, Vec2::new(800.0, 64.0), |ui| {
                let rect = paint_pill_within(ui, &p, Pos2::ZERO, &hud, 0.0, close, max_w);
                assert!(rect.width() <= max_w, "{} > {max_w}", rect.width());
                assert!(close_rect(rect).right() <= rect.right());
                assert!(fitted_parts(ui.ctx(), &hud, close, max_w)
                    .main
                    .ends_with('…'));
                assert!(pill_size(ui.ctx(), &hud, close).x <= MAX_PILL_W);
                checked = true;
                rect.size()
            });
            assert!(checked);
        }
    }
}

use super::{Picker, Spot};
use crate::desktop::i18n::tr;
use rune::{Cx, El, Icon, PointerButton, ScreenEdge, Transition, col, el, icon, text};
use std::f32::consts::{FRAC_PI_3, FRAC_PI_6, PI};

const INNER: f32 = 36.;
const OUTER: f32 = 128.;
const BUMP: f32 = 8.;
const LABEL: f32 = 86.;
const KEYS: [&str; 3] = ["R", "C", "E"];

// One annular sector, centred on the downward vertical, with a 2.8° gutter.
// The transparent square lets all three masks turn about the same pivot.
macro_rules! sector {
    ($name:literal, $paint:literal) => {
        Icon { name:$name, view:256., body:concat!(
            r#"<path d="M110.77 159.61 L66.73 240.39 A128 128 0 0 0 189.27 240.39 L145.23 159.61 A36 36 0 0 1 110.77 159.61 Z" "#,
            $paint, "/>") }
    }
}
static FILL: Icon = sector!("cleanup-sector", r#"fill="currentColor""#);
static LINE: Icon = sector!(
    "cleanup-edge",
    r#"fill="none" stroke="currentColor" stroke-width="1.5""#
);

#[derive(Clone, Copy)]
struct Fan {
    x: f32,
    y: f32,
    direction: f32,
}

impl Fan {
    fn at(spot: Spot, (w, h): (f32, f32)) -> Self {
        let (x, y, down) = match spot {
            Spot::Edge(ScreenEdge::Bottom, margin) => (w / 2., h - margin + 8., false),
            Spot::Edge(_, margin) => (w / 2., margin - 8., true),
            Spot::Global { x, y, below } => (x, y, below),
        };
        let clearance = OUTER + BUMP + 2.;
        let down = if down {
            y + clearance <= h
        } else {
            y < clearance
        };
        Self {
            x: x.clamp(clearance.min(w / 2.), (w - clearance).max(w / 2.)),
            y,
            direction: if down { 1. } else { -1. },
        }
    }

    fn hit(self, x: f32, y: f32) -> Option<usize> {
        let dx = x - self.x;
        let dy = (y - self.y) * self.direction;
        let distance = dx.hypot(dy);
        if dy < 0. || !(INNER..=OUTER + BUMP).contains(&distance) {
            return None;
        }
        let angle = dx.atan2(dy);
        Some(if angle < -FRAC_PI_6 {
            0
        } else if angle > FRAC_PI_6 {
            2
        } else {
            1
        })
    }
}

pub(super) fn panel(p: &Picker, cx: &mut Cx<Picker>) -> El {
    let root = el().key("cleanup").w_full().h_full();
    let Some(spot) = p.spot.filter(|_| p.take.is_some()) else {
        return root;
    };
    let fan = Fan::at(spot, cx.window_size());
    let dark = crate::app_settings::indicator_dark(super::super::system_dark(cx.system_dark()));
    let kit = crate::rune_ui::cantrip_theme::kit(dark);
    let c = &kit.c;
    let inks = crate::rune_ui::cantrip_theme::cleanup_inks(dark);
    let labels = [tr("Raw"), tr("Clean"), tr("Elevated")];
    let mut wheel = el()
        .key("fan")
        .role("radiogroup")
        .label(tr("Cleanup"))
        .absolute(fan.x - OUTER, fan.y - OUTER)
        .size(2. * OUTER, 2. * OUTER)
        .transition(Transition::scale(0.78).combined(Transition::opacity()));
    for i in 0..3 {
        let angle = (i as f32 - 1.) * FRAC_PI_3;
        let hot = p.highlight == Some(i);
        let active = p.selected == i;
        let accent = inks[i][0];
        let edge = if hot || active {
            accent
        } else {
            c.border_strong
        };
        let fill = c.layer_01.mix(
            accent,
            if hot {
                0.23
            } else if active {
                0.11
            } else {
                0.
            },
        );
        let rotation = if fan.direction > 0. {
            -angle
        } else {
            PI + angle
        };
        let scale = 1.
            + if hot {
                BUMP
            } else if active {
                3.
            } else {
                0.
            } / OUTER;
        let mask = |shape: &'static Icon| {
            icon(shape, 2. * OUTER)
                .absolute(0., 0.)
                .rotate(rotation)
                .scale(scale)
        };
        wheel = wheel
            .child(
                mask(&FILL)
                    .key(format!("sector-{i}"))
                    .color(fill)
                    .opacity(0.98),
            )
            .child(mask(&LINE).key(format!("edge-{i}")).color(edge));
        // Keep the grains clear of the label and shortcut.
        for j in 0..if hot {
            16
        } else if active {
            10
        } else {
            5
        } {
            let a = angle + 0.78 * (((17 * j + 3 * i) % 23) as f32 / 23. - 0.5);
            let r = if j % 3 == 0 { 43. } else { 108. } + ((j * 7 + i) % 15) as f32;
            let size = if j % 4 == 0 { 3. } else { 2. };
            wheel = wheel.child(
                el().key(format!("grain-{i}-{j}"))
                    .absolute(
                        OUTER + r * a.sin() - size / 2.,
                        OUTER + fan.direction * r * a.cos() - size / 2.,
                    )
                    .size(size, size)
                    .radius(size / 2.)
                    .fill(inks[i][j % 3])
                    .opacity(if hot {
                        0.72
                    } else if active {
                        0.53
                    } else {
                        0.28
                    }),
            );
        }
        let x = OUTER + LABEL * angle.sin();
        let y = OUTER + fan.direction * LABEL * angle.cos();
        let hint = if active {
            format!("[{}]  ✓", KEYS[i])
        } else {
            format!("[{}]", KEYS[i])
        };
        wheel = wheel.child(
            col()
                .key(KEYS[i])
                .role("radio")
                .checked(active)
                .label(labels[i])
                .absolute(x - 39., y - 18.)
                .size(78., 36.)
                .center()
                .cursor(rune::Cursor::Pointer)
                .on_press(move |p: &mut Picker| p.finish(Some(i)))
                .child(text(labels[i]).font(kit.ty.ui_medium).color(c.text_strong))
                .child(text(hint).font(kit.ty.small).color(if active || hot {
                    accent
                } else {
                    c.text_muted
                })),
        );
    }
    let hub = el()
        .absolute(OUTER - 6., OUTER - 6.)
        .size(12., 12.)
        .radius(6.)
        .fill(c.bg_base)
        .border(1.5, inks[p.highlight.unwrap_or(p.selected)][0]);
    root.on_any_press(move |p: &mut Picker, button, e, _| {
        let choice = fan
            .hit(e.x, e.y)
            .filter(|_| button == PointerButton::Primary);
        p.finish(choice);
    })
    .on_pointer_move_local(move |p: &mut Picker, e, tx| {
        let hover = fan.hit(e.x, e.y);
        if hover != p.highlight {
            p.highlight = hover;
            tx.animated();
        }
    })
    .child(wheel.child(hub))
}

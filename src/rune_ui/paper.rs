//! Cantrip's title bar and shared page geometry.
use super::*;
use rune::{Curve, Effect, Transition};

/// Custom controls use the kit's press timing and a slight compression.
pub(super) fn action() -> El {
    let (down, up) = cantrip_theme::press_motion();
    row().press_scale(0.985).press_motion(down, up)
}

pub(super) fn hover(root: El, motion: bool) -> El {
    if motion {
        root.hover_motion_within(
            Curve::tween(0.12, cantrip_theme::OUT),
            Curve::tween(0.16, cantrip_theme::OUT),
        )
    } else {
        root.hover_motion_within(Anim::INSTANT, Anim::INSTANT)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Sheet {
    pub inset: f32,
    pub width: u32,
    pub height: u32,
    pub compact: bool,
    pub motion: bool,
}

impl Sheet {
    pub(super) fn new((w, h): (f32, f32), motion: bool) -> Self {
        let inset = (w * 0.05).max((w - 1024.0) * 0.5).round();
        Self {
            inset,
            motion,
            width: (w - 2.0 * inset).round().clamp(1.0, 1024.0) as u32,
            height: (h * if h < 650. { 0.20 } else { 0.24 })
                .round()
                .clamp(112., 232.) as u32,
            compact: h < 650.0,
        }
    }
}

pub(super) fn rule(p: Paint, key: &str) -> El {
    el().key(key).h(1.0).fill(p.k.c.border_base).a11y_hidden()
}

fn navigation(ui: &Ui, p: Paint, sheet: Sheet) -> El {
    let c = &p.k.c;
    let narrow = sheet.width < 520;
    let bar_height = if sheet.compact || narrow { 52. } else { 64. };
    let mut nav = lists::source_list(row().key("nav").gap(8.0));
    for pane in labs::main_panes(ui) {
        let on = ui.pane == pane && !ui.labs_open;
        let mut item = action()
            .key(pane.key())
            .role("listitem")
            .label(pane.title())
            .center_y()
            .h(bar_height)
            .px(if narrow { 8. } else { 12. })
            .radius(p.k.radius.sm)
            .focus_ring(2.0, 0.0, c.border_focus)
            .hover_group()
            .press_brightness(0.88)
            .on_press_tx(move |ui: &mut Ui, tx| ui.select_pane(pane, tx))
            // The tab is a full-height hit target. Keep the visible highlight
            // close to the label and clear of the titlebar and underline.
            .child(
                el().key("highlight")
                    .pin(Some(0.), Some(10.), Some(0.), Some(10.))
                    .radius(999.)
                    .fill(c.hover)
                    .group_opacity(0., 1.)
                    .a11y_hidden(),
            )
            .child(
                text(pane.title())
                    .key("label")
                    .font(rune::TextStyle::new(15., 500.).lh(20.))
                    .color(if on { p.text() } else { p.muted() })
                    .a11y_hidden(),
            );
        if on {
            item = item.child(
                el().key("underline")
                    .pin(Some(12.), None, Some(12.), Some(0.))
                    .h(2.)
                    .fill(c.bg_accent)
                    .a11y_hidden(),
            );
        }
        nav = nav.child(lists::source_item(item, on));
    }
    // Keep the first interactive row below the Mac's 42 pt titlebar band.
    let clearance = if ui.platform.caps.os == platform::Os::Macos {
        48.
    } else {
        32.
    };
    sidebar::title_bar(col())
        .key("paper-navigation")
        .role("navigation")
        .px(sheet.inset)
        .pt(clearance)
        .child(
            row()
                .key("bar")
                .h(bar_height)
                .center_y()
                .child(cantrip_theme::mark(36., p.k.dark).mr(10.))
                .children((!narrow).then(|| {
                    text("Cantrip")
                        .key("wordmark")
                        .font(cantrip_theme::WORDMARK)
                        .color(p.text())
                        .grow(1.)
                }))
                .child(nav),
        )
        .child(rule(p, "masthead-rule"))
}

pub(super) fn window(
    ui: &Ui,
    p: Paint,
    sheet: Sheet,
    body: El,
    actions: Vec<El>,
    setup: bool,
) -> El {
    let paper = ui.cantrip_shell();
    let mut panel = if paper {
        // General already insets its scrolling contents. Keep the masthead,
        // pane rules and scroll viewport on the same grid on every other page.
        let inset = if ui.pane == Pane::General && !ui.labs_open {
            0.
        } else {
            sheet.inset
        };
        // Replace the old pane immediately. Only the incoming page fades,
        // so long lists stay usable and individual controls don't replay.
        let page = if ui.labs_open { "labs" } else { ui.pane.key() };
        let panel = col()
            .key(format!("page-{page}"))
            .role("main")
            .grow(1.0)
            .shrink()
            .mx(inset);
        if sheet.motion {
            panel
                .transition(Transition {
                    insertion: Effect::opacity(0.62),
                    ..Transition::opacity()
                })
                .transition_motion(Curve::tween(0.22, cantrip_theme::OUT), Anim::INSTANT)
                .enter_in_instant()
        } else {
            panel.transition(Transition::none())
        }
    } else {
        col()
            .key("panel")
            .role("main")
            .grow(1.0)
            .shrink()
            .mt(8.0)
            .mr(8.0)
            .mb(8.0)
            .radius(p.k.radius.lg)
            .fill(p.k.c.bg_base)
            .border(p.hair, p.k.c.border_weak)
            // Children sit inside the border, so their fills never paint over it.
            .padding(p.hair)
            .clip_soft(0.0)
    };
    if !setup && (!paper || ui.pane != Pane::General || ui.labs_open) {
        panel = panel
            .child(pane_header(
                p,
                if ui.labs_open {
                    tr("Labs")
                } else {
                    ui.pane.title()
                },
                // A pane's views switch beside its title, in every pane.
                if ui.labs_open {
                    Some(labs::tabs(ui, p))
                } else {
                    match ui.pane {
                        Pane::Meetings => meetings::view_switch(ui, p),
                        #[cfg(hex_capture)]
                        Pane::Annotate => scrawl::view_switch(ui, p),
                        _ => None,
                    }
                },
                actions,
            ))
            .child(pane_header_rule(p));
    }
    // With no header, the setup screen's empty top still moves the window.
    let body = if setup {
        sidebar::title_bar(body)
    } else {
        body
    };
    let panel = panel.child(body);
    // The OS window is the accessibility tree's root; this box adds nothing
    // to it.
    if paper {
        col()
            .key("window")
            .role("none")
            .fill(p.k.c.bg_base)
            .child(navigation(ui, p, sheet))
            .child(panel)
    } else {
        row()
            .key("window")
            .role("none")
            .fill(p.k.c.bg_deep)
            .hover_motion_within(Anim::INSTANT, Anim::INSTANT)
            .child(sidebar(ui, p))
            .child(panel)
    }
}

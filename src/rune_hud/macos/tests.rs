use std::time::{Duration, Instant};

use super::hud_placement::{Island, Layout, Placed};
use super::{HudEvent, WINDOW, wisp_contains};
use crate::dictation::DictationFlavour;
use crate::rune_hud::{hover_lock::rect_contains, pointer_over_hud, tests::hud};

/// A panel on a display to the left of the primary screen, centred at (-500, 300).
fn panel(layout: Layout) -> Placed {
    Placed {
        top_left: (
            -500.0 - f64::from(WINDOW.0) / 2.0,
            300.0 + f64::from(WINDOW.1) / 2.0,
        ),
        layout,
        over_menu_bar: false,
    }
}

#[test]
fn wisp_sensor_covers_both_readout_edges_but_skips_transparent_margins() {
    let placed = panel(Layout::default());
    let inside = |x: f64, y: f64| wisp_contains(placed, 1.0, (-500.0 + x, 300.0 - y));
    for x in [-112.0, 112.0] {
        for y in -4..=31 {
            assert!(inside(x, f64::from(y)), "gap at ({x}, {y})");
        }
        assert!(!inside(x, -22.0));
        assert!(!inside(x, 32.0));
    }
    for y in -26..=26 {
        assert!(inside(0.0, f64::from(y)), "gap at {y}");
    }
    assert!(inside(-68.0, 25.0));
    assert!(inside(78.0, 25.0));
    assert!(inside(-143.0, 0.0));
    assert!(inside(143.0, 0.0));
    assert!(!inside(146.0, 0.0));
    assert!(!inside(0.0, -35.0));
    assert!(!inside(0.0, 35.0));
}

#[test]
fn wisp_sensor_follows_a_scaled_left_anchor_and_skips_notch_glyphs() {
    let layout = Layout {
        center: [-128.0, -40.0],
        anchor_left: true,
        fit: 0.5,
        island: None,
    };
    let placed = panel(layout);
    // Left edge -628, half-width 72, centre -556. Animation scales about it.
    let inside = |x, y| wisp_contains(placed, 0.5, (x, y));
    assert!(inside(-556.0, 340.0));
    assert!(inside(-528.0, 341.0));
    assert!(inside(-584.0, 334.75), "scaled caption");
    assert!(!inside(-584.0, 332.0));
    assert!(!inside(-518.0, 341.0));
    assert!(inside(-556.0, 334.0));
    assert!(!inside(-556.0, 328.0));
    let ears = panel(Layout {
        island: Some(Island {
            ears: true,
            ..Island::default()
        }),
        ..layout
    });
    assert!(!wisp_contains(ears, 0.5, (-556.0, 340.0)));
}

#[test]
fn wisp_hover_reveals_the_clock_while_keeping_the_recording_click_through() {
    for holding in [true, false] {
        let mut hud = hud(true);
        hud.set_placed(panel(Layout::default()));
        let start = Instant::now();
        hud.model.handle(HudEvent::Started, start, true);
        hud.model.handle(HudEvent::Holding(holding), start, true);
        if !holding {
            hud.model.handle(
                HudEvent::ListeningOutput(DictationFlavour::Clean),
                start,
                true,
            );
        }
        for frame in 1..=10 {
            hud.model
                .step(start + Duration::from_millis(frame * 16), 0.016, true);
        }
        let now = start + Duration::from_secs(60);
        let quiet = hud.model.step(now, 0.016, true);
        assert_eq!(quiet.caption_alpha, 0.0);
        hud.drawn = Some(quiet);
        let spark = Some((-500.0, 304.0));
        let caption = Some((-388.0, 279.0));
        assert!(hud.sync_pointer_hover(spark));
        assert_eq!(hud.model.step(now, 0.016, true).caption_alpha, 1.0);
        assert!(!hud.sync_pointer_hover(caption), "already revealed");
        assert_eq!(hud.hover.input_mode, rune::OverlayInput::None);
        assert!(!hud.hover.hovered);
        assert!(!pointer_over_hud());
        assert_eq!(hud.model.is_holding(), holding);
        assert!(hud.sync_pointer_hover(Some((-500.0, 344.0))));
        assert_eq!(hud.model.step(now, 0.016, true).caption_alpha, 0.0);
        hud.model
            .handle(HudEvent::Submitted { job_id: 1 }, now, true);
        assert!(!hud.sync_pointer_hover(spark), "the take has ended");
    }
}

#[test]
fn only_the_visible_hands_free_mode_is_a_menu_target() {
    let mut hud = hud(true);
    let placed = panel(Layout::default());
    hud.set_placed(placed);
    let start = Instant::now();
    hud.model.handle(HudEvent::Started, start, true);
    hud.model.handle(HudEvent::Holding(false), start, true);
    hud.model.handle(
        HudEvent::ListeningOutput(DictationFlavour::Clean),
        start,
        true,
    );
    let active = start + Duration::from_millis(160);
    for frame in 1..=10 {
        hud.drawn = Some(
            hud.model
                .step(start + Duration::from_millis(frame * 16), 0.016, true),
        );
    }
    let button = hud.mode_button().unwrap();
    let (cx, cy) = (WINDOW.0 * 0.5, WINDOW.1 * 0.5);
    assert_eq!(button, [cx - 144.0, cy + 11.0, 64.0, 20.0]);
    assert!(rect_contains(button, cx - 112.0, cy + 21.0));
    assert!(rect_contains(button, cx - 85.0, cy + 23.0), "chevron");
    assert!(!rect_contains(button, cx - 112.0, cy), "wave");
    assert!(!rect_contains(button, cx + 112.0, cy + 21.0), "clock");
    assert!(hud.sync_pointer_hover(Some((-500.0, 300.0))));
    for y in 0..=21 {
        assert!(!hud.sync_pointer_hover(Some((-612.0, 300.0 - f64::from(y)))));
    }
    assert_eq!(hud.hover.input_mode, rune::OverlayInput::Regions);
    assert!(!pointer_over_hud(), "no Glass control");
    assert!(hud.sync_pointer_hover(None));
    assert_eq!(hud.hover.input_mode, rune::OverlayInput::None);
    hud.drawn.as_mut().unwrap().caption_alpha = 0.;
    assert!(hud.mode_button().is_none());
    let silent = active + Duration::from_secs(3);
    hud.drawn = Some(hud.model.step(silent, 0.016, true));
    assert!(hud.mode_button().is_none());
    hud.model
        .handle(HudEvent::Submitted { job_id: 1 }, silent, true);
    assert!(hud.mode_button().is_none());
}

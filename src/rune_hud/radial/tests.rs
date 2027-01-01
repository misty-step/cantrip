use super::*;
use crate::rune_ui::offscreen;
use rune::{Env, Runtime, ScreenEdge};

fn fixture(edge: ScreenEdge, dark: bool) -> (Runtime<Picker>, Take) {
    #[cfg(target_os = "macos")]
    let take = Take::Recording {
        id: crate::audio::CaptureInstant::ZERO,
        output: DictationFlavour::Clean,
        allow_audio: false,
    };
    #[cfg(not(target_os = "macos"))]
    let take = Take::new(DictationFlavour::Clean).unwrap();
    let mut rt = offscreen::runtime(
        Picker {
            #[cfg(not(target_os = "macos"))]
            hud: None,
            #[cfg(not(target_os = "macos"))]
            take: Some(take.clone()),
            #[cfg(target_os = "macos")]
            take: Some(take),
            spot: Some(Spot::Edge(edge, 48.)),
            selected: 1,
            highlight: None,
            focused: false,
        },
        view::panel,
        (320., 200.),
        Env {
            system_dark: dark,
            scale: 2.,
        },
        offscreen::overlay_text(),
    );
    rt.on_key = Some(key);
    rt.settle_all();
    rt.frame(0.);
    (rt, take)
}

#[cfg(not(target_os = "macos"))]
#[test]
fn wedges_choose_the_current_take_only() {
    for edge in [ScreenEdge::Top, ScreenEdge::Bottom] {
        for (i, (x, y)) in [(86., 83.), (160., 126.), (234., 83.)]
            .into_iter()
            .enumerate()
        {
            let (mut rt, take) = fixture(edge, true);
            let y = if edge == ScreenEdge::Top { y } else { 200. - y };
            rt.pointer_move(x, y);
            rt.frame(0.016);
            assert_eq!(rt.state.highlight, Some(i));
            assert_eq!(take.mode(), DictationFlavour::Clean);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.016);
            assert!(rt.state.take.is_none());
            assert_eq!(take.mode(), MODES[i]);
            assert_eq!(
                Take::new(DictationFlavour::Normal).unwrap().mode(),
                DictationFlavour::Normal
            );
        }
    }
    assert!(Take::new(DictationFlavour::Audio).is_none());
}

#[cfg(not(target_os = "macos"))]
#[test]
fn escape_pivot_outside_and_second_click_keep_the_take() {
    for click in [
        None,
        Some((160., 40.)),
        Some((24., 187.)),
        Some((160., 10.)),
    ] {
        let (mut rt, take) = fixture(ScreenEdge::Top, false);
        rt.key(Key::Right.into());
        rt.frame(0.016);
        assert_eq!(rt.state.highlight, Some(2));
        if let Some((x, y)) = click {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.016);
        } else {
            rt.key(Key::Escape.into());
            rt.frame(0.016);
        }
        assert!(rt.state.take.is_none());
        assert_eq!(take.mode(), DictationFlavour::Clean);
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn keyboard_choices_are_local_and_arrows_wrap() {
    for (sequence, expected) in [
        (vec![Key::Left, Key::Left, Key::Enter], 2),
        (vec![Key::Down, Key::Right, Key::Enter], 0),
        (vec![Key::Text("r".into())], 0),
        (vec![Key::Text("C".into())], 1),
        (vec![Key::Text("e".into())], 2),
    ] {
        let (mut rt, take) = fixture(ScreenEdge::Top, false);
        for k in sequence {
            rt.key(k.into());
            rt.frame(0.016);
        }
        assert!(rt.state.take.is_none());
        assert_eq!(take.mode(), MODES[expected]);
        rt.key(Key::Text("r".into()).into());
        rt.frame(0.016);
        assert_eq!(take.mode(), MODES[expected]);
    }
}

#[test]
fn radial_goldens() {
    use rune::render::Gpu;
    let Ok(gpu) = Gpu::try_new(Gpu::instance(), None) else {
        assert!(std::env::var_os("HEX_REQUIRE_GPU").is_none());
        return;
    };
    for (theme, dark) in [("dark", true), ("light", false)] {
        let (mut rt, _) = fixture(ScreenEdge::Top, dark);
        let pixels = offscreen::draw(&gpu, &mut rt, 640, 400);
        // Metal renders the label glyphs differently from the Linux reference.
        // Keep the same pixel tolerance for both renderers.
        let name = if cfg!(target_os = "macos") {
            format!("cleanup-radial-macos-{theme}")
        } else {
            format!("cleanup-radial-{theme}")
        };
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("tests/golden/rune-{name}.png"));
        offscreen::compare_golden(&name, &path, 640, 400, &pixels).unwrap();
    }
}

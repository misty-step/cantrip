//! Manaburn tokens for Rune, with Cantrip’s stippled voice currents.

use std::sync::OnceLock;

use rune::color::srgb_decode;
use rune::{Color, Curve, Easing, El, Pixels, Spring, SurfaceFit, el};
use rune_kit::{Kit, Radius};

fn srgb(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color {
        r: srgb_decode(f32::from(r) / 255.0),
        g: srgb_decode(f32::from(g) / 255.0),
        b: srgb_decode(f32::from(b) / 255.0),
        a,
    }
}

/// Body, current and glints in display sRGB. Rows follow ListeningOutput
/// weight order (Audio, Raw, Clean, Elevated). Deepen the inks on paper.
type Palette = [[u8; 3]; 3];

fn listening_inks(dark: bool) -> [Palette; 4] {
    if dark {
        [
            [[194, 139, 202], [155, 141, 224], [249, 218, 237]],
            [[169, 159, 146], [225, 186, 121], [255, 247, 229]],
            [[91, 135, 243], [122, 205, 235], [224, 238, 251]],
            [[243, 107, 73], [250, 177, 80], [255, 237, 199]],
        ]
    } else {
        [
            [[104, 49, 111], [112, 90, 177], [210, 144, 182]],
            [[62, 56, 51], [172, 119, 48], [206, 192, 164]],
            [[33, 63, 163], [44, 137, 182], [163, 187, 211]],
            [[177, 51, 26], [213, 116, 22], [237, 187, 126]],
        ]
    }
}

pub(crate) fn cleanup_inks(dark: bool) -> [[Color; 3]; 3] {
    let [_, raw, clean, elevated] = listening_inks(dark);
    [raw, clean, elevated].map(|palette| palette.map(|[r, g, b]| srgb(r, g, b, 1.)))
}

/// Blend like pigments together so each grain keeps its role through
/// interrupted switches. Zero alpha preserves the signature artwork.
pub(crate) fn listening_palette(dark: bool, weights: [f32; 4]) -> [[f32; 4]; 3] {
    let mut palette = [[0.; 4]; 3];
    for (inks, weight) in listening_inks(dark).into_iter().zip(weights) {
        for (color, rgb) in palette.iter_mut().zip(inks) {
            for (channel, pigment) in color.iter_mut().zip(rgb) {
                *channel += weight * f32::from(pigment) / 255.;
            }
            color[3] += weight;
        }
    }
    palette
}

/// Work ink changes at release, ahead of the filaments settling into
/// their new paths. Never inherit a blue microphone just because it was
/// listening in Clean. The final glint starts on the last working palette.
pub(crate) fn signal_palette(
    dark: bool,
    frame: &crate::dictation::indicator::DotFrame,
) -> [[f32; 4]; 3] {
    use crate::dictation::indicator::Work;
    let [mint, orchid, amber]: [Palette; 3] = if dark {
        [
            [[25, 217, 153], [84, 252, 206], [190, 255, 229]],
            [[228, 87, 206], [255, 149, 216], [252, 218, 243]],
            [[255, 155, 30], [255, 206, 74], [255, 238, 164]],
        ]
    } else {
        [
            [[0, 100, 79], [0, 145, 98], [42, 168, 130]],
            [[140, 27, 115], [188, 50, 145], [226, 111, 187]],
            [[150, 73, 0], [196, 111, 0], [226, 161, 41]],
        ]
    };
    let palette = match frame.work {
        Some(Work::Saving) => amber,
        Some(Work::Editing) => orchid,
        Some(Work::Transcribing) => mint,
        None => return listening_palette(dark, frame.ink_mix),
    };
    palette.map(|[r, g, b]| {
        [
            f32::from(r) / 255.,
            f32::from(g) / 255.,
            f32::from(b) / 255.,
            1.,
        ]
    })
}

/// Match Manaburn's canvas, raised surface, ink, vermilion and rule tokens.
/// Alpha overlays need solving separately for Rune's two compositor modes.
pub(crate) fn kit(dark: bool) -> &'static Kit {
    static KITS: [[OnceLock<Kit>; 2]; 2] = [const { [const { OnceLock::new() }; 2] }; 2];
    let srgb_blend = rune::theme::blends_srgb();
    KITS[usize::from(dark)][usize::from(srgb_blend)]
        .get_or_init(|| rune::theme::with_blend(srgb_blend, || build(dark)))
}

fn build(dark: bool) -> Kit {
    let mut k = rune_theme_opencode::kit(dark).clone();
    k.radius = Radius {
        xs: 4.,
        sm: 6.,
        md: 8.,
        lg: 12.,
        xl: 16.,
    };
    // Manaburn provides static 400, 500 and 600 faces. Use exact weights
    // rather than the variable faces of the underlying Rune theme.
    k.ty.ui.weight = 400.;
    k.ty.ui_compact.weight = 400.;
    k.ty.ui_medium.weight = 500.;
    k.ty.small.weight = 400.;
    k.ty.small_medium.weight = 500.;
    // The same pill geometry applies in onboarding, settings and sheets.
    let mut buttons = rune_kit::ButtonMetrics::kit(&k);
    for size in [
        &mut buttons.mini,
        &mut buttons.small,
        &mut buttons.regular,
        &mut buttons.large,
        &mut buttons.extra_large,
    ] {
        size.radius = size.height * 0.5;
    }
    k.metrics.button = Some(buttons);
    k.metrics.segmented = Some(rune_kit::SegmentedMetrics {
        radius: 14.,
        inset: 2.,
        ..rune_kit::SegmentedMetrics::kit(&k)
    });
    k.elevation.button_contrast.clear();
    let (down, up) = press_motion();
    k.motion = k.motion.press_motion(down, up);
    let rgb = |night: u32, day: u32| {
        let color = if dark { night } else { day };
        srgb((color >> 16) as u8, (color >> 8) as u8, color as u8, 1.)
    };
    let canvas = rgb(0x0e1115, 0xece7db);
    let surface = rgb(0x13171c, 0xf3efe5);
    let ink = rgb(0xece8de, 0x1b1a16);
    let muted = rgb(0x9aa2ab, 0x5e5a4f);
    let accent = rgb(0xe85b3a, 0xd23f1e);
    let hot = rgb(0xe85b3a, 0xbb381b);
    let wash = |a| rune::theme::for_blend(Color { a, ..ink }, canvas);
    let c = &mut k.c;
    c.page = canvas;
    c.bg_base = canvas;
    c.bg_deep = canvas;
    c.surface_base = canvas;
    c.layer_01 = surface;
    c.layer_02 = rgb(0x20262d, 0xddd8cc);
    c.layer_03 = rgb(0x323b45, 0xfaf8f2);
    c.layer_04 = rgb(0x2c333b, 0xd8d2c5);
    c.surface_weak = c.layer_02;
    c.surface_raised = surface;
    c.surface_raised_base = surface;
    c.surface_raised_hover = c.layer_04;
    c.surface_hover = c.layer_04;
    c.surface_float = rgb(0x191e24, 0xf9f7ef);
    c.bg_button_neutral = surface;
    c.bg_inverse = ink;
    c.bg_contrast = ink;
    c.bg_icon_button_contrast = ink;
    c.bg_accent = accent;
    c.submit_fg = rgb(0xfffcf6, 0xfffcf6);
    c.submit_icon = c.submit_fg;
    c.submit_highlight = rune::theme::for_blend(srgb(255, 255, 255, 0.16), canvas);
    c.submit_hover = rune::theme::for_blend(srgb(0, 0, 0, 0.12), canvas);

    c.text_base = ink;
    c.text_strong = ink;
    c.std_text = ink;
    c.text_muted = muted;
    c.text_weak = muted;
    c.text_faint = rgb(0x929ba6, 0x6d685c);
    c.text_inverse = canvas;
    c.text_contrast = if dark { canvas } else { surface };
    c.text_invert_strong = canvas;
    c.text_accent = hot;
    c.icon_base = ink;
    c.std_icon = ink;
    c.std_icon_strong = ink;
    c.icon_muted = muted;
    c.icon_faint = c.text_faint;
    c.icon_weaker = c.text_faint;
    c.icon_inverse = canvas;
    c.icon_contrast = canvas;
    c.icon_accent = hot;
    c.border_weak = wash(0.10);
    c.border_muted = c.border_weak;
    c.border_base = wash(if dark { 0.12 } else { 0.15 });
    c.std_border = c.border_base;
    c.border_strong = wash(0.32);
    c.border_hover = wash(0.26);
    c.border_active = wash(0.36);
    c.border_focus = hot;
    c.hover = wash(0.065);
    c.pressed = wash(0.11);
    c.success.fg = rgb(0x80d4ab, 0x236b44);
    c.success.icon = c.success.fg;
    c.warning.fg = rgb(0xf5b24c, 0x94500e);
    c.warning.icon = c.warning.fg;
    c.danger.fg = hot;
    c.danger.icon = hot;
    c.info.fg = rgb(0x7ea2ff, 0x375697);
    c.info.icon = c.info.fg;
    // Keep secondary copy readable on a notice in both appearances.
    for state in [&mut c.danger, &mut c.warning, &mut c.info, &mut c.success] {
        state.bg = canvas.mix(state.fg, if dark { 0.042 } else { 0.075 });
        state.border = canvas.mix(state.fg, if dark { 0.18 } else { 0.32 });
    }
    k.blend_over = Some(canvas);
    k
}

pub(super) const OUT: Easing = Easing::cubic(0.23, 1., 0.32, 1.);

pub(super) fn press_motion() -> (Curve, Curve) {
    (Curve::tween(0.12, OUT), Curve::tween(0.16, OUT))
}

use super::manaburn_fonts::display;
pub(super) const WORDMARK: rune::TextStyle = display(40., 46.);
pub(super) const READOUT: rune::TextStyle = display(64., 68.);
pub(super) const CHANNEL: rune::TextStyle = display(30., 32.);
pub(super) const MODEL: rune::TextStyle = rune::TextStyle::new(17., 500.).lh(24.);

/// The transparent version of the same silhouette as the menu extra and site.
pub(super) fn mark(size: f32, dark: bool) -> El {
    static MARKS: [OnceLock<Pixels>; 2] = [const { OnceLock::new() }; 2];
    let mark = MARKS[usize::from(dark)].get_or_init(|| {
        let image = include_bytes!("../../assets/icons/cantrip-currents.png");
        let mut reader = png::Decoder::new(std::io::Cursor::new(image))
            .read_info()
            .expect("Cantrip mark");
        let mut data = vec![0; reader.output_buffer_size().expect("RGBA mark")];
        let frame = reader.next_frame(&mut data).expect("Cantrip mark image");
        assert_eq!(frame.color_type, png::ColorType::Rgba);
        if dark {
            for pixel in data.as_chunks_mut::<4>().0 {
                pixel[..3].copy_from_slice(&[232, 91, 58]);
            }
        }
        Pixels::from_rgba(frame.width, frame.height, data)
    });
    el().key("cantrip-mark")
        .size(size, size)
        .pixels_fit(mark, SurfaceFit::Fill)
        .a11y_hidden()
}

/// Cache the two moving layers of the Stipple print. Build only when the viewport or
/// theme changes, never on an animation tick or a listener state change.
fn stipple_banner(dark: bool, w: u32, h: u32) -> [Pixels; 2] {
    struct Print {
        key: (bool, u32, u32),
        plates: [Pixels; 2],
    }
    thread_local! {
        static LAST: std::cell::RefCell<Option<Print>> = const { std::cell::RefCell::new(None) };
    }
    LAST.with_borrow_mut(|cache| {
        let key = (dark, w, h);
        if let Some(print) = cache
            && print.key == key
        {
            return print.plates.clone();
        }
        let plates = render_stipple_banner(dark, w * 2, h * 2);
        *cache = Some(Print {
            key,
            plates: plates.clone(),
        });
        plates
    })
}

/// A still from Current studio’s Stipple study, sampled at full signal.
/// Separate the blue current so listening and processing can move it
/// independently of the warmer strands. All geometry uses the 288 × 46 proof.
fn render_stipple_banner(dark: bool, width: u32, height: u32) -> [Pixels; 2] {
    let mut plates = [
        vec![0u8; (width * height * 4) as usize],
        vec![0u8; (width * height * 4) as usize],
    ];
    let inks = if dark {
        crate::stipple::SLATE
    } else {
        crate::stipple::PAPER
    };
    let sx = f64::from(width) / 288.;
    let sy = f64::from(height) / 46.;
    for i in 0..crate::stipple::COUNT {
        let strand = (i % 3) as usize;
        let Some((x, y, radius)) = crate::stipple::point(i, 1.15, 1.0) else {
            continue;
        };
        let x = (144. + x) * sx;
        let y = (23. + y) * sy;
        let r = radius * (sx * sy).sqrt();
        let plate = &mut plates[usize::from(strand != 1)];
        for row in (y - r - 1.) as u32..((y + r + 1.) as u32).min(height) {
            for col in (x - r - 1.) as u32..((x + r + 1.) as u32).min(width) {
                let d = (f64::from(col) + 0.5 - x).hypot(f64::from(row) + 0.5 - y);
                let coverage = ((r + 0.5 - d).clamp(0., 1.) * 255.) as u8;
                let start = ((row * width + col) * 4) as usize;
                if coverage > plate[start + 3] {
                    plate[start..start + 3].copy_from_slice(&inks[strand]);
                    plate[start + 3] = coverage;
                }
            }
        }
    }
    plates.map(|data| Pixels::from_rgba(width, height, data))
}

#[derive(Clone, Copy)]
pub(super) enum Sky {
    Still,
    Recording,
    Transcribing,
}

pub(super) fn filaments(k: &Kit, w: u32, h: u32, sky: Sky, animate: bool) -> El {
    let h = h.saturating_sub(16).max(1);
    let [ink, fire] = stipple_banner(k.dark, w, h);
    let dy = h as f32
        * match sky {
            Sky::Still => 0.,
            Sky::Recording => -0.078,
            Sky::Transcribing => 0.085,
        };
    let stroke = |key: &str, pixels: &Pixels, rise: f32| {
        el().key(key)
            .pin(Some(0.), Some(0.), Some(0.), Some(0.))
            .offset(0., rise.round())
            .offset_motion(Spring::new(0.42, 0.))
            .pixels_fit(pixels, SurfaceFit::Fill)
            .a11y_hidden()
    };
    let artwork = el()
        .key("hero-filaments")
        .pin(None, None, Some(0.), Some(8.))
        .size(w as f32, h as f32)
        .child(stroke("ink", &ink, -dy))
        .child(stroke("ember", &fire, dy))
        .a11y_hidden();
    if !animate {
        return artwork;
    }
    static RIPPLE: OnceLock<rune::ShaderSpec> = OnceLock::new();
    let shader = RIPPLE.get_or_init(|| rune::ShaderSpec::new(include_str!("filaments.wgsl")));
    artwork.shader(rune::ElementShader::new(shader).with_clock())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manaburn_palette_stays_in_step_with_the_site() {
        let roles: serde_json::Value =
            serde_json::from_str(include_str!("../../site/cantrip/manaburn/roles.json")).unwrap();
        for (dark, name) in [(false, "light"), (true, "dark")] {
            let c = &kit(dark).c;
            let palette = &roles["palette"][name];
            for (key, color) in [
                ("canvas", c.bg_base),
                ("surface", c.surface_raised),
                ("ink", c.text_base),
                ("muted", c.text_muted),
                ("accent", c.bg_accent),
                ("accent-text", c.text_accent),
                ("cta-bg", c.bg_contrast),
                ("cta-fg", c.text_contrast),
            ] {
                let hex = palette[key].as_str().unwrap().trim_start_matches('#');
                let rgb = u32::from_str_radix(hex, 16).unwrap();
                assert_eq!(
                    color,
                    srgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 1.),
                    "{name} {key}"
                );
            }
        }
    }

    #[test]
    fn filament_ripple_only_runs_when_enabled() {
        use crate::rune_ui::offscreen;
        use rune::render::Gpu;

        let mut rt = rune::Runtime::new(
            false,
            |animate, _| {
                el().size(480., 120.)
                    .child(filaments(kit(true), 480, 120, Sky::Still, *animate))
            },
            (480., 120.),
            rune::Env::new(true, 1.),
        );
        rt.frame(0.);
        assert!(!rt.frame(0.25), "static artwork should let the window idle");
        rt.state = true;
        rt.invalidate();
        assert!(rt.frame(0.25));

        let Ok(gpu) = Gpu::try_new(Gpu::instance(), None) else {
            return;
        };
        let target = offscreen::target(&gpu.device, 480, 120);
        let mut renderer = offscreen::renderer(&gpu.device);
        let mut sample = || {
            assert!(rt.frame(0.5));
            renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut rt);
            target.read(&gpu.device)
        };
        let first = sample();
        assert!(first != sample(), "the ripple should move the printed dots");
    }

    #[test]
    fn both_cantrip_kits_and_stipple_banners_build() {
        for dark in [false, true] {
            let k = kit(dark);
            assert_eq!(k.dark, dark);
            assert!(k.c.bg_accent.r > k.c.bg_accent.b);
            for (w, h) in [(768, 154), (884, 182), (1024, 232)] {
                let [banner, _] = stipple_banner(dark, w, h);
                assert!(format!("{banner:?}").contains(&format!("{}x{}", w * 2, h * 2)));
            }
        }
    }

    #[test]
    fn cantrip_ember_follows_the_listener_then_comes_to_rest() {
        use crate::desktop::host::ListenerStatus;

        fn ember(rt: &rune::Runtime<super::super::Ui>) -> rune::ElementInfo {
            rt.elements()
                .into_iter()
                .find(|e| !e.exiting && e.key.as_deref() == Some("ember"))
                .unwrap()
        }
        for reduced in [false, true] {
            let mut rt = super::super::accessibility_tests::runtime("cantrip-settings");
            rt.set_system_reduced_motion(reduced);
            let still = ember(&rt).rect;
            let mut previous = still;
            for status in [
                ListenerStatus::Recording,
                ListenerStatus::Transcribing,
                ListenerStatus::Enabled,
            ] {
                rt.state.view.as_mut().unwrap().listener.status = status;
                rt.invalidate();
                rt.frame(1. / 60.);
                let start = ember(&rt);
                for _ in 0..60 {
                    rt.frame(1. / 60.);
                }
                let end = ember(&rt);
                assert_ne!(previous, end.rect);
                assert_eq!(start.rect == end.rect, reduced);
                assert!(!end.moving);
                previous = end.rect;
            }
            assert_eq!(previous, still);
        }
    }
}

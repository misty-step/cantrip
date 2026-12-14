//! Cantrip visual theme: Misty Step's live `UmberGable` + Vermilion palette,
//! Omarchy-adjacent crisp surfaces, and an 8×8 Bayer halftone dither field generator.

use std::sync::OnceLock;

use rune::color::srgb_decode;
use rune::{Color, Curve, Easing, El, Pixels, Spring, SurfaceFit, el};
use rune_kit::{Kit, Radius};

const BAYER_8X8: [[u8; 8]; 8] = [
    [0, 32, 8, 40, 2, 34, 10, 42],
    [48, 16, 56, 24, 50, 18, 58, 26],
    [12, 44, 4, 36, 14, 46, 6, 38],
    [60, 28, 52, 20, 62, 30, 54, 22],
    [3, 35, 11, 43, 1, 33, 9, 41],
    [51, 19, 59, 27, 49, 17, 57, 25],
    [15, 47, 7, 39, 13, 45, 5, 37],
    [63, 31, 55, 23, 61, 29, 53, 21],
];

fn srgb(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color {
        r: srgb_decode(f32::from(r) / 255.0),
        g: srgb_decode(f32::from(g) / 255.0),
        b: srgb_decode(f32::from(b) / 255.0),
        a,
    }
}

/// Cantrip's `Kit` tokens (`UmberGable` Studio light + Obsidian Advisory dark),
/// solved cleanly for the current Rune blend mode.
pub(super) fn kit(dark: bool) -> &'static Kit {
    static KITS: [[OnceLock<Kit>; 2]; 2] = [const { [const { OnceLock::new() }; 2] }; 2];
    let srgb_blend = rune::theme::blends_srgb();
    KITS[usize::from(dark)][usize::from(srgb_blend)]
        .get_or_init(|| rune::theme::with_blend(srgb_blend, || build(dark)))
}

fn build(dark: bool) -> Kit {
    let mut k = rune_theme_opencode::kit(dark).clone();
    k.radius = Radius {
        xs: 2.0,
        sm: 4.0,
        md: 6.0,
        lg: 8.0,
        xl: 10.0,
    };

    if dark {
        // Advisory Dark / Omarchy-adjacent Obsidian
        let bg_base = srgb(14, 17, 21, 1.0); // #0E1115
        let solve = |c: Color| rune::theme::for_blend(c, bg_base);
        let bone = srgb(236, 232, 222, 1.0); // #ECE8DE
        let mute = srgb(154, 162, 171, 1.0); // #9AA2AB
        let faint = srgb(104, 112, 124, 1.0);
        let vermilion = srgb(218, 72, 38, 1.0); // lifted slightly for dark contrast
        let advisory_blue = srgb(126, 162, 255, 1.0); // #7EA2FF

        k.c.page = srgb(10, 13, 16, 1.0);
        k.c.bg_deep = srgb(10, 13, 16, 1.0);
        k.c.bg_base = bg_base;
        k.c.surface_base = bg_base;
        k.c.layer_01 = srgb(19, 23, 28, 1.0); // #13171C
        k.c.surface_raised = srgb(19, 23, 28, 1.0);
        k.c.surface_raised_base = srgb(19, 23, 28, 1.0);
        k.c.layer_02 = srgb(26, 32, 39, 1.0);
        k.c.surface_hover = srgb(26, 32, 39, 1.0);
        k.c.surface_raised_hover = srgb(28, 35, 43, 1.0);
        k.c.layer_03 = srgb(35, 42, 51, 1.0);
        k.c.surface_weak = srgb(26, 32, 39, 1.0);
        k.c.layer_04 = srgb(44, 52, 62, 1.0);
        k.c.surface_float = srgb(22, 27, 33, 1.0);

        k.c.bg_button_neutral = srgb(24, 29, 36, 1.0);
        k.c.bg_inverse = bone;
        k.c.bg_contrast = bone;
        k.c.bg_icon_button_contrast = bone;
        k.c.bg_accent = vermilion;
        k.c.submit_fg = srgb(252, 249, 242, 1.0);
        k.c.submit_icon = srgb(252, 249, 242, 1.0);
        k.c.submit_highlight = solve(srgb(255, 255, 255, 0.16));
        k.c.submit_hover = solve(srgb(0, 0, 0, 0.12));

        k.c.text_base = bone;
        k.c.text_strong = bone;
        k.c.std_text = bone;
        k.c.text_muted = mute;
        k.c.text_weak = mute;
        k.c.text_faint = faint;
        k.c.text_inverse = bg_base;
        k.c.text_contrast = bg_base;
        k.c.text_invert_strong = bg_base;
        k.c.text_accent = vermilion;

        k.c.icon_base = bone;
        k.c.std_icon = bone;
        k.c.std_icon_strong = bone;
        k.c.icon_muted = mute;
        k.c.icon_faint = faint;
        k.c.icon_weaker = faint;
        k.c.icon_inverse = bg_base;
        k.c.icon_contrast = bg_base;
        k.c.icon_accent = vermilion;

        k.c.border_weak = solve(srgb(236, 232, 222, 0.10));
        k.c.border_muted = solve(srgb(236, 232, 222, 0.10));
        k.c.border_base = solve(srgb(236, 232, 222, 0.16));
        k.c.std_border = solve(srgb(236, 232, 222, 0.16));
        k.c.border_strong = solve(srgb(236, 232, 222, 0.28));
        k.c.border_hover = solve(srgb(236, 232, 222, 0.24));
        k.c.border_active = solve(srgb(236, 232, 222, 0.34));
        k.c.border_focus = vermilion;

        k.c.hover = solve(srgb(236, 232, 222, 0.06));
        k.c.pressed = solve(srgb(236, 232, 222, 0.11));

        k.c.success.fg = srgb(109, 213, 158, 1.0);
        k.c.success.icon = srgb(109, 213, 158, 1.0);
        k.c.warning.fg = srgb(245, 178, 76, 1.0);
        k.c.warning.icon = srgb(245, 178, 76, 1.0);
        k.c.danger.fg = srgb(242, 92, 58, 1.0);
        k.c.danger.icon = srgb(242, 92, 58, 1.0);
        k.c.info.fg = advisory_blue;
        k.c.info.icon = advisory_blue;

        k.blend_over = Some(bg_base);
    } else {
        // Studio Light: UmberGable warm archival paper + Vermilion
        let bg_base = srgb(243, 239, 229, 1.0); // #F3EFE5
        let solve = |c: Color| rune::theme::for_blend(c, bg_base);
        let ink = srgb(27, 26, 22, 1.0); // #1B1A16
        let mute = srgb(94, 90, 79, 1.0); // #5E5A4F
        let faint = srgb(138, 132, 118, 1.0);
        let vermilion = srgb(210, 63, 30, 1.0); // #D23F1E

        k.c.page = srgb(236, 231, 219, 1.0); // #ECE7DB
        k.c.bg_deep = srgb(236, 231, 219, 1.0);
        k.c.bg_base = bg_base;
        k.c.surface_base = bg_base;
        k.c.layer_01 = srgb(248, 245, 238, 1.0); // #F8F5EE
        k.c.surface_raised = srgb(248, 245, 238, 1.0);
        k.c.surface_raised_base = srgb(248, 245, 238, 1.0);
        k.c.layer_02 = srgb(229, 223, 209, 1.0);
        k.c.surface_hover = srgb(229, 223, 209, 1.0);
        k.c.surface_raised_hover = srgb(234, 228, 215, 1.0);
        k.c.layer_03 = srgb(219, 212, 196, 1.0);
        k.c.surface_weak = srgb(229, 223, 209, 1.0);
        k.c.layer_04 = srgb(209, 201, 184, 1.0);
        k.c.surface_float = srgb(250, 247, 240, 1.0);

        k.c.bg_button_neutral = srgb(248, 245, 238, 1.0);
        k.c.bg_inverse = ink;
        k.c.bg_contrast = ink;
        k.c.bg_icon_button_contrast = ink;
        k.c.bg_accent = vermilion;
        k.c.submit_fg = srgb(252, 249, 242, 1.0);
        k.c.submit_icon = srgb(252, 249, 242, 1.0);
        k.c.submit_highlight = solve(srgb(255, 255, 255, 0.20));
        k.c.submit_hover = solve(srgb(27, 26, 22, 0.10));

        k.c.text_base = ink;
        k.c.text_strong = ink;
        k.c.std_text = ink;
        k.c.text_muted = mute;
        k.c.text_weak = mute;
        k.c.text_faint = faint;
        k.c.text_inverse = bg_base;
        k.c.text_contrast = bg_base;
        k.c.text_invert_strong = bg_base;
        k.c.text_accent = vermilion;

        k.c.icon_base = ink;
        k.c.std_icon = ink;
        k.c.std_icon_strong = ink;
        k.c.icon_muted = mute;
        k.c.icon_faint = faint;
        k.c.icon_weaker = faint;
        k.c.icon_inverse = bg_base;
        k.c.icon_contrast = bg_base;
        k.c.icon_accent = vermilion;

        k.c.border_weak = solve(srgb(27, 26, 22, 0.12));
        k.c.border_muted = solve(srgb(27, 26, 22, 0.12));
        k.c.border_base = solve(srgb(27, 26, 22, 0.19));
        k.c.std_border = solve(srgb(27, 26, 22, 0.19));
        k.c.border_strong = solve(srgb(27, 26, 22, 0.32));
        k.c.border_hover = solve(srgb(27, 26, 22, 0.26));
        k.c.border_active = solve(srgb(27, 26, 22, 0.36));
        k.c.border_focus = vermilion;

        k.c.hover = solve(srgb(27, 26, 22, 0.055));
        k.c.pressed = solve(srgb(27, 26, 22, 0.10));

        k.c.success.fg = srgb(35, 107, 68, 1.0);
        k.c.success.icon = srgb(35, 107, 68, 1.0);
        k.c.warning.fg = srgb(166, 86, 12, 1.0);
        k.c.warning.icon = srgb(166, 86, 12, 1.0);
        k.c.danger.fg = vermilion;
        k.c.danger.icon = vermilion;

        k.blend_over = Some(bg_base);
    }

    k
}

pub(super) fn press_motion() -> (Curve, Curve) {
    (
        Curve::tween(0.06, Easing::EASE_OUT),
        Curve::tween(0.14, Easing::EASE_OUT),
    )
}

/// Paper Radio uses the desktop kit's control shapes and a warmer two-ink
/// surface. Keep this independent of the recording capsule and tray.
pub(super) fn paper(dark: bool) -> &'static Kit {
    static KITS: [[OnceLock<Kit>; 2]; 2] = [const { [const { OnceLock::new() }; 2] }; 2];
    KITS[usize::from(dark)][usize::from(rune::theme::blends_srgb())].get_or_init(|| {
        let mut k = kit(dark).clone();
        let (down, up) = press_motion();
        k.motion = k.motion.press_motion(down, up);
        let rgb = |night: u32, day: u32| {
            let color = if dark { night } else { day };
            srgb((color >> 16) as u8, (color >> 8) as u8, color as u8, 1.0)
        };
        let c = &mut k.c;
        let paper = rgb(0x0e1115, 0xece7db);
        let ink = rgb(0xece8de, 0x1b1a16);
        let dim = rgb(0xa7afb9, 0x5e5a4f);
        let button = rgb(0x1a1f25, 0xf3efe5);
        let hot = rgb(0xff774c, 0xb43914);
        c.page = paper;
        c.bg_base = paper;
        c.bg_deep = paper;
        c.surface_base = paper;
        c.layer_01 = button;
        c.layer_02 = rgb(0x15191f, 0xded9cc);
        c.layer_03 = rgb(0x39414a, 0xffffff);
        c.layer_04 = rgb(0x2c333b, 0xd8d8ca);
        c.surface_raised = button;
        c.surface_raised_base = button;
        c.surface_raised_hover = c.layer_04;
        c.surface_hover = c.layer_04;
        c.surface_float = rgb(0x2b2c27, 0xf9f7ef);
        c.bg_button_neutral = button;
        c.text_base = ink;
        c.std_text = ink;
        c.text_strong = ink;
        c.text_muted = dim;
        c.text_weak = dim;
        c.text_faint = rgb(0x9a9b8e, 0x727366);
        c.icon_muted = dim;
        c.icon_base = ink;
        c.text_accent = hot;
        c.icon_accent = hot;
        c.bg_accent = rgb(0xff6a37, 0xdf4614);
        c.border_focus = hot;
        c.border_base = rgb(0x55564c, 0xb4b4a6);
        c.border_muted = rgb(0x393a34, 0xd8d8ca);
        c.border_weak = c.border_muted;
        c.border_strong = rgb(0x55564c, 0x9b9c90);
        c.success.fg = rgb(0xbad681, 0x446129);
        c.success.icon = c.success.fg;
        k.blend_over = Some(paper);
        k
    })
}

pub(super) const WORDMARK: rune::TextStyle =
    rune::TextStyle::new(34.0, 700.0).lh(40.0).tracking(-1.7);
pub(super) const READOUT: rune::TextStyle =
    rune::TextStyle::new(42.0, 530.0).lh(48.0).tracking(-1.8);
pub(super) const CHANNEL: rune::TextStyle =
    rune::TextStyle::new(21.0, 600.0).lh(24.0).tracking(-0.7);
pub(super) const MODEL: rune::TextStyle = rune::TextStyle::new(18.0, 530.0).lh(24.0).tracking(-0.5);

/// One cached image per UI thread. Reprint at the current size to keep the ordered screen crisp.
fn dither_banner(dark: bool, w: u32, h: u32) -> Pixels {
    struct Print {
        dark: bool,
        w: u32,
        h: u32,
        pixels: Pixels,
    }
    thread_local! {
        static LAST: std::cell::RefCell<Option<Print>> = const { std::cell::RefCell::new(None) };
    }
    LAST.with_borrow_mut(|cache| {
        if let Some(print) = cache
            && (print.dark, print.w, print.h) == (dark, w, h)
        {
            return print.pixels.clone();
        }
        let pixels = render_dither_banner(dark, w, h);
        *cache = Some(Print {
            dark,
            w,
            h,
            pixels: pixels.clone(),
        });
        pixels
    })
}

fn pigments(dark: bool) -> ([u8; 4], [u8; 4]) {
    if dark {
        ([245, 240, 223, 255], [255, 116, 68, 255])
    } else {
        ([34, 37, 30, 255], [235, 82, 33, 255])
    }
}

fn render_dither_banner(dark: bool, w: u32, h: u32) -> Pixels {
    let (ink, fire) = pigments(dark);
    let iris = if dark {
        [177, 167, 255, 255]
    } else {
        [94, 80, 118, 255]
    };
    let (w, h) = (w * 2, h * 2);
    let mut rgba = vec![0; (w * h * 4) as usize];
    let columns = w.div_ceil(3);
    let rows = h.div_ceil(3);
    for i in 0..columns {
        let u = i as f64 / columns as f64;
        let t = (u - 0.40) / 0.60;
        let fade = (t * 5.).clamp(0., 1.) * ((1. - t) * 8.).clamp(0., 1.);
        if fade == 0. {
            continue;
        }
        let x = (t - 0.5) * 2.;
        let envelope = 0.31 * (1. - 0.39 * (-5. * x.abs()).exp());
        let traces = [
            (
                (7.4 * x + 0.3).sin() * (0.84 + 0.16 * (12. * x).sin()),
                fire,
            ),
            ((6.2 * x - 0.7).cos() * 0.79, iris),
            (-(10.2 * x + 0.42).sin() * 0.57, ink),
        ];
        for j in 0..rows {
            let y = j as f64 / rows as f64 - 0.51;
            let gate = (f64::from(BAYER_8X8[(j % 8) as usize][(i % 8) as usize]) + 0.5) / 64.;
            let mut pigment = ink;
            let mut strength = 0.;
            for (k, (trace, color)) in traces.iter().enumerate() {
                let dy = y - envelope * trace;
                let dist = dy.abs();
                let gauze = dy / ((traces[(k + 1) % 3].0 - trace) * envelope);
                let shimmer = if (0.0..0.85).contains(&gauze) {
                    (0.85 - gauze) * (0.21 + 0.13 * (gauze * 27.).cos())
                } else {
                    0.
                };
                let weight = (-dist * 54.).exp() + 0.23 * (-dist * 13.).exp() + shimmer;
                if weight > strength {
                    strength = weight;
                    pigment = *color;
                }
            }
            let exposure = strength * fade;
            if exposure <= gate {
                continue;
            }
            let side = if exposure > 0.68 { 3 } else { 2 };
            for py in (j * 3)..(j * 3 + side).min(h) {
                for px in (i * 3)..(i * 3 + side).min(w) {
                    let idx = ((py * w + px) * 4) as usize;
                    rgba[idx..idx + 4].copy_from_slice(&pigment);
                }
            }
        }
    }
    Pixels::from_rgba(w, h, rgba)
}

#[derive(Clone, Copy)]
pub(super) enum Sky {
    Still,
    Recording,
    Transcribing,
}

/// Glints move with the current stage, in fractions of the print.
impl Sky {
    fn sparks(self) -> [(f32, f32, f32); 6] {
        match self {
            Self::Still => [
                (0.523, 0.41, 0.72),
                (0.565, 0.30, 1.),
                (0.59, 0.21, 0.86),
                (0.62, 0.31, 0.),
                (0.89, 0.25, 0.95),
                (0.928, 0.34, 0.),
            ],
            Self::Recording => [
                (0.514, 0.38, 1.),
                (0.556, 0.23, 1.),
                (0.592, 0.34, 1.),
                (0.632, 0.27, 1.),
                (0.875, 0.31, 1.),
                (0.922, 0.18, 1.),
            ],
            Self::Transcribing => [
                (0.625, 0.41, 1.),
                (0.65, 0.24, 1.),
                (0.692, 0.135, 1.),
                (0.758, 0.08, 1.),
                (0.825, 0.19, 1.),
                (0.86, 0.34, 1.),
            ],
        }
    }
}

/// Each cell is a 3×3 print dot, matching the filament dither.
/// The two detached dots keep their vermilion ink in both versions.
fn glints(dark: bool) -> &'static [Pixels; 2] {
    const CUT: [&[u8; 11]; 11] = [
        b"     +     ",
        b"     +     ",
        b"     +  .  ",
        b"    +++    ",
        b"   +++++   ",
        b" +++++++++ ",
        b"   +++++   ",
        b"    +++    ",
        b"  .  +     ",
        b"     +     ",
        b"     +     ",
    ];
    const SIDE: usize = 3 * CUT.len();
    static DARK: OnceLock<[Pixels; 2]> = OnceLock::new();
    static LIGHT: OnceLock<[Pixels; 2]> = OnceLock::new();
    let cache = if dark { &DARK } else { &LIGHT };
    cache.get_or_init(|| {
        let (ink, sun) = pigments(dark);
        [ink, sun].map(|color| {
            let mut rgba = vec![0; SIDE * SIDE * 4];
            for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                match CUT[i / SIDE / 3][i % SIDE / 3] {
                    b'+' => *pixel = color,
                    b'.' => *pixel = sun,
                    _ => {}
                }
            }
            Pixels::from_rgba(SIDE as u32, SIDE as u32, rgba)
        })
    })
}

pub(super) fn filaments(k: &Kit, w: u32, h: u32, sky: Sky, animate: bool) -> El {
    // Keep even the outermost moving dots away from the two hairlines.
    let h = h.saturating_sub(16).max(1);
    let print = dither_banner(k.dark, w, h);
    let [ink, sun] = glints(k.dark);
    let lights = [
        ("trail", sun, 8.),
        ("ember", ink, 20.),
        ("mote", sun, 12.),
        ("tip", ink, 8.),
        ("glow", sun, 14.),
        ("tail", ink, 8.),
    ];
    // Glints follow the listener independently of the print's slow drift.
    let sparks =
        lights
            .into_iter()
            .zip(sky.sparks())
            .map(|((key, pixels, size), (x, y, alpha))| {
                el().key(key)
                    .absolute(-size * 0.5, -size * 0.5)
                    .size(size, size)
                    .offset((x * w as f32).round(), (y * h as f32).round())
                    .offset_motion(Spring::new(0.32, 0.))
                    .opacity(alpha)
                    .opacity_motion(k.motion.overlay)
                    .pixels_fit(pixels, SurfaceFit::Fill)
                    .a11y_hidden()
            });
    let artwork = el()
        .key("hero-filaments")
        .pin(Some(0.), None, Some(0.), Some(8.))
        .h(h as f32)
        .pixels_fit(&print, SurfaceFit::Fill)
        .children(sparks)
        .a11y_hidden();
    if !animate {
        return artwork;
    }
    // Shift the cached print on the GPU. Rune runs the clock only while visible.
    static RIPPLE: OnceLock<rune::ShaderSpec> = OnceLock::new();
    let shader = RIPPLE.get_or_init(|| rune::ShaderSpec::new(include_str!("filaments.wgsl")));
    artwork.shader(rune::ElementShader::new(shader).with_clock())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filament_ripple_only_runs_when_enabled() {
        use crate::rune_ui::offscreen;
        use rune::render::Gpu;

        let mut rt = rune::Runtime::new(
            false,
            |animate, _| {
                el().size(480., 120.)
                    .child(filaments(paper(true), 480, 120, Sky::Still, *animate))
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
    fn both_cantrip_kits_and_dither_banners_build() {
        for dark in [false, true] {
            let k = paper(dark);
            assert_eq!(k.dark, dark);
            assert!(k.c.bg_accent.r > k.c.bg_accent.b);
            for (w, h) in [(768, 154), (884, 182), (1024, 232)] {
                let banner = dither_banner(dark, w, h);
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

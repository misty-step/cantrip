//! Cantrip visual theme: Misty Step's live `UmberGable` + Vermilion palette,
//! Omarchy-adjacent crisp surfaces, and an 8×8 Bayer halftone dither field generator.

use std::sync::OnceLock;

use rune::color::srgb_decode;
use rune::{Color, Pixels};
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

const fn rgb_u8(r: u8, g: u8, b: u8, a: f32) -> (u8, u8, u8, f32) {
    (r, g, b, a)
}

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

/// Generates a cached `560×136` Bayer 8×8 halftone dither field matching mistystep.io:
/// archival paper / obsidian base with three right-weighted stippled energy orbs
/// flaring into Vermilion (`#D23F1E`), leaving the left side calm for crisp typography.
pub(super) fn dither_banner(dark: bool) -> &'static Pixels {
    static BANNERS: [OnceLock<Pixels>; 2] = [const { OnceLock::new() }; 2];
    BANNERS[usize::from(dark)].get_or_init(|| render_dither_banner(dark))
}

fn render_dither_banner(dark: bool) -> Pixels {
    const W: u32 = 560;
    const H: u32 = 136;
    const CELL: u32 = 2;

    let bg = if dark {
        rgb_u8(19, 23, 28, 1.0) // #13171C
    } else {
        rgb_u8(248, 245, 238, 1.0) // #F8F5EE
    };
    let ink_dot = if dark {
        (236_u8, 232_u8, 222_u8) // bone dust
    } else {
        (27_u8, 26_u8, 22_u8) // umber ink
    };
    let accent_dot = if dark {
        (218_u8, 72_u8, 38_u8)
    } else {
        (210_u8, 63_u8, 30_u8)
    };

    // Orbs clustered in the right third so the left ~68% typography stays crystal clear.
    let orbs: [(f32, f32, f32); 3] = [
        (472.0, 40.0, 76.0),
        (526.0, 104.0, 70.0),
        (430.0, 108.0, 56.0),
    ];

    let mut rgba = vec![0_u8; (W * H * 4) as usize];
    for y in 0..H {
        let cell_y = y / CELL;
        for x in 0..W {
            let cell_x = x / CELL;
            // Sample density at the cell center for crisp, artifact-free square dots.
            let sx = (cell_x * CELL) as f32 + 1.0;
            let sy = (cell_y * CELL) as f32 + 1.0;

            let mut field = 0.0_f32;
            let mut core = 0.0_f32;
            for &(ox, oy, radius) in &orbs {
                let dx = sx - ox;
                let dy = sy - oy;
                let dist = (dx * dx + dy * dy).sqrt() / radius;
                if dist < 1.0 {
                    let ring = (1.0 - dist).powf(1.45);
                    field = field.max(ring);
                }
                let core_dist = dist / 0.42;
                if core_dist < 1.0 {
                    let hot = (1.0 - core_dist).powf(1.25);
                    core = core.max(hot);
                }
            }

            // Clear left typography column cleanly before flaring into halftone orbs on the right.
            let x_mask = ((sx - 365.0) / 85.0).clamp(0.0, 1.0);
            let density = (field * 0.92 * x_mask).clamp(0.0, 1.0);

            // Subtle sparse halftone dust outside the main orbs (mistystep.io feel).
            let dust_mask = ((sx - 320.0) / 80.0).clamp(0.0, 1.0);
            let dust = 0.035 * dust_mask;
            let level = (density + dust).clamp(0.0, 0.95);

            let threshold =
                (f32::from(BAYER_8X8[(cell_y as usize) & 7][(cell_x as usize) & 7]) + 0.5) / 64.0;

            let (r, g, b) = if core * x_mask > threshold * 0.85 {
                if dark {
                    mix_rgb((bg.0, bg.1, bg.2), accent_dot, 0.90)
                } else {
                    accent_dot
                }
            } else if level > threshold {
                if dark {
                    mix_rgb((bg.0, bg.1, bg.2), ink_dot, 0.24)
                } else {
                    mix_rgb((bg.0, bg.1, bg.2), ink_dot, 0.76)
                }
            } else {
                (bg.0, bg.1, bg.2)
            };

            let idx = ((y * W + x) * 4) as usize;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = 255;
        }
    }

    Pixels::from_rgba(W, H, rgba)
}

fn mix_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let ch = |x: u8, y: u8| {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    (ch(a.0, b.0), ch(a.1, b.1), ch(a.2, b.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_cantrip_kits_and_dither_banners_build() {
        for dark in [false, true] {
            let k = kit(dark);
            assert_eq!(k.dark, dark);
            assert!(k.c.bg_accent.r > k.c.bg_accent.b);
            let banner = dither_banner(dark);
            assert!(format!("{banner:?}").contains("560x136"));
        }
    }
}

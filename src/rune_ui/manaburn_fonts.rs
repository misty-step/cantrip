//! One family stack for all native windows and offscreen Cantrip scenes.
//! Bundled faces come from Manaburn src/native, specified by src/roles.json.

use rune::{Family, TextStyle};
use std::sync::LazyLock;

// Inter covers e.g. Greek and Cyrillic outside the Latin cuts. Rune adds
// platform fallbacks for the remaining scripts, symbols and emoji.
pub(super) const FAMILIES: (&str, &str) = ("IBM Plex Sans, Inter", "IBM Plex Mono");

pub(super) static FONTS: LazyLock<Vec<&[u8]>> = LazyLock::new(|| {
    // Rune already includes full IBM Plex Mono regular and medium, and Inter.
    let mut fonts = rune_theme_opencode::FONTS.to_vec();
    fonts.extend_from_slice(&[
        include_bytes!("../../assets/fonts/ibm-plex-sans-latin-400-normal.ttf"),
        include_bytes!("../../assets/fonts/ibm-plex-sans-latin-500-normal.ttf"),
        include_bytes!("../../assets/fonts/ibm-plex-sans-latin-600-normal.ttf"),
        include_bytes!("../../assets/fonts/instrument-serif-latin-400-normal.ttf"),
        include_bytes!("../../assets/fonts/instrument-serif-latin-400-italic.ttf"),
    ]);
    fonts
});

pub(super) const fn display(size: f32, line_height: f32) -> TextStyle {
    TextStyle::new(size, 400.)
        .family(Family::Named("Instrument Serif"))
        .lh(line_height)
        .tracking(size * -0.015)
}

// Keep upstream fixtures on their original metrics when checking goldens.
#[cfg(test)]
pub(super) fn fixture(state: &super::Ui) -> rune::text::TextSystem {
    if state.cantrip_shell() {
        rune::text::TextSystem::new(&FONTS, FAMILIES)
    } else {
        rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::text::{TextLayout, TextSystem, resolved_family_of};

    #[test]
    fn shapes_display_body_mono_and_fallback_text() {
        let mut text = TextSystem::new(&FONTS, FAMILIES);
        let mut face = |sample, style| {
            let layout = text.layout_rich(sample, &[], style, 2., None);
            resolved_family_of(&TextLayout::Single(layout)).unwrap()
        };
        let title = display(36., 40.);
        assert_eq!(face("Cantrip", title), "Instrument Serif");
        assert_eq!(face("Ready", title.italic()), "Instrument Serif");
        let body = TextStyle::new(14., 400.);
        for weight in [400., 500., 600.] {
            assert_eq!(
                face("General", TextStyle { weight, ..body }),
                "IBM Plex Sans"
            );
        }
        assert_eq!(face("0:41", body.mono()), "IBM Plex Mono");
        assert_eq!(face("Привіт", body), "Inter");
    }
}

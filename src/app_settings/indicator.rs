//! Desktop dictation overlay preferences, read without locks by the compositor.
use super::{AppSettings, AppearanceTheme};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

static INDICATOR_STYLE: AtomicU8 = AtomicU8::new(IndicatorStyle::Stipple as u8);
static INDICATOR_THEME: AtomicU8 = AtomicU8::new(AppearanceTheme::System as u8);
static INDICATOR_POSITION: AtomicU8 = AtomicU8::new(0);

/// The text-free listening signal shown over the destination app.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum IndicatorStyle {
    #[default]
    Stipple,
    #[serde(alias = "matrix")]
    Eddy,
}

impl IndicatorStyle {
    pub const ALL: [Self; 2] = [Self::Stipple, Self::Eddy];
}

/// Where the recording HUD appears while dictating.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum IndicatorPosition {
    #[default]
    Top = 0,
    Bottom = 1,
    Hidden = 2,
}

#[cfg(test)]
impl IndicatorPosition {
    pub const ALL: [Self; 3] = [Self::Top, Self::Bottom, Self::Hidden];
}

pub(super) fn apply(settings: &AppSettings) {
    INDICATOR_STYLE.store(settings.indicator_style as u8, Ordering::Relaxed);
    INDICATOR_THEME.store(
        crate::labs::window_theme(&settings.labs) as u8,
        Ordering::Relaxed,
    );
    INDICATOR_POSITION.store(settings.indicator_position as u8, Ordering::Relaxed);
}

pub fn indicator_style() -> IndicatorStyle {
    IndicatorStyle::ALL[usize::from(INDICATOR_STYLE.load(Ordering::Relaxed))]
}

/// Follow the system, on Linux even mid-take, unless Appearance overrides it.
pub fn indicator_dark(system_dark: bool) -> bool {
    AppearanceTheme::ALL[usize::from(INDICATOR_THEME.load(Ordering::Relaxed))].dark(system_dark)
}

/// Where the recording HUD appears, as last saved.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn indicator_position() -> IndicatorPosition {
    match INDICATOR_POSITION.load(Ordering::Relaxed) {
        1 => IndicatorPosition::Bottom,
        2 => IndicatorPosition::Hidden,
        _ => IndicatorPosition::Top,
    }
}

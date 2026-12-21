//! Voice response shared by the desktop indicators, onboarding and meeting header.
//! Geometry and particle animation live on the GPU. Only level, fade and
//! stage timing are integrated here.

use std::f32::consts::{PI, TAU};

use crate::rune_hud::spring::{MORPH, REDUCED_FADE, Spec, Spring};

/// Height of the compact listening field in the meeting header.
pub const PLATE_HEIGHT: f32 = 26.0;

/// Where the HUD sits on the screen with the pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Placement {
    /// Under the menu bar (or above the Dock, with the indicator at the
    /// bottom), as before.
    #[default]
    Below,
    /// A small plate in the menu bar: centred on a flat screen, and just
    /// right of the notch on a screen with one.
    MenuBar,
    /// A black island that grows out of the notch; in the menu bar on a
    /// screen without one.
    Notch,
}

/// Microphone response in seconds and dBFS.
#[derive(Clone, Copy)]
pub struct Tuning {
    auto_release: f32,
    noise_floor: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            auto_release: 3.,
            noise_floor: -60.,
        }
    }
}

/// Preview voice: phrases of syllables at about 4.5 a second
/// with breaths between, as a 0–1 level.
pub fn demo_level(time: f32) -> f32 {
    const PHRASE: f32 = 2.4;
    const SPOKEN: f32 = 1.7;
    let phrase = (time / PHRASE).floor();
    let t = time - phrase * PHRASE;
    if t > SPOKEN {
        return 0.04;
    }
    let shape = (PI * t / SPOKEN).sin().powf(0.4);
    let rate = TAU * (4.3 + 0.6 * (phrase * 1.7).sin());
    let syllable = 0.5 + 0.5 * (rate * t + phrase).sin();
    let stress = 0.75 + 0.25 * (TAU * 1.1 * t + 2.0 * phrase).sin();
    (0.08 + 0.82 * shape * syllable.powf(1.6) * stress).clamp(0.0, 1.0)
}

/// Preview levels expressed in microphone dBFS.
#[cfg(test)]
pub fn demo_loudness(time: f32) -> f32 {
    -58. + 28. * demo_level(time)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub opacity: f32,
    pub scale: f32,
    /// Smoothed 0–1 microphone level. Changes intensity even in Reduce Motion.
    pub level: f32,
    /// Seconds into the current animation, held at 0 with Reduce Motion.
    pub clock: f32,
}

pub struct Motion {
    tuning: Tuning,
    auto: AutoLevel,
    opacity: Spring,
    scale: Spring,
    elapsed: f32,
    pending: f32,
    level: f32,
    reduced: bool,
}

impl Motion {
    pub fn new(tuning: Tuning) -> Self {
        Self {
            tuning,
            auto: AutoLevel::default(),
            opacity: Spring::at(0.),
            scale: Spring::at(0.9),
            elapsed: 0.,
            pending: 0.,
            level: 0.,
            reduced: false,
        }
    }

    /// Keep the room calibration between takes. A quick restart reverses
    /// the fade in place, without carrying the previous take's voice.
    pub fn restart(&mut self) {
        self.level = 0.;
        self.pending = 0.;
        self.elapsed = 0.;
    }

    pub fn pose(&self) -> Pose {
        Pose {
            opacity: self.opacity.x.clamp(0., 1.),
            scale: self.scale.x,
            level: self.level.clamp(0., 1.),
            clock: if self.reduced { 0. } else { self.elapsed },
        }
    }

    pub fn settled(&self) -> bool {
        self.opacity.target == 0. && self.opacity.x < 0.002
    }

    pub fn advance(
        &mut self,
        dt: f32,
        visible: bool,
        loudness: Option<f32>,
        reduce: bool,
        changed: bool,
    ) {
        if changed {
            self.elapsed = 0.;
        }
        self.elapsed += dt;
        self.reduced = reduce;
        let fade = if reduce {
            REDUCED_FADE
        } else {
            Spec::new(MORPH.duration, 0.)
        };
        self.opacity.step_to(f32::from(visible), fade, dt);
        if reduce {
            self.scale.jump(1.);
        } else {
            self.scale
                .step_to(if visible { 1. } else { 0.9 }, MORPH, dt);
        }

        // Integrate the microphone at a fixed rate independent of the display.
        // During release, drain the envelope without learning a quieter room.
        const STEP: f32 = 1. / 240.;
        self.pending += dt;
        while self.pending >= STEP {
            self.pending -= STEP;
            let target = loudness.map_or(0., |db| {
                self.auto
                    .step(db, STEP, self.tuning.auto_release, self.tuning.noise_floor)
            });
            let tau = if target > self.level { 0.035 } else { 0.095 };
            self.level += (target - self.level) * (1. - (-STEP / tau).exp());
        }
    }
}

/// A meter's RMS as dBFS.
pub fn loudness(rms: f32) -> f32 {
    if rms.is_finite() {
        20.0 * (rms.max(0.0) + 1e-6).log10()
    } else {
        -120.
    }
}

/// The quietest the speaker's peak may be thought to be, above the room.
const AUTO_MIN_SPAN: f32 = 16.0;
/// How far below the peak the level starts.
const AUTO_RANGE: f32 = 24.0;
/// How far above the room the level starts.
const AUTO_ROOM_MARGIN: f32 = 5.0;
const AUTO_ATTACK: f32 = 0.04;
const ROOM_FALL: f32 = 0.3;
const ROOM_RISE: f32 = 6.0;

/// A slow auto level: the loudest the speaker has recently been reads as
/// full and the room as silent, so a quiet microphone and a loud one move
/// the signal alike. The peak rises within 40 ms and falls back over
/// `release`; the room level falls to any quieter moment in 0.3 s and
/// creeps up over 6 s, so speech never becomes the room. The peak never
/// sits less than 16 dB above the room or `noise_floor`, so silence is
/// never boosted to full.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoLevel {
    peak: f32,
    room: f32,
}

impl Default for AutoLevel {
    /// A laptop microphone at talking distance: peaks near −30 dB over a
    /// room near −55 dB.
    fn default() -> Self {
        Self {
            peak: -30.0,
            room: -55.0,
        }
    }
}

impl AutoLevel {
    /// Steps `h` seconds at `loudness` dBFS and returns the 0–1 level.
    pub fn step(&mut self, loudness: f32, h: f32, release: f32, noise_floor: f32) -> f32 {
        let db = loudness.max(-120.0);
        let follow = |value: &mut f32, target: f32, time: f32| {
            *value += (target - *value) * (1.0 - (-h / time.max(1e-3)).exp());
        };
        let room_time = if db < self.room { ROOM_FALL } else { ROOM_RISE };
        follow(&mut self.room, db, room_time);
        let lowest = self.room.max(noise_floor) + AUTO_MIN_SPAN;
        if db > self.peak {
            follow(&mut self.peak, db, AUTO_ATTACK);
        } else {
            follow(&mut self.peak, lowest, release);
        }
        self.peak = self.peak.max(lowest);
        self.level(db, noise_floor)
    }

    /// Where `loudness` dBFS sits in the current window, 0 to 1, without
    /// learning from it.
    pub fn level(&self, loudness: f32, noise_floor: f32) -> f32 {
        let low = (self.room.max(noise_floor) + AUTO_ROOM_MARGIN).max(self.peak - AUTO_RANGE);
        ((loudness - low) / (self.peak - low).max(1.0)).clamp(0.0, 1.0)
    }

    /// The speaker's recent peak and the room, dBFS.
    #[cfg(test)]
    pub fn levels(&self) -> (f32, f32) {
        (self.peak, self.room)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_samples_never_poison_the_next_level() {
        for rms in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.5] {
            assert_eq!(loudness(rms), -120.);
        }
        assert!((loudness(0.1) + 20.).abs() < 1e-3);
    }

    /// Syllables peaking at `peak` dB over a room at `room` dB, 4 a second,
    /// for `seconds` at 240 Hz; returns the levels.
    fn speak(auto: &mut AutoLevel, peak: f32, room: f32, seconds: f32) -> Vec<f32> {
        let h = 1.0 / 240.0;
        (0..(seconds / h) as usize)
            .map(|i| {
                let t = i as f32 * h;
                let syllable = (std::f32::consts::TAU * 4.0 * t).sin().max(0.0);
                let db = room + (peak - room) * syllable.powf(0.5);
                auto.step(db, h, 3.0, -60.0)
            })
            .collect()
    }

    fn high(levels: &[f32]) -> f32 {
        let mut sorted = levels.to_vec();
        sorted.sort_by(f32::total_cmp);
        sorted[sorted.len() * 9 / 10]
    }

    #[test]
    fn auto_level_moves_a_quiet_microphone_as_far_as_a_loud_one() {
        let mut quiet = AutoLevel::default();
        speak(&mut quiet, -36.0, -58.0, 4.0);
        let quiet = high(&speak(&mut quiet, -36.0, -58.0, 2.0));
        let mut loud = AutoLevel::default();
        speak(&mut loud, -14.0, -50.0, 4.0);
        let loud = high(&speak(&mut loud, -14.0, -50.0, 2.0));
        assert!(quiet > 0.8 && loud > 0.8, "quiet {quiet} loud {loud}");
    }

    #[test]
    fn auto_level_never_boosts_the_room() {
        let mut auto = AutoLevel::default();
        speak(&mut auto, -30.0, -55.0, 2.0);
        let h = 1.0 / 240.0;
        let mut last = 1.0;
        for _ in 0..(20.0 / h) as usize {
            last = auto.step(-48.0, h, 3.0, -60.0);
        }
        assert!(last < 0.05, "a fan at −48 dB lit {last}");
        let (peak, room) = auto.levels();
        assert!(peak >= room + AUTO_MIN_SPAN - 0.01);
        let mut silent = AutoLevel::default();
        for _ in 0..(20.0 / h) as usize {
            last = silent.step(-90.0, h, 3.0, -60.0);
        }
        assert_eq!(last, 0.0);
        assert!(silent.levels().0 >= -60.0 + AUTO_MIN_SPAN - 0.01);
    }
}

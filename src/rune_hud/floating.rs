//! The persisted coordinate is the signal centre, in logical points from the
//! display's top left. Neither the transparent window nor panel/Dock offsets
//! belong in user state. Re-clamp the intent, not the file, after a resize.
#[cfg(target_os = "linux")]
use super::Layout;
use super::{Hud, WINDOW, radial};
#[cfg(target_os = "linux")]
use crate::app_settings::IndicatorPosition;
use color_eyre::Result;
use rune::{Drag, Phase, Tx};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const THRESHOLD: f32 = 6.;
pub(super) const TOP: f32 = 37.; // 31 pt half-plate + 6 pt breathing room

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub fn clamp(self, size: (f32, f32)) -> Self {
        let inside = |v: f32, extent: f32, pad: f32| {
            let pad = pad.min(extent / 2.);
            v.clamp(pad, extent - pad).round()
        };
        Self {
            x: inside(self.x, size.0, WINDOW.0 / 2.),
            y: inside(self.y, size.1, TOP),
        }
    }

    fn load(path: &Path) -> Result<Option<Self>> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn save(self, path: &Path) -> Result<()> {
        crate::durable::write_private(path, &serde_json::to_vec(&self)?)?;
        Ok(())
    }
}

fn path() -> Result<PathBuf> {
    Ok(crate::app_paths::support_dir()?.join("hud-position.json"))
}

#[derive(Clone, clap::ValueEnum)]
pub(crate) enum Action {
    Reset,
}

pub(crate) fn reset() -> Result<()> {
    match std::fs::remove_file(path()?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    println!("HUD position reset for the next recording.");
    Ok(())
}

#[derive(Default)]
pub(super) struct Floating {
    saved: Option<Point>,
    gesture: Gesture,
    /// Actual, clamped centre at the last placement.
    pub center: Point,
    #[cfg(target_os = "linux")]
    size: Option<(f32, f32)>,
    #[cfg(target_os = "linux")]
    last_rect: Option<(Point, f32)>,
    #[cfg(target_os = "linux")]
    pub target: Option<rune::DisplayTarget>,
}

#[derive(Default)]
enum Gesture {
    #[default]
    Idle,
    Pressed,
    Moving(Point),
}

impl Floating {
    pub fn restore(&mut self) {
        *self = Self::default();
        match path().and_then(|path| Point::load(&path)) {
            Ok(saved) => self.saved = saved,
            Err(error) => {
                tracing::error!(%error, "Invalid HUD position; using the configured edge")
            }
        }
    }

    pub fn desired(&self) -> Option<Point> {
        match self.gesture {
            Gesture::Moving(point) => Some(point),
            _ => self.saved,
        }
    }

    pub fn cancel(&mut self) {
        self.gesture = Gesture::Idle;
    }

    fn moved(&self, dx: f32, dy: f32) -> bool {
        matches!(self.gesture, Gesture::Moving(_)) || dx.hypot(dy) >= THRESHOLD
    }
}

pub(super) fn gesture(hud: &mut Hud, drag: &mut Drag, tx: &mut Tx) {
    let state = &mut hud.floating;
    if drag.cancelled() {
        state.cancel();
        hud.sync_placement();
        return;
    }
    if drag.phase == Phase::Down {
        state.gesture = Gesture::Pressed;
        drag.set_data_xy([state.center.x, state.center.y]);
        return;
    }
    if matches!(state.gesture, Gesture::Idle) {
        return; // the original take ended
    }
    if !state.moved(drag.dx, drag.dy) {
        if drag.phase == Phase::Up {
            state.cancel();
            radial::open(hud);
        }
        return;
    }

    // A layer-shell implicit grab reports motion in the press surface's
    // coordinates. Rune's dx/dy are cumulative, not per-event increments.
    // On a moving desktop window use the remaining local grab error.
    let point = dragged(state.center, drag);
    state.gesture = Gesture::Moving(point);
    hud.sync_placement();
    tx.instant();
    if drag.phase == Phase::Up {
        let state = &mut hud.floating;
        state.cancel();
        state.saved = Some(state.center);
        if let Err(error) = path().and_then(|path| state.center.save(&path)) {
            tracing::error!(%error, "Cannot remember HUD position");
        }
    }
}

fn dragged(center: Point, drag: &Drag) -> Point {
    #[cfg(target_os = "linux")]
    if crate::linux::session::LinuxSession::detect().is_wayland() {
        let [x, y] = drag.data_xy();
        return Point {
            x: x + drag.dx,
            y: y + drag.dy,
        };
    }
    #[cfg(target_os = "macos")]
    if let Some((screen, _, _, _)) = objc2::MainThreadMarker::new().and_then(super::pointer_screen)
    {
        let mouse = objc2_app_kit::NSEvent::mouseLocation();
        let (x, y) = super::hud_placement::local_rect((mouse.x, mouse.y), screen.frame);
        return Point {
            x: x as f32 + drag.w / 2. - drag.start_x,
            y: y as f32 + drag.h / 2. - drag.start_y,
        };
    }
    Point {
        x: center.x + drag.x - drag.start_x,
        y: center.y + drag.y - drag.start_y,
    }
}

#[cfg(target_os = "linux")]
pub(super) fn edge_layout(position: IndicatorPosition) -> Layout {
    let y = if position == IndicatorPosition::Bottom {
        0.
    } else {
        TOP - WINDOW.1 / 2.
    };
    Layout {
        center: [0., y],
        ..Layout::default()
    }
}

#[cfg(target_os = "linux")]
impl Floating {
    // Primary on Wayland means compositor-chosen, not the first output.
    // Pin a known pointer output for the whole gesture; without that protocol
    // the intersection is safe on every possible compositor-selected output.
    fn measure(&mut self, overlay: &rune::OverlayHandle<Hud>) {
        use rune::{DisplayTarget, NativeDisplayId};
        let displays = rune::displays();
        if self.size.is_none()
            && displays.len() > 1
            && displays
                .iter()
                .any(|d| matches!(d.native_id(), Some(NativeDisplayId::Wayland(_))))
            && let Some(name) = crate::linux::pointer_output::under_pointer()
            && let Some(id) = displays
                .iter()
                .find(|d| d.name.as_ref() == Some(&name))
                .and_then(|d| d.native_id())
        {
            self.target = Some(DisplayTarget::Native(id));
        }
        if let Some(DisplayTarget::Native(id)) = &self.target
            && !displays.iter().any(|d| d.native_id().as_ref() == Some(id))
        {
            self.target = None;
        }
        let size = displays
            .iter()
            .filter(|d| match &self.target {
                Some(DisplayTarget::Native(id)) => d.native_id().as_ref() == Some(id),
                _ => true,
            })
            .map(|d| {
                (
                    (d.size.0 as f64 / d.scale) as f32,
                    (d.size.1 as f64 / d.scale) as f32,
                )
            })
            .filter(|&(w, h)| w > 0. && h > 0.)
            .reduce(|(w, h), (x, y)| (w.min(x), h.min(y)));
        if self.size.is_none() || self.size != size {
            overlay.set_display(self.target.clone().unwrap_or_else(super::display));
        }
        if size.is_none() && self.saved.is_some() {
            tracing::error!("HUD display size unavailable; returning to configured edge");
        }
        self.size = size;
    }
}

#[cfg(target_os = "linux")]
impl super::HudSender {
    pub(crate) fn display_changed(&self) {
        self.overlay.update(|hud, _| {
            hud.floating.cancel();
            hud.floating.size = None;
            hud.floating.target = None;
            hud.floating.last_rect = None;
            hud.clear_placement();
            hud.sync_placement();
        });
    }
}

#[cfg(target_os = "linux")]
impl Hud {
    pub(super) fn place_linux(
        &mut self,
        overlay: &rune::OverlayHandle<Hud>,
        position: IndicatorPosition,
    ) {
        use super::{HudPresence, NOTICE_GAP, Spot, dock, plate_height, set_notice};
        let HudPresence::Shown { edge_placed } = &mut self.presence else {
            return;
        };
        let state = &mut self.floating;
        if state.size.is_none() {
            state.measure(overlay);
        }
        let (width, height) = WINDOW;
        if let (Some(point), Some(size)) = (state.desired(), state.size) {
            let point = point.clamp(size);
            let y = (point.y - height / 2.).clamp(0., (size.1 - height).max(0.));
            if state.last_rect == Some((point, y)) {
                return;
            }
            state.last_rect = Some((point, y));
            dock::release();
            *edge_placed = None;
            state.center = point;
            self.layout = Layout {
                center: [0., point.y - y - height / 2.],
                ..Layout::default()
            };
            overlay.set_placement(Some(rune::OverlayPlacement::Rect {
                x: point.x - width / 2.,
                y,
                width,
                height,
            }));
            let below = point.y <= size.1 / 2.;
            let gap = plate_height() / 2. + NOTICE_GAP;
            set_notice(Spot::Global {
                x: point.x,
                y: point.y + if below { gap } else { -gap },
                below,
            });
            return;
        }
        state.last_rect = None;
        let (edge, margin) = dock::edge_margin(position);
        self.layout = edge_layout(position);
        if *edge_placed != Some((position, margin)) {
            overlay.set_placement(None);
            overlay.place(edge, margin);
            *edge_placed = Some((position, margin));
        }
        let depth = margin + height / 2. + self.layout.center[1];
        if let Some((w, h)) = state.size {
            state.center = Point {
                x: w / 2.,
                y: if position == IndicatorPosition::Bottom {
                    h - depth
                } else {
                    depth
                },
            };
        }
        set_notice(Spot::Edge(edge, depth + plate_height() / 2. + NOTICE_GAP));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    #[test]
    fn the_visible_plate_not_the_transparent_window_gets_the_six_point_gap() {
        let layout = edge_layout(IndicatorPosition::Top);
        let y = WINDOW.1 / 2. + layout.signal_center()[1];
        assert_eq!(y - super::super::plate_height() / 2., 6.);
        assert_eq!(edge_layout(IndicatorPosition::Bottom), Layout::default());
    }

    #[test]
    fn threshold_is_radial_and_latches_until_cancel() {
        let mut f = Floating {
            gesture: Gesture::Pressed,
            ..Default::default()
        };
        assert!(!f.moved(5.99, 0.));
        assert!(f.moved(0., -6.));
        assert!(f.moved(4., 5.));
        f.gesture = Gesture::Moving(Point::default());
        assert!(f.moved(0., 0.));
        f.cancel();
        assert!(!f.moved(0., 0.));
    }

    #[test]
    fn corrupt_state_repaired_by_drop_and_clamped_without_losing_intent() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("position");
        assert_eq!(Point::load(&file).unwrap(), None);
        std::fs::write(&file, b"{").unwrap();
        assert!(Point::load(&file).is_err());
        let chosen = Point { x: 1350., y: 853. };
        chosen.save(&file).unwrap();
        let loaded = Point::load(&file).unwrap().unwrap();
        assert_eq!(
            loaded.clamp((800., 600.)),
            Point {
                x: 800. - WINDOW.0 / 2.,
                y: 563.
            }
        );
        assert_eq!(loaded.clamp((100., 60.)), Point { x: 50., y: 30. });
        assert_eq!(loaded.clamp((1600., 900.)), chosen);
        assert_eq!(
            Point { x: -500., y: -50. }.clamp((800., 600.)),
            Point {
                x: WINDOW.0 / 2.,
                y: TOP
            }
        );
    }
}

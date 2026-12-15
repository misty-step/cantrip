//! A dictation can be editing while the next one is still transcribing.
//! Each request batch lends its readout to the live HUD only for the lifetime
//! of that batch. No timer, queued notice, or archive entry to clear later.
use std::sync::Mutex;
use std::thread::{ThreadId, current};

use crate::dictation::indicator::{DotFrame, IndicatorModel, Readout};

#[cfg(target_os = "macos")]
thread_local! {
    static JOB: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

#[cfg(target_os = "macos")]
pub(crate) fn job(id: u64) -> impl Drop {
    struct Restore(Option<u64>);
    impl Drop for Restore {
        fn drop(&mut self) {
            JOB.set(self.0);
        }
    }
    Restore(JOB.replace(Some(id)))
}

struct Active {
    owner: ThreadId,
    job: Option<u64>,
    stage: Readout,
    glyphs: [f32; 4],
}

static ACTIVE: Mutex<Vec<Active>> = Mutex::new(Vec::new());

pub(crate) struct Batch(ThreadId);

impl Drop for Batch {
    fn drop(&mut self) {
        ACTIVE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|batch| batch.owner != self.0);
    }
}

pub(crate) fn show(stage: Readout, first: usize, last: usize, total: usize) -> Batch {
    let owner = current().id();
    ACTIVE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Active {
            owner,
            #[cfg(target_os = "macos")]
            job: JOB.get(),
            #[cfg(not(target_os = "macos"))]
            job: None,
            stage,
            glyphs: glyphs(first, last, total),
        });
    Batch(owner)
}

/// Six four-bit atlas indices fit exactly in each float's 24 significant bits.
/// Pass the count separately so zeroes in the string remain visible.
pub(super) fn glyphs(first: usize, last: usize, total: usize) -> [f32; 4] {
    let range = if first == last || total > 9_999 {
        format!("{last}/{total}")
    } else {
        format!("{first}-{last}/{total}")
    };
    // Never truncate a count or draw past the edges of the overlay.
    if range.len() > 15 {
        return [0.; 4];
    }
    let mut slots = [0u32; 4];
    for (i, ch) in range.bytes().enumerate() {
        let index = match ch {
            b'-' => 11,
            b'/' => 12,
            _ => ch - b'0',
        };
        slots[i / 6] |= u32::from(index) << (4 * (i % 6));
    }
    slots[3] = range.len() as u32;
    slots.map(|value| value as f32)
}

/// Sample only for the live compositor. Previews and gallery animations
/// have their own synthetic jobs and must never pick up a worker's count.
pub(super) fn step(
    model: &mut IndicatorModel,
    now: std::time::Instant,
    dt: f32,
    reduce: bool,
) -> DotFrame {
    let mut frame = model.step(now, dt, reduce);
    if let Some((id, single)) = model.working_job()
        && let Ok(active) = ACTIVE.try_lock()
    {
        // Linux and Windows assign UI IDs separately from their workers.
        // Omit ambiguous progress rather than attributing it to a newer take.
        let batch = active.iter().find(|batch| match batch.job {
            Some(job) => id == job && frame.readout == batch.stage,
            None => !cfg!(target_os = "macos") && single && active.len() == 1,
        });
        if let Some(batch) = batch {
            frame.readout = batch.stage;
            frame.parts = batch.glyphs;
        }
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_hud::{DotUniforms, HudEvent, Layout, Target, dot_scope::Tuning};
    use std::time::Instant;

    #[test]
    fn multipart_figures_cover_each_digit_and_partial_batches() {
        let decode = |data: [f32; 4]| -> String {
            (0..data[3] as usize)
                .map(|i| {
                    let index = ((data[i / 6] as u32 >> (4 * (i % 6))) & 15) as usize;
                    "0123456789:–/".chars().nth(index).unwrap()
                })
                .collect()
        };
        assert_eq!(decode(glyphs(1, 3, 12)), "1–3/12");
        assert_eq!(decode(glyphs(10, 12, 12)), "10–12/12");
        assert_eq!(decode(glyphs(13, 13, 13)), "13/13");
        assert_eq!(decode(glyphs(4567, 4569, 8890)), "4567–4569/8890");
        assert_eq!(decode(glyphs(10000, 10002, 10002)), "10002/10002");
    }

    #[test]
    fn parts_are_borrowed_only_during_the_matching_active_job() {
        for reduce in [false, true] {
            let now = Instant::now();
            let mut model = IndicatorModel::new(Tuning::default(), now);
            #[cfg(target_os = "macos")]
            let _job = job(17);
            model.handle(HudEvent::Submitted { job_id: 17 }, now, reduce);
            let batch = show(Readout::Transcribing, 10, 12, 13);
            let frame = step(&mut model, now, 0.016, reduce);
            let target = Target::whole((640, 256), 2.);
            let uniforms = DotUniforms::new(&frame, Layout::default(), target);
            assert_eq!(uniforms.wing, glyphs(10, 12, 13));
            let below_camera = Layout {
                island: Some(super::super::hud_placement::Island::default()),
                ..Layout::default()
            };
            let notch = DotUniforms::new(&frame, below_camera, target);
            assert_eq!(notch.wing, uniforms.wing);
            assert_eq!(notch.field[1], uniforms.field[1]);
            assert_eq!(uniforms.ears[3], -1.);
            assert_eq!(uniforms.field[0] < 0., reduce);
            let glass = DotUniforms::new_with_hud(&frame, Layout::default(), target, true, 0.);
            assert_eq!(glass.wing, [0.; 4]);
            drop(batch);
            assert_eq!(step(&mut model, now, 0.016, reduce).parts, [0.; 4]);
            model.handle(HudEvent::Processing { job_id: 17 }, now, reduce);
            let _edit = show(Readout::Editing, 13, 13, 13);
            let editing = step(&mut model, now, 0.016, reduce);
            assert_eq!(editing.readout, Readout::Editing);
            assert_eq!(editing.parts, glyphs(13, 13, 13));
            model.handle(HudEvent::Started, now, reduce);
            assert_eq!(step(&mut model, now, 0.016, reduce).parts, [0.; 4]);
            model.handle(HudEvent::Submitted { job_id: 18 }, now, reduce);
            assert_eq!(step(&mut model, now, 0.016, reduce).parts, [0.; 4]);
            model.handle(HudEvent::Reset, now, reduce);
            assert_eq!(step(&mut model, now, 0.016, reduce).parts, [0.; 4]);
        }
    }
}

//! A read-only strip of recorded time in retained History, oldest day first.
use super::*;
use crate::history::HistoryRetention;

pub(super) fn activity(ui: &Ui, p: Paint) -> Option<El> {
    let data = &ui.history.activity;
    let retention = ui.settings.history_retention;
    let peak = data.audio_ms.iter().copied().max().filter(|v| *v > 0)?;
    let period = match retention {
        HistoryRetention::Off => return None,
        HistoryRetention::Day => tr("24 hours"),
        _ => tr("Last 7 days"),
    };
    let total = data.audio_ms.into_iter().fold(0, u64::saturating_add);
    let mut bars = row().key("days").items_end().gap(4.).h(28.);
    let mut labels = Vec::new();
    for (index, ms) in data.audio_ms.into_iter().enumerate() {
        let ago = 6 - index as i64;
        // Don't draw six apparently silent days when only 24 hours are kept.
        if retention == HistoryRetention::Day && ago > 1 && ms == 0 {
            continue;
        }
        let name = match ago {
            0 => tr("Today"),
            1 => tr("Yesterday"),
            // 1970-01-01 was Thursday. The calendar numbers Sunday as zero.
            _ => crate::calendar_menu::weekday_name((data.today - ago + 4).rem_euclid(7) as usize),
        };
        labels.push(format!("{name} {}", minutes(ms)));
        let ink = if ago == 0 { p.accent() } else { p.muted() };
        let mut column = col().key(format!("day-{index}")).gap(4.).a11y_hidden();
        if ms == 0 {
            column = column.child(el().key("base").size(8., p.hair).fill(p.faint()));
        } else {
            for step in 0..steps(ms, peak) {
                column = column.child(el().key(format!("step-{step}")).size(8., 4.).fill(ink));
            }
        }
        bars = bars.child(column);
    }
    Some(
        row()
            .key("cantrip-activity")
            .min_h(56.)
            .center_y()
            .gap(16.)
            .child(
                col()
                    .key("copy")
                    .grow(1.)
                    .shrink()
                    .gap(4.)
                    .child(
                        text(tr("Recent activity"))
                            .key("title")
                            .font(p.k.ty.body_medium)
                            .color(p.text())
                            .wrap(),
                    )
                    .child(
                        text(format!("{} · {period}", tr("History")))
                            .key("source")
                            .font(DESCRIPTION)
                            .color(p.muted())
                            .wrap(),
                    ),
            )
            .child(
                text(minutes(total))
                    .key("minutes")
                    .font(p.tabular(controls::DISPLAY.mono()))
                    .color(p.text()),
            )
            .child(bars.role("img").label(labels.join(", "))),
    )
}

fn minutes(ms: u64) -> String {
    let n = match ms {
        1..60_000 => "<1".to_owned(),
        _ => (ms.saturating_add(30_000) / 60_000).to_string(),
    };
    tr_fill("{} min", &n)
}

fn steps(ms: u64, peak: u64) -> u8 {
    (4. * ms as f64 / peak as f64).round().max(1.) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_a_brief_recording_leaves_a_mark() {
        assert_eq!(steps(1, 120_000), 1);
        assert_eq!(steps(60_000, 120_000), 2);
        assert_eq!(steps(u64::MAX, u64::MAX), 4);
        assert_eq!(minutes(59_999), tr_fill("{} min", "<1"));
        assert_eq!(minutes(60_000), tr_fill("{} min", "1"));
    }
}

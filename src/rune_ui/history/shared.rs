use super::*;
use crate::cantrip::account::phone::{self as inbox, Key, Note};
use rune::el;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Library {
    pub notes: Arc<[Note]>,
    pub picked: Option<Key>,
    copied: Option<(Key, usize)>,
}

impl Library {
    pub(super) fn matching(&self, query: &str) -> impl Iterator<Item = &Note> {
        let terms: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
        self.notes.iter().filter(move |note| note.matches(&terms))
    }

    pub(super) fn poll(&mut self) -> bool {
        let next = inbox::snapshot();
        if Arc::ptr_eq(&self.notes, &next) {
            return false;
        }
        self.notes = next;
        if self
            .picked
            .is_some_and(|k| !self.notes.iter().any(|n| n.key == k))
        {
            self.picked = None;
        }
        self.copied = None;
        true
    }
}

pub(super) fn item(ui: &Ui, p: Paint, index: usize, note: &Note) -> El {
    let key = note.key;
    let selected = ui.history.shared.picked == Some(key);
    ld::item_with_press(
        p,
        Item {
            key: format!("history-iphone-{index}"),
            title: note.title.clone(),
            meta: note.source.as_deref().unwrap_or(tr("Shared")).to_owned(),
            meta_ink: None,
            time: event_age(note.timestamp),
            hover: vec![],
            selected,
        },
        move |el| {
            crate::rune_ui::lists::select_at_once(el, selected, move |ui: &mut Ui| {
                #[cfg(all(target_os = "macos", hex_capture))]
                {
                    ui.captures.confirm_trash = None;
                    ui.history.unified.clear_pick();
                }
                ui.history.selected = None;
                ui.history.selection.clear();
                ui.history.delete_armed = None;
                ui.history.shared.picked = Some(key);
            })
        },
    )
}

pub(super) fn detail(ui: &Ui, p: Paint, note: &Note) -> El {
    let key = note.key;
    let mut body = col().gap(16.0);
    if let Some(summary) = &note.summary {
        body = body.child(
            col()
                .key("shared-summary")
                .gap(4.0)
                .child(ld::meta_text(p, tr("Summary")))
                .child(
                    text(summary.clone())
                        .key("words")
                        .font(p.k.ty.body)
                        .color(p.text())
                        .wrap(),
                ),
        );
    }
    for (i, version) in note.versions.iter().enumerate() {
        let glyph = if ui.history.shared.copied == Some((key, i)) {
            p.k.glyph.check_small
        } else {
            ld::COPY_ICON
        };
        let copy = ld::ghost_icon(
            p,
            &format!("phone-copy-{i}"),
            glyph,
            tr("Copy"),
            move |ui, tx| {
                if !ui.history.audio_copy_pending()
                    && let Some(text) = inbox::resolve(key, i)
                {
                    tx.copy(text);
                    ui.history.shared.copied = Some((key, i));
                    ui.history.copied = None;
                    ui.history.audio = None;
                }
            },
        );
        body = body.child(
            col()
                .key(format!("version-{i}"))
                .gap(4.0)
                .child(
                    row()
                        .center_y()
                        .child(ld::meta_text(p, &version.label))
                        .child(el().grow(1.))
                        .child(copy),
                )
                .child(
                    text(version.text.clone())
                        .key("words")
                        .font(p.k.ty.body)
                        .color(p.text())
                        .wrap(),
                ),
        );
    }
    let id = note.id.clone();
    let audio = button(
        p,
        "phone-recording",
        tr("Recording"),
        ButtonKind::Secondary,
        move |ui, _| {
            if ui.live() && inbox::snapshot().iter().any(|n| n.key == key) {
                crate::cantrip::account::open_note(&id);
            }
        },
    );
    col()
        .key("phone-detail")
        .grow(1.)
        .shrink()
        .child(ld::card_header(
            ld::card_title(p, &note.title),
            vec![
                ld::meta_text(p, note.source.as_deref().unwrap_or(tr("Shared")))
                    .key("phone-source"),
                ld::meta_text(p, &event_age(note.timestamp)).key("phone-age"),
            ],
            vec![audio],
        ))
        .child(ld::card_scroll(p, "detail-scroll", body))
}

/// Keep shared originals in recording order without ever putting them in
/// History's store or local delete, retranscribe, or range-selection paths.
pub(super) fn list(ui: &Ui, p: Paint) -> (El, Option<El>) {
    enum Source<'a> {
        Local(&'a HistoryEntry),
        Shared(&'a Note),
    }
    let pane = &ui.history;
    let mut list = col().key("history-list").label(tr("History"));
    let mut rows: Vec<_> = pane
        .entries
        .iter()
        .map(|e| (e.timestamp_ms, Source::Local(e), pane.is_selected(e.id)))
        .collect();
    if !pane.shared.notes.is_empty() {
        rows.extend(
            pane.shared
                .matching(&pane.search.text)
                .map(|n| (n.timestamp, Source::Shared(n), false)),
        );
        rows.sort_by_key(|r| std::cmp::Reverse(r.0));
    }
    let count = rows.len();
    let mut rows = rows.into_iter().enumerate().peekable();
    let mut selected_above = false;
    let mut shared_detail = None;
    while let Some((index, (_, source, selected))) = rows.next() {
        let entry = match source {
            Source::Shared(note) => {
                if Some(note.key) == pane.shared.picked {
                    shared_detail = Some(detail(ui, p, note));
                }
                list = list.child(item(ui, p, index, note).position_in_set(index + 1, count));
                selected_above = false;
                continue;
            }
            Source::Local(entry) => entry,
        };
        let id = entry.id;
        let (title, meta, meta_ink) = entry_list_fields(entry, p);
        let primary = pane.selected == Some(id);
        let selected_below = rows.peek().is_some_and(|(_, (_, _, selected))| *selected);
        list = list.child(
            ld::item_with_press(
                p,
                Item {
                    key: format!("history-entry{id}"),
                    title,
                    meta,
                    meta_ink,
                    time: event_age(entry.timestamp_ms),
                    hover: row_copy_actions(ui, p, entry),
                    selected,
                },
                move |row| {
                    let row = if selected && (selected_above || selected_below) {
                        let top = if selected_above { 0.0 } else { p.k.radius.md };
                        let bottom = if selected_below { 0.0 } else { p.k.radius.md };
                        row.corners([top, top, bottom, bottom])
                    } else {
                        row
                    };
                    selection::gesture(row, id, primary)
                },
            )
            .position_in_set(index + 1, count),
        );
        selected_above = selected;
    }

    (list, shared_detail)
}

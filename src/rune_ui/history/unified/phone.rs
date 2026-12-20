use super::*;
use crate::cantrip::account::phone::{self as inbox, Key, Note};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Library {
    pub notes: Arc<[Note]>,
    pub picked: Option<Key>,
    copied: Option<(Key, usize)>,
}

impl Library {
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
    let selected = ui.history.unified.phone.picked == Some(key);
    ld::item_with_press(
        p,
        Item {
            key: format!("history-iphone-{index}"),
            title: note.title.clone(),
            meta: "iPhone".to_owned(),
            meta_ink: None,
            time: event_age(note.timestamp),
            hover: vec![],
            selected,
        },
        move |el| {
            crate::rune_ui::lists::select_at_once(el, selected, move |ui: &mut Ui| {
                ui.captures.confirm_trash = None;
                ui.history.selected = None;
                ui.history.selection.clear();
                ui.history.delete_armed = None;
                ui.history.unified.picked = None;
                ui.history.unified.phone.picked = Some(key);
            })
        },
    )
}

pub(super) fn detail(ui: &Ui, p: Paint, note: &Note) -> El {
    let key = note.key;
    let mut body = col().gap(16.0);
    for (i, version) in note.versions.iter().enumerate() {
        let glyph = if ui.history.unified.phone.copied == Some((key, i)) {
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
                    ui.history.unified.phone.copied = Some((key, i));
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
        move |_, _| crate::cantrip::account::open_note(&id),
    );
    col()
        .key("phone-detail")
        .grow(1.)
        .shrink()
        .child(ld::card_header(
            ld::card_title(p, &note.title),
            vec![
                ld::meta_text(p, "iPhone").key("phone-source"),
                ld::meta_text(p, &event_age(note.timestamp)).key("phone-age"),
            ],
            vec![audio],
        ))
        .child(ld::card_scroll(p, "detail-scroll", body))
}

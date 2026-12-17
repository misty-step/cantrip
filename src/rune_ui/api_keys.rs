//! Provider setup has no text field. The window, accessibility tree, undo
//! stack and fixture snapshots only ever receive non-secret status codes.

use super::controls::{self, ButtonKind, METRICS, ModalWidth, Paint};
use super::{Modal, Ui, lists::row_button};
use crate::cantrip::{
    catalog::Provider,
    health,
    secrets::setup::{self, ImportError},
};
use crate::desktop::i18n::{tr, tr_fill};
use rune::{El, Tx, col, row, text};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

type Outcome = Result<(), ImportError>;

#[derive(Default)]
pub(super) struct State {
    pending: Option<(Provider, Receiver<Outcome>)>,
    result: Option<(Provider, Outcome)>,
    link_failed: Option<Provider>,
}

pub(super) fn entry(p: Paint, key: &str) -> El {
    row_button(p, key, tr("API keys"), ButtonKind::Secondary, |ui, _| {
        open(ui)
    })
}

pub(super) fn open(ui: &mut Ui) {
    ui.open_modal(Modal::ApiKeys);
    ui.api_keys.result = None;
    ui.api_keys.link_failed = None;
}

fn close(ui: &mut Ui) {
    ui.close_modal_if(Modal::ApiKeys);
}

fn save(ui: &mut Ui, tx: &mut Tx, provider: Provider) {
    if !ui.live() || ui.api_keys.pending.is_some() {
        return;
    }
    let (send, recv) = mpsc::channel();
    ui.api_keys.result = None;
    ui.api_keys.link_failed = None;
    ui.api_keys.pending = Some((provider, recv));
    // A clipboard read may wait for another process, or Keychain could
    // need permission. Keep the window responsive even after dismissal.
    let _ = std::thread::Builder::new()
        .name("save-api-key".into())
        .spawn(move || {
            let _ = send.send(setup::import(provider));
        });
    tx.wake_after(Duration::ZERO);
}

pub(super) fn poll(ui: &mut Ui, tx: &mut Tx) -> bool {
    let Some((provider, recv)) = &ui.api_keys.pending else {
        return false;
    };
    let outcome = match recv.try_recv() {
        Ok(result) => result,
        Err(TryRecvError::Empty) => {
            tx.wake_after(Duration::from_millis(80));
            return false;
        }
        Err(TryRecvError::Disconnected) => Err(ImportError::Storage),
    };
    ui.api_keys.result = Some((*provider, outcome));
    ui.api_keys.pending = None;
    true
}

fn provider_row(ui: &Ui, p: Paint, provider: Provider, present: bool) -> El {
    let (id, name, site, url) = match provider {
        Provider::Gemini => (
            "gemini",
            "Gemini",
            "Google AI Studio",
            "https://aistudio.google.com/apikey",
        ),
        Provider::OpenRouter => (
            "openrouter",
            "OpenRouter",
            "OpenRouter",
            "https://openrouter.ai/settings/keys",
        ),
    };
    let state = &ui.api_keys;
    let locked = ui.live() && setup::from_environment(provider);
    let saving = state
        .pending
        .as_ref()
        .is_some_and(|(active, _)| provider == *active);
    let limited =
        provider == Provider::OpenRouter && ui.live() && health::openrouter_limit_reached();
    let managed = || tr_fill("Set by {}", setup::env_name(provider));
    let (status, tone) = if saving {
        (tr("Saving…").into(), p.muted())
    } else if state.link_failed == Some(provider) {
        (url.to_owned(), p.warning())
    } else if let Some((_, result)) = state.result.filter(|(active, _)| provider == *active) {
        match result {
            Ok(()) => (tr("Saved").into(), p.text()),
            Err(ImportError::Environment) => (managed(), p.warning()),
            Err(ImportError::Clipboard) => (
                tr_fill("Copy a {} API key and try again.", name),
                p.warning(),
            ),
            Err(ImportError::Storage) => {
                (tr("Couldn’t save the key. Try again.").into(), p.warning())
            }
        }
    } else if locked {
        (managed(), p.muted())
    } else if present {
        (tr("Key found").into(), p.muted())
    } else {
        (tr("No key found").into(), p.muted())
    };
    let action = if present {
        tr("Paste and replace")
    } else {
        tr("Paste and save")
    };
    col()
        .key(id)
        .px(METRICS.row_px)
        .py(16.)
        .gap(12.)
        .child(
            row()
                .key("heading")
                .center_y()
                .gap(12.)
                .child(
                    text(name)
                        .key("name")
                        .font(p.strong())
                        .color(p.text())
                        .grow(1.),
                )
                .child(
                    text(status)
                        .key("status")
                        .role("status")
                        .font(p.description())
                        .color(tone)
                        .shrink()
                        .wrap(),
                ),
        )
        .children(limited.then(|| {
            text(tr("Key spending limit reached"))
                .key("limit")
                .role("status")
                .font(p.description())
                .color(p.warning())
                .wrap()
        }))
        .child(
            row()
                .key("actions")
                .center_y()
                .gap(8.)
                .child(controls::button(
                    p,
                    &format!("{id}-get"),
                    &tr_fill("{} keys", site),
                    ButtonKind::Secondary,
                    move |ui, _| {
                        if ui.live() {
                            ui.api_keys.link_failed =
                                crate::desktop::opencode_catalog::open_url(url)
                                    .err()
                                    .map(|_| provider);
                        }
                    },
                ))
                .child(rune::el().key("space").grow(1.))
                .children((!locked).then(|| {
                    controls::button_enabled(
                        p,
                        &format!("{id}-save"),
                        action,
                        ButtonKind::Secondary,
                        state.pending.is_none(),
                        move |ui, tx| save(ui, tx, provider),
                    )
                    .label(format!("{name} · {action}"))
                })),
        )
}

pub(super) fn modal(ui: &Ui, p: Paint) -> [El; 2] {
    let keys = ui.cantrip_keys();
    let title = tr("API keys");
    let hint = if ui.platform.caps.os == super::platform::Os::Macos {
        tr("Copy a key from your provider, then paste it below to save it in Keychain.")
    } else {
        tr(
            "Copy a key from your provider, then paste it below to save it in a private file on this device.",
        )
    };
    let panel = controls::modal_panel_under(
        p,
        "api-keys-sheet",
        title,
        controls::modal_header(p, title, hint, None),
        ModalWidth::Medium,
        vec![controls::modal_scroll_body(
            p,
            "api-keys-body",
            vec![
                controls::card(
                    p,
                    "providers",
                    vec![
                        provider_row(ui, p, Provider::Gemini, keys.gemini_ok),
                        provider_row(ui, p, Provider::OpenRouter, keys.openrouter_ok),
                    ],
                ),
                text(tr("Saving a key doesn’t test it or change cloud access."))
                    .key("privacy")
                    .mx(METRICS.row_px)
                    .font(p.description())
                    .color(p.muted())
                    .wrap(),
            ],
        )],
        vec![controls::button(
            p,
            "api-keys-done",
            tr("Done"),
            ButtonKind::Primary,
            |ui, _| close(ui),
        )],
    );
    controls::modal_sheet(p, "api-keys", panel, close)
}

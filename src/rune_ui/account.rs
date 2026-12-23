//! Linux account sheet. Only the Rust client owns credentials and pairing
//! material; the window receives display data, never a provider key.
use super::controls::{
    self,
    ButtonKind::{Danger, Primary, Secondary},
    METRICS, ModalWidth, Paint, button, button_enabled, setting_row,
};
use super::{Modal, Ui, lists::small_button};
use crate::desktop::i18n::{tr, tr_fill};
use rune::{El, Shape, TextEdit, Tx, canvas, el, row, text};
use rune_kit::TextInput;
use serde::Deserialize;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

#[derive(Default, Deserialize)]
#[serde(default)]
struct View {
    enrolled: bool,
    device: String,
    devices: Vec<String>,
    keys: Vec<String>,
    send: String,
    used: u64,
    limit: u64,
    words: u64,
    code: Option<String>,
    /// The member that is a sign-in key rather than a device.
    signin: Option<String>,
    /// A sign-in key just created. Shown once and never stored here.
    key: Option<String>,
    fingerprint: Option<String>,
    joining: bool,
}

impl View {
    fn waiting(&self) -> bool {
        self.joining || self.code.is_some() && self.fingerprint.is_none()
    }
}

struct Confirmation {
    op: &'static str,
    arg: String,
    action: &'static str,
    consequence: String,
}

struct Pending {
    op: &'static str,
    result: Receiver<Result<View, String>>,
}

#[derive(Default)]
pub(super) struct State {
    view: View,
    pending: Option<Pending>,
    check_at: Option<Instant>,
    problem: Option<String>,
    confirmation: Option<Confirmation>,
    input: TextEdit,
    copied: bool,
    creating: bool,
}

pub(super) fn open(ui: &mut Ui) {
    ui.open_modal(Modal::Account);
    send(ui, "local", "");
}

fn close(ui: &mut Ui) {
    ui.close_modal_if(Modal::Account);
}

fn send(ui: &mut Ui, op: &'static str, arg: &str) {
    if !ui.live() || ui.account.pending.is_some() {
        return;
    }
    let arg = arg.to_owned();
    ui.account.problem = None;
    ui.account.confirmation = None;
    ui.account.check_at = None;
    let (tx, result) = mpsc::channel();
    ui.account.pending = Some(Pending { op, result });
    let _ = std::thread::Builder::new()
        .name("account-request".into())
        .spawn(move || {
            let response = crate::cantrip::account::run(op, &arg)
                .and_then(|v| serde_json::from_value(v).map_err(|_| tr("Try again").to_owned()));
            let _ = tx.send(response);
        });
}

pub(super) fn poll(ui: &mut Ui, tx: &mut Tx) -> bool {
    if !ui.is_modal(Modal::Account) || !ui.live() {
        return false;
    }
    if let Some(at) = ui.account.check_at {
        let delay = at.saturating_duration_since(Instant::now());
        if !delay.is_zero() {
            tx.wake_after(delay);
            return false;
        }
        send(ui, "status", "");
    }
    let s = &mut ui.account;
    let Some(pending) = &s.pending else {
        return false;
    };
    let answer = match pending.result.try_recv() {
        Ok(result) => result,
        Err(TryRecvError::Disconnected) => Err(tr("Try again").to_owned()),
        Err(TryRecvError::Empty) => {
            tx.wake_after(Duration::from_millis(80));
            return false;
        }
    };
    let op = pending.op;
    s.pending = None;
    match answer {
        Err(message) => s.problem = Some(message),
        Ok(view) => {
            if s.view.code != view.code || s.view.key != view.key {
                s.copied = false;
            }
            if op == "pair" || view.enrolled {
                s.creating = false;
                s.input = TextEdit::default();
            }
            s.view = view;
            if op == "local" && s.view.enrolled {
                send(ui, "status", "");
                tx.wake_after(Duration::ZERO);
            } else if s.view.waiting() {
                let delay = Duration::from_secs(1);
                s.check_at = Some(Instant::now() + delay);
                tx.wake_after(delay);
            }
        }
    }
    true
}

fn ask(ui: &mut Ui, op: &'static str, arg: &str, action: &'static str, consequence: String) {
    if ui.account.pending.is_none() {
        ui.account.confirmation = Some(Confirmation {
            op,
            arg: arg.to_owned(),
            action,
            consequence,
        });
    }
}

fn message(p: Paint, key: &str, value: &str) -> El {
    text(value)
        .key(key)
        .font(p.k.ty.body)
        .color(p.text())
        .mx(METRICS.row_px)
        .wrap()
}

fn submit(ui: &mut Ui, _: &mut Tx) {
    let code = ui.account.input.text.trim().to_owned();
    if ui.account.creating {
        send(ui, "create", &code);
    } else if !code.is_empty() {
        send(ui, "pair", &code);
    }
}

fn setup(ui: &Ui, p: Paint) -> Vec<El> {
    let state = &ui.account;
    let label = if state.creating {
        tr("Private invitation")
    } else {
        tr("Sign-in key or pairing code")
    };
    let field = TextInput::new(&state.input)
        .placeholder(label)
        .label(label)
        .width(None)
        .large()
        .secure()
        .spellcheck(false)
        .on_edit(|ui: &mut Ui| &mut ui.account.input)
        .on_submit(submit)
        .build(p.k)
        .key("pair-code")
        .grow(1.)
        .shrink();
    if state.creating {
        return vec![row().key("invitation").mx(METRICS.row_px).child(field)];
    }
    let join = button_enabled(
        p,
        "join-account",
        tr("Join"),
        Primary,
        state.pending.is_none() && !state.input.text.trim().is_empty(),
        submit,
    );
    vec![
        message(
            p,
            "instructions",
            tr("Paste your sign-in key, or a code from Account → Add device."),
        ),
        row()
            .key("join")
            .mx(METRICS.row_px)
            .center_y()
            .gap(8.)
            .child(field)
            .child(join),
    ]
}

/// Four clear modules on all sides; always dark ink on paper, even in dark mode.
fn qr(code: &str, label: &str) -> Option<El> {
    let qr = qrcode::QrCode::new(code).ok()?;
    let colors = &super::cantrip_theme::kit(false).c;
    let width = qr.width();
    const QUIET: usize = 4;
    const MODULE: f32 = 4.;
    let side = (width + 2 * QUIET) as f32 * MODULE;
    let mut shape = Shape::new().rect([0., 0., side, side], colors.layer_01);
    for y in 0..width {
        for x in 0..width {
            if qr[(x, y)] == qrcode::Color::Dark {
                shape = shape.rect(
                    [
                        (x + QUIET) as f32 * MODULE,
                        (y + QUIET) as f32 * MODULE,
                        MODULE,
                        MODULE,
                    ],
                    colors.text_base,
                );
            }
        }
    }
    Some(canvas(shape).key("pair-qr").size(side, side).label(label))
}

fn pairing(s: &State, p: Paint) -> Vec<El> {
    let mut body = controls::raised(p, "pairing").py(16.).center().gap(12.);
    if let Some(fingerprint) = &s.view.fingerprint {
        body = body
            .child(message(
                p,
                "match",
                tr("Approve only if both devices show the same fingerprint."),
            ))
            .child(
                text(fingerprint)
                    .key("fingerprint")
                    .font(p.display())
                    .color(p.text()),
            );
        if s.view.joining {
            body = body.child(message(
                p,
                "waiting",
                tr("Waiting for approval on the other device…"),
            ));
        } else {
            let proof = fingerprint.clone();
            body = body.child(button_enabled(
                p,
                "approve",
                tr("Codes match · approve"),
                Primary,
                s.pending.is_none(),
                move |ui, _| send(ui, "approve", &proof),
            ));
        }
    } else if let Some(code) = &s.view.code {
        let value = code.clone();
        body = body
            .child(message(
                p,
                "scan",
                tr("Scan or paste this code within five minutes."),
            ))
            .children(qr(code, tr("Pairing code")))
            .child(button(
                p,
                "copy-code",
                if s.copied {
                    tr("Copied")
                } else {
                    tr("Copy pairing code")
                },
                Secondary,
                move |ui, tx| {
                    if ui.live() {
                        tx.copy(value.clone());
                        ui.account.copied = true;
                    }
                },
            ));
    }
    vec![body]
}

/// Shown once, to save. The same picture signs in a phone.
fn sign_in_key(s: &State, key: &str, p: Paint) -> Vec<El> {
    let value = key.to_owned();
    let body = controls::raised(p, "sign-in-key")
        .py(16.)
        .center()
        .gap(12.)
        .child(message(
            p,
            "keep",
            tr("Save this key in your password manager. Anyone who has it can join your account."),
        ))
        .children(qr(key, tr("Sign-in key")))
        .child(button(
            p,
            "copy-key",
            if s.copied {
                tr("Copied")
            } else {
                tr("Copy sign-in key")
            },
            Primary,
            move |ui, tx| {
                if ui.live() {
                    tx.copy(value.clone());
                    ui.account.copied = true;
                }
            },
        ));
    vec![body]
}

fn enrolled(s: &State, p: Paint) -> Vec<El> {
    let view = &s.view;
    let mut devices = Vec::new();
    for (i, device) in view.devices.iter().enumerate() {
        let name = if view.signin.as_ref() == Some(device) {
            tr("Sign-in key").to_owned()
        } else {
            cantrip_account::device_label(device)
        };
        let control = if *device == view.device {
            text(tr("On this device"))
                .key("this-device")
                .font(p.description())
                .color(p.muted())
        } else {
            let id = device.clone();
            let device_label = name.clone();
            small_button(p, &format!("remove-{i}"), tr("Remove…"), move |ui, _| {
                ask(
                    ui,
                    "revoke",
                    &id,
                    tr("Remove"),
                    tr_fill(
                        "Remove {}? Rotate any keys it already received.",
                        &device_label,
                    ),
                );
            })
            .label(format!("{} · {name}", tr("Remove")))
        };
        devices.push(setting_row(p, &format!("device-{i}"), &name, None, control));
    }
    let add = row()
        .key("add")
        .gap(8.)
        .children(view.signin.is_none().then(|| {
            small_button(p, "create-key", tr("Create sign-in key"), |ui, _| {
                send(ui, "key", "")
            })
        }))
        .child(small_button(p, "invite", tr("Add device"), |ui, _| {
            send(ui, "pair", "")
        }));
    let peers = controls::modal_section_with(p, "peers", tr("Devices"), add, devices)
        .pt(2.)
        .children((view.devices.len() > 1).then(|| {
            text(tr("Check the name on each device before removing it."))
                .key("device-hint")
                .mx(METRICS.row_px)
                .font(p.description())
                .color(p.muted())
                .wrap()
        }));
    let mut keys = Vec::new();
    for provider in ["Gemini", "OpenRouter"] {
        let shared = view.keys.iter().any(|k| k == provider);
        let action = if shared {
            tr("Update")
        } else {
            tr("Share key")
        };
        let share = small_button(p, &format!("share-{provider}"), action, move |ui, _| {
            ask(
                ui,
                "share",
                provider,
                action,
                tr_fill("All devices can spend with your saved {} key.", provider),
            );
        })
        .label(format!("{action} · {provider}"));
        let actions = row()
            .key("key-actions")
            .gap(8.)
            .children(shared.then(|| {
                small_button(
                    p,
                    &format!("unshare-{provider}"),
                    tr("Stop sharing"),
                    move |ui, _| {
                        ask(
                            ui,
                            "unshare",
                            provider,
                            tr("Stop sharing"),
                            tr_fill("Stop sharing {}? Existing copies still work.", provider),
                        );
                    },
                )
                .label(format!("{} · {provider}", tr("Stop sharing")))
            }))
            .child(share);
        keys.push(setting_row(
            p,
            provider,
            provider,
            shared.then(|| tr("Shared")),
            actions,
        ));
    }
    let credentials = controls::modal_section_with(p, "providers", tr("API keys"), el(), keys);
    let selected = match view.send.as_str() {
        "new" => 1,
        "all" => 2,
        _ => 0,
    };
    let preference = controls::segmented(
        p,
        "send-notes",
        &[tr("Off"), tr("New"), tr("All")],
        selected,
        |ui, i| {
            if i == 0 {
                send(ui, "send", "off");
            } else {
                ask(
                    ui,
                    "send",
                    if i == 1 { "new" } else { "all" },
                    tr("Continue"),
                    if i == 1 {
                        tr("Share future transcripts, edits, recordings and meetings?")
                    } else {
                        tr("Share all transcripts, edits, recordings and meetings, including older ones?")
                    }
                    .into(),
                );
            }
        },
    )
    .label(tr("Send notes"));
    let shared = controls::card(
        p,
        "shared",
        vec![
            setting_row(
                p,
                "vocabulary",
                tr("Vocabulary"),
                Some(tr("Syncs with your model choices and preferences.")),
                text(super::vocabulary::count_label(view.words as usize))
                    .key("word-count")
                    .font(p.k.ty.body)
                    .color(p.muted()),
            ),
            setting_row(
                p,
                "send",
                tr("Send notes"),
                Some(&format!(
                    "{} / {}",
                    storage_label(view.used),
                    storage_label(view.limit)
                )),
                preference,
            ),
        ],
    );
    let actions = row()
        .key("manage")
        .mx(METRICS.row_px)
        .gap(8.)
        .child(small_button(p, "leave", tr("Leave account…"), |ui, _| {
            ask(
                ui,
                "leave",
                "",
                tr("Leave account…"),
                tr("Keep local originals. You need another device or a sign-in key to return.")
                    .into(),
            );
        }))
        .child(small_button(
            p,
            "destroy",
            tr("Delete account…"),
            |ui, _| {
                ask(
                    ui,
                    "destroy",
                    "",
                    tr("Delete"),
                    tr("Delete shared notes and keys for everyone? Local originals stay.").into(),
                );
            },
        ));
    vec![peers, credentials, shared, actions]
}

pub(super) fn modal(ui: &Ui, p: Paint) -> [El; 2] {
    let s = &ui.account;
    let pairing = s.view.joining || s.view.fingerprint.is_some() || s.view.code.is_some();
    let title = if s.creating {
        tr("Create account")
    } else {
        tr("Account")
    };
    let mut footer = vec![];
    let mut items = if let Some(confirm) = &s.confirmation {
        let op = confirm.op;
        let arg = confirm.arg.clone();
        let danger = matches!(op, "revoke" | "destroy" | "leave" | "unshare");
        footer.push(button(p, "cancel", tr("Cancel"), Secondary, |ui, _| {
            ui.account.confirmation = None
        }));
        footer.push(button(
            p,
            "confirm",
            confirm.action,
            if danger { Danger } else { Primary },
            move |ui, _| send(ui, op, &arg),
        ));
        vec![message(p, "consequence", &confirm.consequence)]
    } else {
        if pairing {
            footer.push(button(
                p,
                "cancel-pair",
                tr("Cancel"),
                Secondary,
                |ui, _| {
                    send(ui, "cancel", "");
                },
            ));
        } else if s.view.enrolled && s.view.key.is_none() {
            footer.push(button_enabled(
                p,
                "sync",
                tr("Sync now"),
                Secondary,
                s.pending.is_none(),
                |ui, _| send(ui, "sync", ""),
            ));
        }
        if s.creating {
            footer.push(button_enabled(
                p,
                "back",
                tr("Cancel"),
                Secondary,
                s.pending.is_none(),
                |ui, _| ui.account = Default::default(),
            ));
            footer.push(button_enabled(
                p,
                "create",
                tr("Create account"),
                Primary,
                s.pending.is_none(),
                submit,
            ));
        } else {
            if !pairing && !s.view.enrolled && s.pending.is_none() {
                footer.push(
                    text(tr("Have an invitation?"))
                        .key("new")
                        .font(p.description())
                        .color(p.muted())
                        .grow(1.)
                        .shrink()
                        .wrap(),
                );
                footer.push(button(
                    p,
                    "create-account",
                    tr("Create account"),
                    Secondary,
                    |ui, _| {
                        ui.account.input = TextEdit::default();
                        ui.account.problem = None;
                        ui.account.creating = true;
                    },
                ));
            }
            footer.push(button(p, "done", tr("Done"), Secondary, |ui, _| {
                // Leaving the key returns to the account it belongs to.
                if ui.account.view.key.take().is_none() {
                    close(ui);
                }
            }));
        }
        if s.pending.as_ref().is_some_and(|job| job.op == "local") {
            vec![]
        } else if pairing {
            self::pairing(s, p)
        } else if let Some(key) = &s.view.key {
            sign_in_key(s, key, p)
        } else if s.view.enrolled {
            enrolled(s, p)
        } else {
            setup(ui, p)
        }
    };
    if let Some(message) = &s.problem {
        items.insert(
            0,
            row()
                .key("problem")
                .center_y()
                .px(METRICS.row_px)
                .gap(8.)
                .child(
                    text(message)
                        .key("error")
                        .role("status")
                        .font(p.description())
                        .color(p.warning())
                        .grow(1.)
                        .shrink()
                        .wrap(),
                )
                .child(small_button(p, "retry", tr("Retry"), |ui, _| {
                    send(ui, "status", "")
                })),
        );
    }
    if s.pending.is_some() && !s.view.waiting() {
        footer.insert(
            0,
            text(tr("Connecting…"))
                .role("status")
                .key("progress")
                .font(p.description())
                .color(p.muted())
                .grow(1.),
        );
    }
    let panel = controls::modal_panel_under(
        p,
        "account-sheet",
        title,
        controls::modal_header(
            p,
            title,
            if s.creating {
                tr("Nothing is shared until you choose.")
            } else {
                tr("Every linked device can manage the account.")
            },
            None,
        ),
        ModalWidth::Medium,
        vec![controls::modal_scroll_body(p, "account-body", items)],
        footer,
    );
    controls::modal_sheet(p, "account", panel, close)
}

/// An amount as the account counts it: `86.2 MB`, `1 GB`, `53.2 GB`.
fn storage_label(bytes: u64) -> String {
    if bytes < 1_000_000_000 {
        format!("{:.1} MB", bytes as f64 / 1e6)
    } else {
        format!("{} GB", (bytes as f64 / 1e8).round() / 10.)
    }
}

/// Only for isolated renders. No part of this fixture reaches a service.
pub(super) fn fixture(ui: &mut Ui, pairing: bool) {
    super::scenes::cantrip_fixture(ui);
    ui.platform.caps = super::platform::Capabilities::LINUX;
    open(ui);
    let device = "05c9207aaef1".to_owned();
    ui.account.view = View {
        enrolled: true,
        devices: vec![
            device.clone(),
            "626ade4edebd".to_owned(),
            "c07f15c7babd".to_owned(),
        ],
        device,
        keys: vec!["Gemini".to_owned()],
        send: "new".to_owned(),
        used: 86_210_000,
        limit: 1_000_000_000,
        words: 4,
        code: pairing.then(|| {
            format!(
                "CANTRIP2.{}.{}.{}",
                "0".repeat(64),
                "a".repeat(44),
                "b".repeat(64)
            )
        }),
        ..Default::default()
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn storage_reads_in_mb_then_gb() {
        for (bytes, shown) in [
            (0, "0.0 MB"),
            (86_210_000, "86.2 MB"),
            (1_000_000_000, "1 GB"),
            (53_210_000_000, "53.2 GB"),
            (100_000_000_000, "100 GB"),
        ] {
            assert_eq!(super::storage_label(bytes), shown);
        }
    }
}

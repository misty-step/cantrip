//! Cantrip menu bar helpers for the meeting clock and editing modes.

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2_app_kit::{NSMenu, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSString};

use super::{Row, StatusItemTarget, add_item, plain_item};

/// Tabular digits keep the mark and neighbouring menu items still as
/// seconds change. Use the system size to respect menu bar preferences.
pub(super) fn meeting_clock_font() -> Retained<objc2_app_kit::NSFont> {
    use objc2_app_kit::{NSFont, NSFontWeightMedium};
    // SAFETY: AppKit exposes the immutable system font weight as an extern static.
    NSFont::monospacedDigitSystemFontOfSize_weight(NSFont::systemFontSize(), unsafe {
        NSFontWeightMedium
    })
}

pub(super) fn build_postproc_submenu(
    target: &Retained<StatusItemTarget>,
    mtm: MainThreadMarker,
    action: Sel,
) -> (Retained<NSMenu>, Vec<Retained<NSMenuItem>>) {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Post-processing"));
    let items = ["Clean", "Elevate", "Raw"]
        .into_iter()
        .enumerate()
        .map(|(tag, label_text)| {
            let item = add_item(&menu, target, label_text, action, mtm);
            item.setTag(tag as isize);
            item
        })
        .collect();
    (menu, items)
}

#[cfg_attr(test, allow(dead_code))]
pub(super) fn attach_row_hooks(
    row: Row,
    item: &NSMenuItem,
    menu: &NSMenu,
    postproc_submenu: &NSMenu,
    mtm: MainThreadMarker,
) {
    if matches!(row, Row::Annotate | Row::Update) {
        item.setHidden(true);
    }
    menu.addItem(item);
    if row == Row::SpeechModel {
        let pp_item = plain_item("Post-processing", mtm);
        pp_item.setSubmenu(Some(postproc_submenu));
        menu.addItem(&pp_item);
    }
}

pub(super) fn mode_from_tag(tag: isize) -> crate::cantrip::config::PostProcMode {
    use crate::cantrip::config::PostProcMode;
    match tag {
        0 => PostProcMode::Clean,
        1 => PostProcMode::Elevate,
        _ => PostProcMode::Raw,
    }
}

#[cfg_attr(test, allow(dead_code))]
pub(super) fn hide_cantrip_unused(c: &super::StatusItemController) {
    c.annotate.setHidden(true);
}

#[cfg_attr(test, allow(dead_code))]
pub(super) fn hide_cantrip_update(c: &super::StatusItemController) {
    if let Some(item) = &c.update {
        item.setHidden(true);
    }
}

pub(super) fn refresh_postproc_checks(c: &super::StatusItemController) {
    use crate::cantrip::config::{Config as CantripConfig, PostProcMode, PostProcProvider};
    let cfg = CantripConfig::load_cached_for_ui();
    let active_idx =
        if !cfg.post_processing.enabled || cfg.post_processing.provider == PostProcProvider::None {
            2
        } else {
            match cfg.post_processing.mode {
                PostProcMode::Clean => 0,
                PostProcMode::Elevate => 1,
                PostProcMode::Raw => 2,
            }
        };
    for (idx, item) in c.postproc_items.iter().enumerate() {
        item.setState(if idx == active_idx { 1 } else { 0 });
    }
}

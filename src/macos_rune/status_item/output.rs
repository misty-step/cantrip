//! One output menu for the status item, the HUD and a tap of both Option keys.
//! No event monitor, foreground activation or global letter bindings.
use super::*;
use crate::dictation::indicator::ListeningOutput;
use crate::recognition::{
    RecognitionControl,
    output_menu::{self, Menu, Selection},
};
use objc2_app_kit::NSEvent;
use objc2_foundation::NSOperationQueue;

const OUTPUTS: [(ListeningOutput, &str); 4] = [
    (ListeningOutput::Audio, "a"),
    (ListeningOutput::Raw, "r"),
    (ListeningOutput::Clean, "c"),
    (ListeningOutput::Elevate, "e"),
];
const STOP: isize = 4;

fn title(output: ListeningOutput) -> String {
    match output {
        ListeningOutput::Audio => label("Audio File", tr("Audio file")),
        ListeningOutput::Raw => label("Raw Transcript", tr("Raw transcript")),
        ListeningOutput::Clean => tr("Clean").into(),
        ListeningOutput::Elevate => tr("Elevate").into(),
    }
}

fn build(
    target: &StatusItemTarget,
    mtm: MainThreadMarker,
    offered: Menu,
    popup: bool,
) -> Retained<NSMenu> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(tr("Dictation")));
    menu.setAutoenablesItems(false);
    let action = sel!(chooseOutput:);
    target.ivars().offered.set(Some(offered));
    let selected = match offered {
        Menu::Recording { output, .. } => Some(ListeningOutput::resolve(output)),
        Menu::Start => None,
    };
    for (tag, (output, key)) in OUTPUTS.into_iter().enumerate() {
        let item = add_item(&menu, target, &title(output), action, mtm);
        item.setTag(tag as isize);
        // Deliberately local to the transient picker. A persistent menu
        // must never claim a bare letter while typing into Cantrip.
        if popup {
            item.setKeyEquivalent(&NSString::from_str(key));
            item.setKeyEquivalentModifierMask(NSEventModifierFlags::empty());
        }
        item.setState(if Some(output) == selected { 1 } else { 0 });
        if output == ListeningOutput::Audio
            && matches!(
                offered,
                Menu::Recording {
                    allow_audio: false,
                    ..
                }
            )
        {
            item.setEnabled(false);
        }
    }
    if selected.is_some() {
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        add_item(&menu, target, &dictate::title(true), action, mtm).setTag(STOP);
    }
    menu
}

pub(super) fn refresh() {
    STATUS_ITEM.with(|slot| {
        let controller = slot.borrow();
        let Some(c) = controller.as_ref() else { return };
        let offered = output_menu::current().filter(|_| dictate::enabled());
        c.output.setHidden(offered.is_none());
        if let Some(menu) = offered {
            c.output.setTitle(&NSString::from_str(tr("Dictation")));
            c.output
                .setSubmenu(Some(&build(&c.target, c.target.mtm(), menu, false)));
        }
    });
}

fn selection(menu: Menu, tag: isize) -> Option<Selection> {
    let output = if tag == STOP && matches!(menu, Menu::Recording { .. }) {
        None
    } else {
        Some(OUTPUTS.get(usize::try_from(tag).ok()?)?.0)
    };
    Some(Selection { menu, output })
}

pub(super) fn choose(target: &StatusItemTarget, tag: isize) {
    if let Some(offered) = target.ivars().offered.take()
        && let Some(choice) = selection(offered, tag)
        && let Some(runtime) = crate::macos_rune::runtime()
        && runtime
            .recognition(RecognitionControl::Output(choice))
            .is_err()
    {
        tracing::warn!("output menu could not reach the listener");
    }
}

pub(crate) fn show_output_menu(recording: bool) {
    let Some(offered) = output_menu::current() else {
        return;
    };
    if matches!(offered, Menu::Recording { .. }) != recording {
        return;
    }
    // Run on the next main queue turn, outside Rune's event handler.
    // AppKit enters a nested tracking loop until dismissal.
    let popup = block2::RcBlock::new(move || {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if is_menu_open() || output_menu::current() != Some(offered) {
            return;
        }
        let target = STATUS_ITEM.with(|slot| slot.borrow().as_ref().map(|c| c.target.clone()));
        let Some(target) = target else { return };
        let menu = build(&target, mtm, offered, true);
        MENU_OPEN.store(true, Ordering::Release);
        menu.popUpMenuPositioningItem_atLocation_inView(None, NSEvent::mouseLocation(), None);
        MENU_OPEN.store(false, Ordering::Release);
    });
    // SAFETY: the queue copies the block, whose only capture is a value
    // snapshot. AppKit objects are obtained and used on the main thread.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&popup) };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_scopes_single_letter_keys_to_the_four_outputs() {
        for (tag, (expected, key)) in OUTPUTS.into_iter().enumerate() {
            assert_eq!(
                selection(Menu::Start, tag as isize).unwrap().output,
                Some(expected)
            );
            assert_eq!(key, ["a", "r", "c", "e"][tag]);
        }
        assert!(selection(Menu::Start, STOP).is_none());
        assert!(selection(Menu::Start, -1).is_none());
        assert!(selection(Menu::Start, 5).is_none());
    }
}

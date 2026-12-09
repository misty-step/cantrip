//! Menu-bar status item. A left click activates Cantrip and toggles its
//! popover (the egui control surface with every control named). A right
//! click, or a Control-click, opens a native `NSMenu` anchored to the item:
//! Start/Stop Dictation, Copy Last Dictation, Re-Transcribe Last, Settings…,
//! and Quit Cantrip (⌘Q). While recording the glyph turns into a red record
//! dot.
//!
//! The button sends its action on left- *and* right-mouse-up
//! (`sendActionOn`); the action reads `NSApp.currentEvent` to tell them
//! apart ([`logic::tray_click`]). The menu is attached only while it is open
//! (`setMenu` → `performClick` → `setMenu(None)`), so a left click keeps
//! reaching the action. Every request also wakes the UI loop, so it runs at
//! once instead of on the next idle poll.
//!
//! Created on the main thread; `set_recording` hops to the main queue when
//! called elsewhere.

use super::ns;
use crate::platform::macos_logic::{self as logic, TrayClick};
use crate::platform::{Tray, UiRequest};
use dispatch2::{DispatchQueue, MainThreadBound};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSColor, NSEventMask, NSEventModifierFlags, NSEventType, NSImage, NSMenu,
    NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{NSObject, NSObjectProtocol};
use std::cell::{Cell, OnceCell};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

// The OS-free classifier uses raw values; pin them to AppKit's.
const _: () = {
    assert!(NSEventType::LeftMouseUp.0 == logic::EVENT_LEFT_MOUSE_UP);
    assert!(NSEventType::RightMouseDown.0 == logic::EVENT_RIGHT_MOUSE_DOWN);
    assert!(NSEventType::RightMouseUp.0 == logic::EVENT_RIGHT_MOUSE_UP);
    assert!(NSEventModifierFlags::Control.0 == logic::MODIFIER_CONTROL);
};

struct TargetIvars {
    tx: Mutex<Sender<UiRequest>>,
    /// Recording right now (the menu's first item says Start or Stop).
    recording: Cell<bool>,
    /// The status item, to attach the menu while it is open.
    item: OnceCell<Retained<NSStatusItem>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CantripStatusItemTarget"]
    #[ivars = TargetIvars]
    struct StatusTarget;

    unsafe impl NSObjectProtocol for StatusTarget {}

    impl StatusTarget {
        #[unsafe(method(statusItemClicked:))]
        fn clicked(&self, _sender: Option<&AnyObject>) {
            let mtm = self.mtm();
            let app = NSApplication::sharedApplication(mtm);
            let event = app.currentEvent();
            let kind = event.as_ref().map(|e| e.r#type().0);
            let modifiers = event.as_ref().map_or(0, |e| e.modifierFlags().0);
            match logic::tray_click(kind, modifiers) {
                TrayClick::Menu => self.show_menu(mtm),
                TrayClick::Popover => {
                    // An accessory app must activate itself, or its popover
                    // opens behind the frontmost app.
                    #[allow(deprecated)] // still honoured; `activate` alone is cooperative
                    app.activateIgnoringOtherApps(true);
                    app.activate();
                    self.send(UiRequest::TogglePopover);
                }
            }
        }

        #[unsafe(method(menuStartStop:))]
        fn menu_start_stop(&self, _sender: Option<&AnyObject>) {
            self.send(UiRequest::StartStopDictation);
        }

        #[unsafe(method(menuCopyLast:))]
        fn menu_copy_last(&self, _sender: Option<&AnyObject>) {
            self.send(UiRequest::CopyLastDictation);
        }

        #[unsafe(method(menuRetranscribeLast:))]
        fn menu_retranscribe_last(&self, _sender: Option<&AnyObject>) {
            self.send(UiRequest::RetranscribeLast);
        }

        #[unsafe(method(menuSettings:))]
        fn menu_settings(&self, _sender: Option<&AnyObject>) {
            #[allow(deprecated)]
            NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
            self.send(UiRequest::ShowSettings);
        }

        #[unsafe(method(menuQuit:))]
        fn menu_quit(&self, _sender: Option<&AnyObject>) {
            self.send(UiRequest::Quit);
        }
    }
);

impl StatusTarget {
    fn new(mtm: MainThreadMarker, tx: Sender<UiRequest>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TargetIvars {
            tx: Mutex::new(tx),
            recording: Cell::new(false),
            item: OnceCell::new(),
        });
        unsafe { msg_send![super(this), init] }
    }

    /// Hand `req` to the UI and wake its loop so it runs now.
    fn send(&self, req: UiRequest) {
        if let Ok(tx) = self.ivars().tx.lock() {
            let _ = tx.send(req);
        }
        crate::ui::wake();
    }

    /// Pop up the native menu under the status item; returns once it closes
    /// (the chosen item's action has been sent by then).
    fn show_menu(&self, mtm: MainThreadMarker) {
        let Some(item) = self.ivars().item.get() else {
            return;
        };
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        let actions: [Sel; 5] = [
            sel!(menuStartStop:),
            sel!(menuCopyLast:),
            sel!(menuRetranscribeLast:),
            sel!(menuSettings:),
            sel!(menuQuit:),
        ];
        let mut next = actions.iter();
        let mut labels = Vec::new();
        for entry in logic::tray_menu(self.ivars().recording.get()) {
            let Some((title, key)) = entry else {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
                continue;
            };
            let Some(&action) = next.next() else { break };
            // SAFETY: each selector is a method of `StatusTarget` above, and
            // the target outlives the menu (it lives as long as the tray).
            let entry = unsafe {
                let entry = NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &ns(title),
                    Some(action),
                    &ns(key),
                );
                entry.setTarget(Some(self));
                entry
            };
            if !key.is_empty() {
                entry.setKeyEquivalentModifierMask(NSEventModifierFlags::Command);
            }
            entry.setEnabled(true);
            menu.addItem(&entry);
            labels.push(entry.title().to_string());
        }
        if let Ok(mut m) = crate::platform::TRAY_MENU.lock() {
            *m = labels;
        }
        item.setMenu(Some(&menu));
        if let Some(button) = item.button(mtm) {
            // SAFETY: a plain click on our own status button; with a menu
            // attached AppKit tracks it modally, anchored to the item.
            unsafe { button.performClick(None) };
        }
        // Detach, so the next left click reaches `statusItemClicked:` again.
        item.setMenu(None);
    }
}

struct Parts {
    item: Retained<NSStatusItem>,
    target: Retained<StatusTarget>,
}

pub struct MacTray {
    parts: Arc<MainThreadBound<Parts>>,
}

fn apply_glyph(mtm: MainThreadMarker, parts: &Parts, recording: bool) {
    parts.target.ivars().recording.set(recording);
    // What the next right-click builds (rebuilt from the real items then).
    if let Ok(mut m) = crate::platform::TRAY_MENU.lock() {
        *m = logic::tray_menu(recording)
            .iter()
            .flatten()
            .map(|(t, _)| t.to_string())
            .collect();
    }
    let Some(button) = parts.item.button(mtm) else {
        return;
    };
    let (symbol, label) = if recording {
        ("record.circle.fill", "Cantrip — recording")
    } else {
        ("waveform", "Cantrip")
    };
    if let Some(image) =
        NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(symbol), Some(&ns(label)))
    {
        // Colour means state only: template (follows the menu bar) when idle,
        // system red while recording.
        image.setTemplate(!recording);
        button.setImage(Some(&image));
    }
    let tint = recording.then(NSColor::systemRedColor);
    button.setContentTintColor(tint.as_deref());
    button.setToolTip(Some(&ns(label)));
}

impl MacTray {
    pub fn new(mtm: MainThreadMarker, requests: Sender<UiRequest>) -> anyhow::Result<Self> {
        let bar = NSStatusBar::systemStatusBar();
        let item = bar.statusItemWithLength(NSVariableStatusItemLength);
        let target = StatusTarget::new(mtm, requests);
        let _ = target.ivars().item.set(item.clone());
        if let Some(button) = item.button(mtm) {
            // SAFETY: `target` is retained by `Parts` for the tray's lifetime
            // and implements `statusItemClicked:`.
            unsafe {
                button.setTarget(Some(&target));
                button.setAction(Some(sel!(statusItemClicked:)));
            }
            // Right clicks must reach the action too (default: left only).
            button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
        }
        let parts = Parts { item, target };
        apply_glyph(mtm, &parts, false);
        Ok(MacTray {
            parts: Arc::new(MainThreadBound::new(parts, mtm)),
        })
    }
}

impl Tray for MacTray {
    fn set_recording(&self, recording: bool) {
        if let Some(mtm) = MainThreadMarker::new() {
            apply_glyph(mtm, self.parts.get(mtm), recording);
            return;
        }
        let parts = self.parts.clone();
        DispatchQueue::main().exec_async(move || {
            if let Some(mtm) = MainThreadMarker::new() {
                apply_glyph(mtm, parts.get(mtm), recording);
            }
        });
    }
}

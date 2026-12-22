//! The desktop's light or dark preference, followed live for the recording
//! overlay: the settings portal's `org.freedesktop.appearance` `color-scheme`,
//! which browsers expose as `prefers-color-scheme`. Rune's window follows it
//! too, but an overlay on screen hears of no change until it next shows.

use std::sync::Once;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use futures_util::StreamExt;
use zbus::{Connection, MatchRule, MessageStream, Variant, message};

use super::tray::{APPEARANCE, COLOR_SCHEME, PORTAL_PATH, PORTAL_SETTINGS, color_scheme, scheme};

const UNKNOWN: u8 = 0;
const LIGHT: u8 = 1;
const DARK: u8 = 2;
/// How long to wait before looking for a session bus that went away.
const RETRY: Duration = Duration::from_secs(30);

static SCHEME: AtomicU8 = AtomicU8::new(UNKNOWN);

/// Whether the desktop prefers dark, or `None` until a portal answers.
pub(crate) fn dark() -> Option<bool> {
    match SCHEME.load(Ordering::Relaxed) {
        LIGHT => Some(false),
        DARK => Some(true),
        _ => None,
    }
}

/// Follows the preference for the rest of the process. The HUD redraws every
/// frame while it is visible, so storing the value is enough to repaint it.
pub(crate) fn follow() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let spawned = std::thread::Builder::new()
            .name("color-scheme".into())
            .spawn(|| {
                let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    return;
                };
                runtime.block_on(async {
                    loop {
                        if watch().await.is_none() {
                            tracing::debug!("no desktop color-scheme changes to follow");
                        }
                        tokio::time::sleep(RETRY).await;
                    }
                });
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "could not follow the desktop color scheme");
        }
    });
}

/// Returns when the session bus goes away.
async fn watch() -> Option<()> {
    let bus = Connection::session().await.ok()?;
    let rule = MatchRule::builder()
        .msg_type(message::Type::Signal)
        .interface(PORTAL_SETTINGS)
        .member("SettingChanged")
        .path(PORTAL_PATH)
        .build()
        .ok()?;
    // Subscribed before the read, so a change in between is not missed.
    let mut changes = MessageStream::for_match_rule(rule, &bus, None).await.ok()?;
    let current = match color_scheme(&bus, "ReadOne").await {
        Some(value) => Some(value),
        None => color_scheme(&bus, "Read").await,
    };
    if let Some(value) = current {
        store(&value);
    }
    while let Some(Ok(change)) = changes.next().await {
        let body = change.body();
        if let Ok((namespace, key, value)) = body.deserialize::<(&str, &str, Variant<'_>)>()
            && (namespace, key) == (APPEARANCE, COLOR_SCHEME)
        {
            store(&value);
        }
    }
    Some(())
}

/// As browsers read it, only an explicit dark preference is dark.
fn store(value: &Variant<'_>) {
    let Some(preference) = scheme(value) else {
        return;
    };
    let next = if preference == 1 { DARK } else { LIGHT };
    if SCHEME.swap(next, Ordering::Relaxed) != next {
        tracing::info!(dark = next == DARK, "overlay follows the desktop");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_applies_at_once_and_only_an_explicit_dark_is_dark() {
        assert_eq!(dark(), None, "no portal has answered");
        store(&Variant::from(1u32));
        assert_eq!(dark(), Some(true));
        store(&Variant::from(2u32));
        assert_eq!(dark(), Some(false));
        store(&Variant::from(1u32));
        store(&Variant::from("not a preference"));
        assert_eq!(dark(), Some(true), "an unreadable value changes nothing");
        // The deprecated `Read` wraps the value once more; 0 is no preference.
        store(&Variant::Variant(Box::new(Variant::from(0u32))));
        assert_eq!(dark(), Some(false));
    }
}

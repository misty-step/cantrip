use super::*;

/// What Paste Last Dictation shows for the saved binding: nothing when it is
/// unbound, modifier-only, or a key a menu can't name (a mouse button).
pub(super) fn paste_last_key(binding: Option<&HotkeyBinding>) -> Option<KeyEquivalent> {
    let binding = binding?;
    let key = menu_key(&binding.key.as_ref()?.label)?;
    let shortcut = binding.modifiers;
    let mut modifiers = NSEventModifierFlags::empty();
    for (held, flag) in [
        (shortcut.control.is_some(), NSEventModifierFlags::Control),
        (shortcut.option.is_some(), NSEventModifierFlags::Option),
        (shortcut.shift.is_some(), NSEventModifierFlags::Shift),
        (shortcut.command.is_some(), NSEventModifierFlags::Command),
        (shortcut.function, NSEventModifierFlags::Function),
    ] {
        if held {
            modifiers |= flag;
        }
    }
    Some(KeyEquivalent { key, modifiers })
}

/// The key equivalent string for a keycap label: one character in lowercase
/// (the modifier mask carries Shift), Space, or F1 to F20.
pub(super) fn menu_key(label: &str) -> Option<String> {
    let mut characters = label.chars();
    if let (Some(character), None) = (characters.next(), characters.next()) {
        return Some(character.to_lowercase().collect());
    }
    if label == "Space" {
        return Some(" ".into());
    }
    let number = label.strip_prefix('F')?.parse::<u32>().ok()?;
    // NSF1FunctionKey and on.
    (1..=20)
        .contains(&number)
        .then(|| char::from_u32(0xF704 + number - 1))
        .flatten()
        .map(String::from)
}

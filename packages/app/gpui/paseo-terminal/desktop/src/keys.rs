//! Names a GPUI keystroke for JS, which applies the shared key encoder (modes, modifiers, kitty
//! and win32 input). Printable keys without ctrl/alt are not handled here: they reach the IME
//! handler, which commits composed text.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub platform: bool,
}

#[derive(Debug, PartialEq)]
pub enum KeyAction {
    /// A DOM-style key name (or one character) for `onTerminalKey`.
    Key(String),
    /// Copy or paste, which the app does itself.
    Copy,
    Paste,
    /// Not ours; let the IME or the app see it.
    Ignore,
}

fn named(key: &str) -> Option<String> {
    let name = match key {
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "left" => "ArrowLeft",
        "right" => "ArrowRight",
        "enter" => "Enter",
        "tab" => "Tab",
        "escape" => "Escape",
        "backspace" => "Backspace",
        "delete" => "Delete",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "insert" => "Insert",
        _ => {
            let number = key.strip_prefix('f')?.parse::<u8>().ok().filter(|n| (1..=12).contains(n))?;
            return Some(format!("F{number}"));
        }
    };
    Some(name.to_owned())
}

/// `clipboard_chords` is the Linux and Windows rule: ctrl+shift+c/v copy and paste, and plain
/// ctrl+v pastes. Plain ctrl+c stays a key so JS can copy a selection or interrupt, as Electron does.
pub fn encode(key: &str, mods: Mods, clipboard_chords: bool) -> KeyAction {
    if clipboard_chords && mods.ctrl && !mods.alt && !mods.platform {
        match (key, mods.shift) {
            ("c", true) => return KeyAction::Copy,
            ("v", _) => return KeyAction::Paste,
            _ => {}
        }
    }
    if mods.platform {
        // Only the chords macOS terminals translate; the rest belongs to the app menu.
        return match key {
            "left" | "right" | "backspace" if !mods.ctrl && !mods.shift => KeyAction::Key(named(key).unwrap_or_default()),
            _ => KeyAction::Ignore,
        };
    }
    if let Some(name) = named(key) {
        return KeyAction::Key(name);
    }
    let name = if key == "space" { " " } else { key };
    let mut chars = name.chars();
    let (Some(_), None) = (chars.next(), chars.next()) else { return KeyAction::Ignore };
    if mods.ctrl || mods.alt {
        return KeyAction::Key(name.to_owned());
    }
    KeyAction::Ignore
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Mods = Mods { ctrl: false, alt: false, shift: false, platform: false };
    fn key(name: &str) -> KeyAction {
        KeyAction::Key(name.to_owned())
    }

    #[test]
    fn named_keys_keep_their_modifiers_for_the_encoder() {
        assert_eq!(encode("enter", Mods { shift: true, ..NONE }, false), key("Enter"));
        assert_eq!(encode("f5", Mods { ctrl: true, ..NONE }, false), key("F5"));
        assert_eq!(encode("pagedown", NONE, false), key("PageDown"));
        assert_eq!(encode("home", NONE, false), key("Home"));
        assert_eq!(encode("f13", NONE, false), KeyAction::Ignore);
    }

    #[test]
    fn ctrl_and_alt_characters_go_to_the_encoder() {
        assert_eq!(encode("c", Mods { ctrl: true, ..NONE }, false), key("c"));
        assert_eq!(encode("space", Mods { ctrl: true, ..NONE }, false), key(" "));
        assert_eq!(encode("b", Mods { alt: true, ..NONE }, false), key("b"));
    }

    #[test]
    fn plain_text_is_left_to_the_ime() {
        assert_eq!(encode("a", NONE, false), KeyAction::Ignore);
        assert_eq!(encode("A", Mods { shift: true, ..NONE }, false), KeyAction::Ignore);
    }

    #[test]
    fn cmd_passes_only_the_mac_editing_chords() {
        let cmd = Mods { platform: true, ..NONE };
        assert_eq!(encode("left", cmd, false), key("ArrowLeft"));
        assert_eq!(encode("backspace", cmd, false), key("Backspace"));
        assert_eq!(encode("c", cmd, false), KeyAction::Ignore);
        assert_eq!(encode("enter", cmd, false), KeyAction::Ignore);
    }

    #[test]
    fn linux_clipboard_chords_never_reach_the_shell() {
        let ctrl = Mods { ctrl: true, ..NONE };
        let ctrl_shift = Mods { ctrl: true, shift: true, ..NONE };
        assert_eq!(encode("c", ctrl_shift, true), KeyAction::Copy);
        assert_eq!(encode("v", ctrl_shift, true), KeyAction::Paste);
        assert_eq!(encode("v", ctrl, true), KeyAction::Paste);
        assert_eq!(encode("c", ctrl, true), key("c"));
        assert_eq!(encode("v", ctrl, false), key("v"));
    }
}

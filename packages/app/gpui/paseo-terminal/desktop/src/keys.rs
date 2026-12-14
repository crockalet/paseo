//! Turns a GPUI keystroke into what the terminal receives. Printable keys without ctrl/alt are
//! not handled here: they reach the IME handler, which commits composed text.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Debug, PartialEq)]
pub enum KeyAction {
    /// Raw bytes for the PTY.
    Data(String),
    /// An arrow key: JS applies the terminal's cursor-key mode and modifiers.
    Arrow(&'static str),
    /// Not ours; let the IME or the app see it.
    Ignore,
}

pub fn encode(key: &str, mods: Mods) -> KeyAction {
    let data = |s: &str| KeyAction::Data(s.to_owned());
    match key {
        "up" => return KeyAction::Arrow("ArrowUp"),
        "down" => return KeyAction::Arrow("ArrowDown"),
        "left" => return KeyAction::Arrow("ArrowLeft"),
        "right" => return KeyAction::Arrow("ArrowRight"),
        "enter" => return data(if mods.alt { "\x1b\r" } else { "\r" }),
        "tab" => return data(if mods.shift { "\x1b[Z" } else { "\t" }),
        "escape" => return data("\x1b"),
        "backspace" => {
            let byte = if mods.ctrl { "\x08" } else { "\x7f" };
            return data(&if mods.alt { format!("\x1b{byte}") } else { byte.to_owned() });
        }
        "delete" => return data("\x1b[3~"),
        "home" => return data("\x1b[H"),
        "end" => return data("\x1b[F"),
        "pageup" => return data("\x1b[5~"),
        "pagedown" => return data("\x1b[6~"),
        "insert" => return data("\x1b[2~"),
        "f1" => return data("\x1bOP"),
        "f2" => return data("\x1bOQ"),
        "f3" => return data("\x1bOR"),
        "f4" => return data("\x1bOS"),
        "f5" => return data("\x1b[15~"),
        "f6" => return data("\x1b[17~"),
        "f7" => return data("\x1b[18~"),
        "f8" => return data("\x1b[19~"),
        "f9" => return data("\x1b[20~"),
        "f10" => return data("\x1b[21~"),
        "f11" => return data("\x1b[23~"),
        "f12" => return data("\x1b[24~"),
        _ => {}
    }
    let name = if key == "space" { " " } else { key };
    let mut chars = name.chars();
    let (Some(ch), None) = (chars.next(), chars.next()) else { return KeyAction::Ignore };
    if mods.ctrl {
        let code = match ch {
            'a'..='z' | 'A'..='Z' => Some(ch.to_ascii_lowercase() as u8 - b'a' + 1),
            ' ' | '2' | '@' => Some(0),
            '[' => Some(0x1b),
            '\\' => Some(0x1c),
            ']' => Some(0x1d),
            '6' | '^' => Some(0x1e),
            '-' | '_' | '/' => Some(0x1f),
            _ => None,
        };
        return match code {
            Some(code) => {
                let byte = (code as char).to_string();
                KeyAction::Data(if mods.alt { format!("\x1b{byte}") } else { byte })
            }
            None => KeyAction::Ignore,
        };
    }
    if mods.alt {
        let shown = if mods.shift { ch.to_uppercase().to_string() } else { ch.to_string() };
        return KeyAction::Data(format!("\x1b{shown}"));
    }
    KeyAction::Ignore
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Mods = Mods { ctrl: false, alt: false, shift: false };

    #[test]
    fn ctrl_letters_become_control_bytes() {
        assert_eq!(encode("c", Mods { ctrl: true, ..NONE }), KeyAction::Data("\x03".into()));
        assert_eq!(encode("d", Mods { ctrl: true, ..NONE }), KeyAction::Data("\x04".into()));
        assert_eq!(encode("[", Mods { ctrl: true, ..NONE }), KeyAction::Data("\x1b".into()));
    }

    #[test]
    fn named_keys() {
        assert_eq!(encode("enter", NONE), KeyAction::Data("\r".into()));
        assert_eq!(encode("backspace", NONE), KeyAction::Data("\x7f".into()));
        assert_eq!(encode("tab", Mods { shift: true, ..NONE }), KeyAction::Data("\x1b[Z".into()));
        assert_eq!(encode("up", NONE), KeyAction::Arrow("ArrowUp"));
    }

    #[test]
    fn alt_prefixes_escape_and_plain_text_is_left_to_the_ime() {
        assert_eq!(encode("b", Mods { alt: true, ..NONE }), KeyAction::Data("\x1bb".into()));
        assert_eq!(encode("a", NONE), KeyAction::Ignore);
        assert_eq!(encode("A", Mods { shift: true, ..NONE }), KeyAction::Ignore);
    }
}

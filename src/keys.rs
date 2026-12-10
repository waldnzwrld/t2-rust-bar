#![allow(dead_code)] // shared with the key helper, which uses the other half
//! Key names usable on the bar, shared by the app and the root key helper.
//! The helper will only ever inject keys in this list.

pub const KEY_FN: u16 = 0x1d0;
pub const KEY_LEFTMETA: u16 = 125;
pub const KEY_RIGHTMETA: u16 = 126;

pub const KEYS: &[(&str, u16)] = &[
    ("f1", 59), ("f2", 60), ("f3", 61), ("f4", 62), ("f5", 63), ("f6", 64),
    ("f7", 65), ("f8", 66), ("f9", 67), ("f10", 68), ("f11", 87), ("f12", 88),
    ("esc", 1),
    ("mute", 113), ("volume_down", 114), ("volume_up", 115),
    ("next", 163), ("play_pause", 164), ("previous", 165),
    ("brightness_down", 224), ("brightness_up", 225),
    ("kbd_illum_down", 229), ("kbd_illum_up", 230),
];

pub fn code(name: &str) -> Option<u16> {
    KEYS.iter().find(|k| k.0 == name).map(|k| k.1)
}

pub fn allowed(code: u16) -> bool {
    KEYS.iter().any(|k| k.1 == code)
}

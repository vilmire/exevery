//! Windows keys by name, with the codes the runtime knows them by, and what
//! the Mac's Option and Command keys are told to winemac as.

/// A Windows key: virtual key and set-1 scan code (0x100 for an extended key).
#[derive(Debug, PartialEq, Eq)]
pub struct WinKey {
    pub id: &'static str,
    pub vkey: u8,
    pub scan: u16,
}

macro_rules! win {
    ($($id:literal = $vk:literal / $scan:literal),* $(,)?) => { &[$(WinKey { id: $id, vkey: $vk, scan: $scan }),*] };
}

/// Every Windows key a Mac key can be sent as, by QMK keycode, plus `KC_NO`.
pub const WIN_KEYS: &[WinKey] = win![
    "KC_A" = 0x41 / 0x1E,
    "KC_B" = 0x42 / 0x30,
    "KC_C" = 0x43 / 0x2E,
    "KC_D" = 0x44 / 0x20,
    "KC_E" = 0x45 / 0x12,
    "KC_F" = 0x46 / 0x21,
    "KC_G" = 0x47 / 0x22,
    "KC_H" = 0x48 / 0x23,
    "KC_I" = 0x49 / 0x17,
    "KC_J" = 0x4A / 0x24,
    "KC_K" = 0x4B / 0x25,
    "KC_L" = 0x4C / 0x26,
    "KC_M" = 0x4D / 0x32,
    "KC_N" = 0x4E / 0x31,
    "KC_O" = 0x4F / 0x18,
    "KC_P" = 0x50 / 0x19,
    "KC_Q" = 0x51 / 0x10,
    "KC_R" = 0x52 / 0x13,
    "KC_S" = 0x53 / 0x1F,
    "KC_T" = 0x54 / 0x14,
    "KC_U" = 0x55 / 0x16,
    "KC_V" = 0x56 / 0x2F,
    "KC_W" = 0x57 / 0x11,
    "KC_X" = 0x58 / 0x2D,
    "KC_Y" = 0x59 / 0x15,
    "KC_Z" = 0x5A / 0x2C,
    "KC_1" = 0x31 / 0x02,
    "KC_2" = 0x32 / 0x03,
    "KC_3" = 0x33 / 0x04,
    "KC_4" = 0x34 / 0x05,
    "KC_5" = 0x35 / 0x06,
    "KC_6" = 0x36 / 0x07,
    "KC_7" = 0x37 / 0x08,
    "KC_8" = 0x38 / 0x09,
    "KC_9" = 0x39 / 0x0A,
    "KC_0" = 0x30 / 0x0B,
    "KC_F1" = 0x70 / 0x3B,
    "KC_F2" = 0x71 / 0x3C,
    "KC_F3" = 0x72 / 0x3D,
    "KC_F4" = 0x73 / 0x3E,
    "KC_F5" = 0x74 / 0x3F,
    "KC_F6" = 0x75 / 0x40,
    "KC_F7" = 0x76 / 0x41,
    "KC_F8" = 0x77 / 0x42,
    "KC_F9" = 0x78 / 0x43,
    "KC_F10" = 0x79 / 0x44,
    "KC_F11" = 0x7A / 0x57,
    "KC_F12" = 0x7B / 0x58,
    "KC_F13" = 0x7C / 0x64,
    "KC_F14" = 0x7D / 0x65,
    "KC_F15" = 0x7E / 0x66,
    "KC_F16" = 0x7F / 0x67,
    "KC_F17" = 0x80 / 0x68,
    "KC_F18" = 0x81 / 0x69,
    "KC_F19" = 0x82 / 0x6A,
    "KC_F20" = 0x83 / 0x6B,
    "KC_F21" = 0x84 / 0x6C,
    "KC_F22" = 0x85 / 0x6D,
    "KC_F23" = 0x86 / 0x6E,
    "KC_F24" = 0x87 / 0x76,
    "KC_ESC" = 0x1B / 0x01,
    "KC_TAB" = 0x09 / 0x0F,
    "KC_CAPS" = 0x14 / 0x3A,
    "KC_LSFT" = 0xA0 / 0x2A,
    "KC_RSFT" = 0xA1 / 0x36,
    "KC_LCTL" = 0xA2 / 0x1D,
    "KC_RCTL" = 0xA3 / 0x11D,
    "KC_LALT" = 0xA4 / 0x38,
    "KC_RALT" = 0xA5 / 0x138,
    "KC_LGUI" = 0x5B / 0x15B,
    "KC_RGUI" = 0x5C / 0x15C,
    "KC_APP" = 0x5D / 0x15D,
    "KC_SPC" = 0x20 / 0x39,
    "KC_ENT" = 0x0D / 0x1C,
    "KC_BSPC" = 0x08 / 0x0E,
    "KC_INS" = 0x2D / 0x152,
    "KC_DEL" = 0x2E / 0x153,
    "KC_HOME" = 0x24 / 0x147,
    "KC_END" = 0x23 / 0x14F,
    "KC_PGUP" = 0x21 / 0x149,
    "KC_PGDN" = 0x22 / 0x151,
    "KC_LEFT" = 0x25 / 0x14B,
    "KC_UP" = 0x26 / 0x148,
    "KC_RGHT" = 0x27 / 0x14D,
    "KC_DOWN" = 0x28 / 0x150,
    "KC_PSCR" = 0x2C / 0x137,
    "KC_SCRL" = 0x91 / 0x46,
    "KC_PAUS" = 0x13 / 0x45,
    "KC_NUM" = 0x90 / 0x145,
    "KC_P0" = 0x60 / 0x52,
    "KC_P1" = 0x61 / 0x4F,
    "KC_P2" = 0x62 / 0x50,
    "KC_P3" = 0x63 / 0x51,
    "KC_P4" = 0x64 / 0x4B,
    "KC_P5" = 0x65 / 0x4C,
    "KC_P6" = 0x66 / 0x4D,
    "KC_P7" = 0x67 / 0x47,
    "KC_P8" = 0x68 / 0x48,
    "KC_P9" = 0x69 / 0x49,
    "KC_PAST" = 0x6A / 0x37,
    "KC_PPLS" = 0x6B / 0x4E,
    "KC_PMNS" = 0x6D / 0x4A,
    "KC_PDOT" = 0x6E / 0x53,
    "KC_PSLS" = 0x6F / 0x135,
    "KC_PENT" = 0x0D / 0x11C,
    "KC_SCLN" = 0xBA / 0x27,
    "KC_EQL" = 0xBB / 0x0D,
    "KC_COMM" = 0xBC / 0x33,
    "KC_MINS" = 0xBD / 0x0C,
    "KC_DOT" = 0xBE / 0x34,
    "KC_SLSH" = 0xBF / 0x35,
    "KC_GRV" = 0xC0 / 0x29,
    "KC_LBRC" = 0xDB / 0x1A,
    "KC_BSLS" = 0xDC / 0x2B,
    "KC_RBRC" = 0xDD / 0x1B,
    "KC_QUOT" = 0xDE / 0x28,
    "KC_NUBS" = 0xE2 / 0x56,
    "KC_LNG1" = 0x15 / 0x72,
    "KC_LNG2" = 0x19 / 0x71,
    "KC_MUTE" = 0xAD / 0x120,
    "KC_VOLD" = 0xAE / 0x12E,
    "KC_VOLU" = 0xAF / 0x130,
    "KC_MNXT" = 0xB0 / 0x119,
    "KC_MPRV" = 0xB1 / 0x110,
    "KC_MSTP" = 0xB2 / 0x124,
    "KC_MPLY" = 0xB3 / 0x122,
    "KC_WBAK" = 0xA6 / 0x16A,
    "KC_WFWD" = 0xA7 / 0x169,
];

/// QMK's long names for the keycodes above, accepted as input.
pub const QMK_ALIASES: &[(&str, &str)] = &[
    ("KC_ESCAPE", "KC_ESC"),
    ("KC_ENTER", "KC_ENT"),
    ("KC_BACKSPACE", "KC_BSPC"),
    ("KC_SPACE", "KC_SPC"),
    ("KC_MINUS", "KC_MINS"),
    ("KC_EQUAL", "KC_EQL"),
    ("KC_LEFT_BRACKET", "KC_LBRC"),
    ("KC_RIGHT_BRACKET", "KC_RBRC"),
    ("KC_BACKSLASH", "KC_BSLS"),
    ("KC_SEMICOLON", "KC_SCLN"),
    ("KC_QUOTE", "KC_QUOT"),
    ("KC_GRAVE", "KC_GRV"),
    ("KC_COMMA", "KC_COMM"),
    ("KC_SLASH", "KC_SLSH"),
    ("KC_CAPS_LOCK", "KC_CAPS"),
    ("KC_LEFT_CTRL", "KC_LCTL"),
    ("KC_LEFT_SHIFT", "KC_LSFT"),
    ("KC_LEFT_ALT", "KC_LALT"),
    ("KC_LEFT_GUI", "KC_LGUI"),
    ("KC_RIGHT_CTRL", "KC_RCTL"),
    ("KC_RIGHT_SHIFT", "KC_RSFT"),
    ("KC_RIGHT_ALT", "KC_RALT"),
    ("KC_RIGHT_GUI", "KC_RGUI"),
    ("KC_APPLICATION", "KC_APP"),
    ("KC_PRINT_SCREEN", "KC_PSCR"),
    ("KC_SCROLL_LOCK", "KC_SCRL"),
    ("KC_PAUSE", "KC_PAUS"),
    ("KC_INSERT", "KC_INS"),
    ("KC_DELETE", "KC_DEL"),
    ("KC_PAGE_UP", "KC_PGUP"),
    ("KC_PAGE_DOWN", "KC_PGDN"),
    ("KC_RIGHT", "KC_RGHT"),
    ("KC_NUM_LOCK", "KC_NUM"),
    ("KC_KP_0", "KC_P0"),
    ("KC_KP_1", "KC_P1"),
    ("KC_KP_2", "KC_P2"),
    ("KC_KP_3", "KC_P3"),
    ("KC_KP_4", "KC_P4"),
    ("KC_KP_5", "KC_P5"),
    ("KC_KP_6", "KC_P6"),
    ("KC_KP_7", "KC_P7"),
    ("KC_KP_8", "KC_P8"),
    ("KC_KP_9", "KC_P9"),
    ("KC_KP_ASTERISK", "KC_PAST"),
    ("KC_KP_PLUS", "KC_PPLS"),
    ("KC_KP_MINUS", "KC_PMNS"),
    ("KC_KP_DOT", "KC_PDOT"),
    ("KC_KP_SLASH", "KC_PSLS"),
    ("KC_KP_ENTER", "KC_PENT"),
    ("KC_KP_EQUAL", "KC_PEQL"),
    ("KC_KP_COMMA", "KC_PCMM"),
    ("KC_NONUS_BACKSLASH", "KC_NUBS"),
    ("KC_INTERNATIONAL_1", "KC_INT1"),
    ("KC_INTERNATIONAL_3", "KC_INT3"),
    ("KC_LANGUAGE_1", "KC_LNG1"),
    ("KC_LANGUAGE_2", "KC_LNG2"),
    ("KC_AUDIO_MUTE", "KC_MUTE"),
    ("KC_AUDIO_VOL_UP", "KC_VOLU"),
    ("KC_AUDIO_VOL_DOWN", "KC_VOLD"),
    ("KC_MEDIA_NEXT_TRACK", "KC_MNXT"),
    ("KC_MEDIA_PREV_TRACK", "KC_MPRV"),
    ("KC_MEDIA_STOP", "KC_MSTP"),
    ("KC_MEDIA_PLAY_PAUSE", "KC_MPLY"),
    ("KC_WWW_BACK", "KC_WBAK"),
    ("KC_WWW_FORWARD", "KC_WFWD"),
    ("XXXXXXX", "KC_NO"),
];

/// A keycode as stored: upper case, QMK's short name.
pub fn canonical(raw: &str) -> String {
    let upper = raw.trim().to_ascii_uppercase();
    QMK_ALIASES
        .iter()
        .find(|(long, _)| *long == upper)
        .map_or(upper, |(_, short)| (*short).to_string())
}

/// The Windows "key" that sends nothing (QMK's KC_NO).
pub const WIN_KEY_NONE: &str = "KC_NO";

pub fn win_key(id: &str) -> Option<&'static WinKey> {
    WIN_KEYS.iter().find(|k| k.id == id)
}

/// What winemac is told for the four Option/Command keys (left Option, right
/// Option, left Command, right Command), and the base-layer entries a layer
/// key adds. winemac posts each modifier under the key code of what it was
/// rewritten to (the Command key's for Alt, the Control key's for Ctrl,
/// MACDRV_KEYCODE_*_WIN for Win), and that code goes through the key layout
/// like any key. A layer key (`mo1`..`mo3`) is therefore given a code no other
/// key on its side produces, mapped to MO(n) on the base layer, so it sends
/// nothing to Windows.
pub fn modifier_registry(keys: [&str; 4]) -> ([&'static str; 4], Vec<(u8, String)>) {
    fn code(as_: &str, right: bool) -> u8 {
        match (as_, right) {
            ("option", false) => 0x3A,
            ("option", true) => 0x3D,
            ("alt", false) => 0x37,
            ("alt", true) => 0x36,
            ("ctrl", false) => 0x3B,
            ("ctrl", true) => 0x3E,
            ("win", false) => 0x42,
            (_, true) => 0x44,
            (_, false) => 0x42,
        }
    }
    let layer = |k: &str| match k {
        "mo1" => Some(1u8),
        "mo2" => Some(2),
        "mo3" => Some(3),
        _ => None,
    };
    let fixed = |k: &str| -> &'static str {
        ["option", "alt", "ctrl", "win"]
            .into_iter()
            .find(|c| *c == k)
            .unwrap_or("alt")
    };
    let mut told: [Option<&'static str>; 4] = [None; 4];
    for i in 0..4 {
        if layer(keys[i]).is_none() {
            told[i] = Some(fixed(keys[i]));
        }
    }
    let mut extra = Vec::new();
    for i in 0..4 {
        let Some(n) = layer(keys[i]) else { continue };
        let right = i % 2 == 1;
        let other = told[i ^ 2].map(|o| code(o, right));
        // Win first, then Alt: never Ctrl, whose code the Control key sends.
        let as_ = ["win", "alt"]
            .into_iter()
            .find(|c| Some(code(c, right)) != other)
            .unwrap_or("win");
        told[i] = Some(as_);
        extra.push((code(as_, right), format!("MO:{n:X}")));
    }
    (told.map(|t| t.unwrap_or("alt")), extra)
}

/// The program name a game's layout is kept under: the executable's file
/// name, lower case, as Wine matches AppDefaults keys.
pub fn game_layout_key(exe_or_path: &str) -> Option<String> {
    let name = exe_or_path.rsplit(['/', '\\']).next()?.trim();
    (!name.is_empty() && name.to_ascii_lowercase().ends_with(".exe"))
        .then(|| name.to_ascii_lowercase())
}

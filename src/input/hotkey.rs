use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN,
    VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};

pub const MASK_CTRL: u32 = 1;
pub const MASK_ALT: u32 = 2;
pub const MASK_SHIFT: u32 = 4;
pub const MASK_WIN: u32 = 8;

const MODIFIERS: [(u32, &str); 4] = [
    (MASK_CTRL, "Ctrl"),
    (MASK_ALT, "Alt"),
    (MASK_SHIFT, "Shift"),
    (MASK_WIN, "Win"),
];

const NAMED_KEYS: [(&str, u32); 22] = [
    ("Up", 0x26),
    ("Down", 0x28),
    ("Left", 0x25),
    ("Right", 0x27),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("Home", 0x24),
    ("End", 0x23),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("Space", 0x20),
    ("Plus", 0xBB),
    ("Minus", 0xBD),
    ("Comma", 0xBC),
    ("Period", 0xBE),
    ("NumPlus", 0x6B),
    ("NumMinus", 0x6D),
    ("NumMultiply", 0x6A),
    ("NumDivide", 0x6F),
    ("Pause", 0x13),
    ("Scroll", 0x91),
    ("Tab", 0x09),
];

const ALIASES: [(&str, u32); 6] = [
    ("pgup", 0x21),
    ("pgdn", 0x22),
    ("ins", 0x2D),
    ("del", 0x2E),
    ("add", 0x6B),
    ("subtract", 0x6D),
];

#[derive(Clone, Copy, Debug)]
pub struct Hotkey {
    pub modifiers: HOT_KEY_MODIFIERS,
    pub vk: u32,
}

fn modifier_mask(token: &str) -> Option<u32> {
    match token {
        "ctrl" | "control" => Some(MASK_CTRL),
        "alt" => Some(MASK_ALT),
        "shift" => Some(MASK_SHIFT),
        "win" | "windows" => Some(MASK_WIN),
        _ => None,
    }
}

fn key_code(token: &str) -> Option<u32> {
    if token.len() == 1 {
        let c = token.chars().next()?.to_ascii_uppercase();
        if c.is_ascii_alphanumeric() {
            return Some(c as u32);
        }
    }
    if let Some(n) = token.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0x70 + n - 1);
        }
    }
    if let Some(n) = token
        .strip_prefix("num")
        .and_then(|n| n.parse::<u32>().ok())
    {
        if n <= 9 {
            return Some(0x60 + n);
        }
    }
    NAMED_KEYS
        .iter()
        .chain(ALIASES.iter())
        .find(|(name, _)| name.eq_ignore_ascii_case(token))
        .map(|(_, vk)| *vk)
}

pub fn key_name(vk: u32) -> Option<String> {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => Some(char::from_u32(vk)?.to_string()),
        0x60..=0x69 => Some(format!("Num{}", vk - 0x60)),
        0x70..=0x87 => Some(format!("F{}", vk - 0x70 + 1)),
        _ => NAMED_KEYS
            .iter()
            .find(|(_, code)| *code == vk)
            .map(|(name, _)| name.to_string()),
    }
}

pub fn modifiers_text(mask: u32) -> String {
    let parts: Vec<&str> = MODIFIERS
        .iter()
        .filter(|(bit, _)| mask & bit != 0)
        .map(|(_, name)| *name)
        .collect();
    if parts.is_empty() {
        "None".into()
    } else {
        parts.join("+")
    }
}

pub fn parse(text: &str) -> Result<Hotkey, String> {
    let lower = text.trim().to_ascii_lowercase();
    let mut mask = 0;
    let mut vk = None;
    for token in lower.split('+').map(str::trim).filter(|t| !t.is_empty()) {
        if let Some(m) = modifier_mask(token) {
            mask |= m;
        } else if vk.is_none() {
            vk = Some(key_code(token).ok_or_else(|| format!("key: {token}"))?);
        } else {
            return Err(format!("keys: {text}"));
        }
    }
    let vk = vk.ok_or_else(|| format!("key: {text}"))?;
    let mut modifiers = HOT_KEY_MODIFIERS(0);
    for (bit, flag) in [
        (MASK_CTRL, MOD_CONTROL),
        (MASK_ALT, MOD_ALT),
        (MASK_SHIFT, MOD_SHIFT),
        (MASK_WIN, MOD_WIN),
    ] {
        if mask & bit != 0 {
            modifiers |= flag;
        }
    }
    Ok(Hotkey { modifiers, vk })
}

pub fn format(mask: u32, vk: u32) -> Option<String> {
    let key = key_name(vk)?;
    let mut parts: Vec<String> = MODIFIERS
        .iter()
        .filter(|(bit, _)| mask & bit != 0)
        .map(|(_, name)| name.to_string())
        .collect();
    parts.push(key);
    Some(parts.join("+"))
}

pub fn display(text: &str) -> String {
    text.split('+')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| match t.to_ascii_lowercase().as_str() {
            "up" => "↑".to_string(),
            "down" => "↓".to_string(),
            "left" => "←".to_string(),
            "right" => "→".to_string(),
            "ctrl" | "control" => "Ctrl".to_string(),
            "alt" => "Alt".to_string(),
            "shift" => "Shift".to_string(),
            "win" | "windows" => "Win".to_string(),
            _ => t.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

pub fn is_modifier_key(vk: u32) -> bool {
    matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

pub fn held_modifiers() -> u32 {
    let down = |vk: u16| unsafe { GetKeyState(vk as i32) } < 0;
    let mut mask = 0;
    if down(VK_CONTROL.0) {
        mask |= MASK_CTRL;
    }
    if down(VK_MENU.0) {
        mask |= MASK_ALT;
    }
    if down(VK_SHIFT.0) {
        mask |= MASK_SHIFT;
    }
    if down(VK_LWIN.0) || down(VK_RWIN.0) {
        mask |= MASK_WIN;
    }
    mask
}

fn is_down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

pub fn modifiers_down(mask: u32) -> bool {
    let checks = [
        (MASK_CTRL, is_down(VK_CONTROL.0)),
        (MASK_ALT, is_down(VK_MENU.0)),
        (MASK_SHIFT, is_down(VK_SHIFT.0)),
        (MASK_WIN, is_down(VK_LWIN.0) || is_down(VK_RWIN.0)),
    ];
    checks.iter().all(|&(bit, down)| (mask & bit != 0) == down)
}

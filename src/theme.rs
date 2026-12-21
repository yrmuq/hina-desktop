#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemePref {
    Auto,
    Light,
    Dark,
}

impl ThemePref {
    pub fn from_str(s: &str) -> Self {
        match s {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub sidebar_bg: u32,
    pub main_bg: u32,
    pub detail_bg: u32,
    pub card_bg: u32,
    pub card_hover: u32,
    pub active_bg: u32,
    pub border: u32,
    pub ink: u32,
    pub muted: u32,
    pub accent: u32,
    pub danger: u32,
    pub p1: u32,
    pub p2: u32,
    pub p3: u32,
    pub p4: u32,
}

pub const LIGHT: Palette = Palette {
    sidebar_bg: 0xf5f5fa,
    main_bg: 0xffffff,
    detail_bg: 0xfafafe,
    card_bg: 0xf7f7fc,
    card_hover: 0xebe8f9,
    active_bg: 0xe6e1ff,
    border: 0xe5e6f0,
    ink: 0x222236,
    muted: 0x6f7086,
    accent: 0x5947ba,
    danger: 0xc23842,
    p1: 0xd9383a,
    p2: 0xe68a2e,
    p3: 0x3674c4,
    p4: 0x8f92a6,
};

pub const DARK: Palette = Palette {
    sidebar_bg: 0x161822,
    main_bg: 0x1d202d,
    detail_bg: 0x181b26,
    card_bg: 0x25293a,
    card_hover: 0x2f344a,
    active_bg: 0x352f59,
    border: 0x2e3347,
    ink: 0xedeff7,
    muted: 0x9aa0b8,
    accent: 0x9585ff,
    danger: 0xe56b73,
    p1: 0xf05d60,
    p2: 0xf2a34c,
    p3: 0x5b97e8,
    p4: 0x7c829c,
};

pub fn detect_system_dark() -> bool {
    if let Ok(theme) = std::env::var("GTK_THEME") {
        if theme.to_ascii_lowercase().contains("dark") {
            return true;
        }
    }
    if let Ok(out) = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
    {
        if String::from_utf8_lossy(&out.stdout).contains("prefer-dark") {
            return true;
        }
    }
    false
}

pub fn palette(pref: ThemePref) -> Palette {
    match pref {
        ThemePref::Light => LIGHT,
        ThemePref::Dark => DARK,
        ThemePref::Auto => {
            if detect_system_dark() {
                DARK
            } else {
                LIGHT
            }
        }
    }
}

pub fn priority_color(p: &Palette, level: i64) -> u32 {
    match level {
        1 => p.p1,
        2 => p.p2,
        3 => p.p3,
        _ => p.p4,
    }
}

pub fn parse_hex_color(s: &str) -> Option<u32> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

pub const COLOR_SWATCHES: &[&str] = &[
    "", "#e53935", "#fb8c00", "#fdd835", "#43a047", "#00897b", "#1e88e5", "#5947ba", "#d81b60",
];

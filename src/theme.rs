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

// 1-to-1 with Android MaterialTheme lightColorScheme (#5947ba, #f6f6fb, #ffffff)
pub const LIGHT: Palette = Palette {
    sidebar_bg: 0xffffff,
    main_bg: 0xf6f6fb,
    detail_bg: 0xffffff,
    card_bg: 0xffffff,
    card_hover: 0xefeef7,
    active_bg: 0xeae6fa,
    border: 0xe6e6f0,
    ink: 0x1c1b29,
    muted: 0x74768c,
    accent: 0x5947ba,
    danger: 0xc23842,
    p1: 0xd9383a,
    p2: 0xec9031,
    p3: 0x3973ba,
    p4: 0x8f92a6,
};

// 1-to-1 with Android MaterialTheme darkColorScheme (#9585ff, #161822, #1f2230)
pub const DARK: Palette = Palette {
    sidebar_bg: 0x1f2230,
    main_bg: 0x161822,
    detail_bg: 0x1f2230,
    card_bg: 0x1f2230,
    card_hover: 0x292d40,
    active_bg: 0x2e2c4a,
    border: 0x2c3044,
    ink: 0xeceef8,
    muted: 0x969cb5,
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

pub fn is_dark(pref: ThemePref) -> bool {
    match pref {
        ThemePref::Light => false,
        ThemePref::Dark => true,
        ThemePref::Auto => detect_system_dark(),
    }
}

pub fn palette(pref: ThemePref) -> Palette {
    if is_dark(pref) { DARK } else { LIGHT }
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

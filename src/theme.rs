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
    sidebar_bg: 0xf2f2f2,
    main_bg: 0xfafafa,
    detail_bg: 0xfafafa,
    card_bg: 0xffffff,
    card_hover: 0xe8e8e8,
    active_bg: 0xd9e7f6,
    border: 0xdddddd,
    ink: 0x303030,
    muted: 0x696969,
    accent: 0x2779d7,
    danger: 0xc23842,
    p1: 0xd9383a,
    p2: 0xec9031,
    p3: 0x3973ba,
    p4: 0xbcbcbc,
};

pub const DARK: Palette = Palette {
    sidebar_bg: 0x1e1e1e,
    main_bg: 0x101010,
    detail_bg: 0x151515,
    card_bg: 0x272727,
    card_hover: 0x333333,
    active_bg: 0x20354d,
    border: 0x393939,
    ink: 0xeeeeee,
    muted: 0xb5b5b5,
    accent: 0x58a1f4,
    danger: 0xe56b73,
    p1: 0xf05d60,
    p2: 0xf2a34c,
    p3: 0x5b97e8,
    p4: 0x747474,
};

pub fn is_dark(pref: ThemePref, appearance: gpui::WindowAppearance) -> bool {
    match pref {
        ThemePref::Light => false,
        ThemePref::Dark => true,
        ThemePref::Auto => {
            matches!(
                appearance,
                gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
            ) || std::env::var("GTK_THEME").is_ok_and(|t| t.to_ascii_lowercase().contains("dark"))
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

use gpui::App;
use std::borrow::Cow;
use std::path::{Path, PathBuf};

const FONT_FILES: &[&str] = &[
    "Roboto-Regular.ttf",
    "Roboto-Medium.ttf",
    "Roboto-Bold.ttf",
    "NotoColorEmoji.ttf",
];

fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(custom) = std::env::var("HINA_FONTS_DIR") {
        if !custom.is_empty() {
            dirs.push(PathBuf::from(custom));
        }
    }
    if let Ok(appdir) = std::env::var("APPDIR") {
        if !appdir.is_empty() {
            dirs.push(Path::new(&appdir).join("usr/share/hina/fonts"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin_dir) = exe.parent() {
            dirs.push(bin_dir.join("../share/hina/fonts"));
            dirs.push(bin_dir.join("fonts"));
        }
    }
    dirs.push(PathBuf::from("fonts"));
    dirs.push(PathBuf::from("/usr/share/hina/fonts"));
    dirs
}

fn system_fallbacks(name: &str) -> &'static [&'static str] {
    match name {
        "NotoColorEmoji.ttf" => &[
            "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
            "/usr/share/fonts/noto/NotoColorEmoji.ttf",
            "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
            "/usr/share/fonts/google-noto-color-emoji-fonts/NotoColorEmoji.ttf",
            "/usr/share/fonts/noto-emoji/NotoColorEmoji.ttf",
        ],
        "Roboto-Regular.ttf" => &[
            "/usr/share/fonts/truetype/roboto/unhinted/RobotoTTF/Roboto-Regular.ttf",
            "/usr/share/fonts/truetype/roboto/Roboto-Regular.ttf",
            "/usr/share/fonts/TTF/Roboto-Regular.ttf",
            "/usr/share/fonts/google-roboto/Roboto-Regular.ttf",
        ],
        "Roboto-Medium.ttf" => &[
            "/usr/share/fonts/truetype/roboto/unhinted/RobotoTTF/Roboto-Medium.ttf",
            "/usr/share/fonts/truetype/roboto/Roboto-Medium.ttf",
            "/usr/share/fonts/TTF/Roboto-Medium.ttf",
            "/usr/share/fonts/google-roboto/Roboto-Medium.ttf",
        ],
        "Roboto-Bold.ttf" => &[
            "/usr/share/fonts/truetype/roboto/unhinted/RobotoTTF/Roboto-Bold.ttf",
            "/usr/share/fonts/truetype/roboto/Roboto-Bold.ttf",
            "/usr/share/fonts/TTF/Roboto-Bold.ttf",
            "/usr/share/fonts/google-roboto/Roboto-Bold.ttf",
        ],
        _ => &[],
    }
}

pub fn load_bundled_fonts(cx: &mut App) {
    let dirs = search_dirs();
    let mut loaded: Vec<Cow<'static, [u8]>> = Vec::new();
    for file in FONT_FILES {
        let mut found = None;
        for d in &dirs {
            let candidate = d.join(file);
            if candidate.is_file() {
                found = Some(candidate);
                break;
            }
        }
        if found.is_none() {
            for sys in system_fallbacks(file) {
                let p = PathBuf::from(sys);
                if p.is_file() {
                    found = Some(p);
                    break;
                }
            }
        }
        if let Some(path) = found {
            if let Ok(bytes) = std::fs::read(&path) {
                loaded.push(Cow::Owned(bytes));
            }
        }
    }
    if !loaded.is_empty() {
        let _ = cx.text_system().add_fonts(loaded);
    }
}

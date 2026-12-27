use gpui::{App, RenderImage};
use harfrust::{FontRef, ShapeOptions, ShaperData, UnicodeBuffer};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use ttf_parser::{Face, GlyphId, RasterImageFormat};

const CANTARELL: &[u8] = include_bytes!("../assets/Cantarell-Regular.otf");

const FONT_FILES: &[&str] = &[
    "Roboto-Regular.ttf",
    "Roboto-Medium.ttf",
    "Roboto-Bold.ttf",
    "NotoColorEmoji.ttf",
];

struct EmojiAtlas {
    bytes: Vec<u8>,
    cache: Mutex<HashMap<String, Option<Arc<RenderImage>>>>,
}

static EMOJI_ATLAS: OnceLock<EmojiAtlas> = OnceLock::new();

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

fn find_font_bytes(file: &str) -> Option<Vec<u8>> {
    for d in search_dirs() {
        let candidate = d.join(file);
        if candidate.is_file() {
            if let Ok(bytes) = std::fs::read(&candidate) {
                return Some(bytes);
            }
        }
    }
    for sys in system_fallbacks(file) {
        let p = PathBuf::from(sys);
        if p.is_file() {
            if let Ok(bytes) = std::fs::read(&p) {
                return Some(bytes);
            }
        }
    }
    None
}

/// Extract raw full-color PNG bytes for any emoji sequence (single codepoint,
/// variation selector, ZWJ sequence, flag, keycap) directly from CBDT/CBLC.
pub fn extract_emoji_png(font_bytes: &[u8], emoji: &str) -> Option<Vec<u8>> {
    let trimmed = emoji.trim();
    if trimmed.is_empty() {
        return None;
    }
    let font_ref = FontRef::new(font_bytes).ok()?;
    let shaper_data = ShaperData::new(&font_ref);
    let shaper = shaper_data.shaper(&font_ref).build();
    let face = Face::parse(font_bytes, 0).ok()?;

    // Try exact sequence first, then with U+FE0F emoji presentation selector if needed.
    let candidates = [trimmed.to_owned(), format!("{trimmed}\u{fe0f}")];
    for text in candidates {
        let mut buf = UnicodeBuffer::new();
        buf.push_str(&text);
        buf.guess_segment_properties();
        let glyphs = shaper.shape(buf, ShapeOptions::default());
        for info in glyphs.glyph_infos() {
            if info.glyph_id == 0 {
                continue;
            }
            if let Ok(gid) = u16::try_from(info.glyph_id) {
                if let Some(raster) = face.glyph_raster_image(GlyphId(gid), u16::MAX) {
                    if raster.format == RasterImageFormat::PNG && !raster.data.is_empty() {
                        return Some(raster.data.to_vec());
                    }
                }
            }
        }
    }
    None
}

fn decode_render_image(png_bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let dyn_img = image::load_from_memory_with_format(png_bytes, image::ImageFormat::Png).ok()?;
    let mut rgba = dyn_img.into_rgba8();
    // GPUI RenderImage expects BGRA pixel order.
    for px in rgba.pixels_mut() {
        px.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(rgba)])))
}

/// Return a cached GPU RenderImage extracted directly from our bundled NotoColorEmoji.ttf,
/// completely bypassing host fontconfig / DejaVu Sans / Noto Sans Symbols / COLRv1 conflicts.
pub fn emoji_image(em: &str) -> Option<Arc<RenderImage>> {
    let atlas = EMOJI_ATLAS.get()?;
    if let Ok(guard) = atlas.cache.lock() {
        if let Some(cached) = guard.get(em) {
            return cached.clone();
        }
    }
    let decoded = extract_emoji_png(&atlas.bytes, em).and_then(|png| decode_render_image(&png));
    if let Ok(mut guard) = atlas.cache.lock() {
        guard.insert(em.to_owned(), decoded.clone());
    }
    decoded
}

pub fn load_bundled_fonts(cx: &mut App) {
    let mut loaded: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(CANTARELL),
        Cow::Borrowed(include_bytes!("../assets/Cantarell-Bold.otf")),
    ];
    for file in FONT_FILES {
        if let Some(bytes) = find_font_bytes(file) {
            if *file == "NotoColorEmoji.ttf" {
                let _ = EMOJI_ATLAS.set(EmojiAtlas {
                    bytes: bytes.clone(),
                    cache: Mutex::new(HashMap::new()),
                });
            }
            loaded.push(Cow::Owned(bytes));
        }
    }
    let _ = cx.text_system().add_fonts(loaded);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_cantarell_covers_both_interface_languages() {
        let font = Face::parse(CANTARELL, 0).unwrap();
        for ch in "HinaСвойстваЁё".chars() {
            assert!(font.glyph_index(ch).is_some(), "missing glyph for {ch}");
        }
    }

    #[test]
    fn extracts_noto_cbdt_pngs_when_font_present() {
        let Some(bytes) = find_font_bytes("NotoColorEmoji.ttf") else {
            return;
        };
        for em in [
            "📥",
            "☀️",
            "🌙",
            "📆",
            "🔁",
            "✅",
            "🗑️",
            "📂",
            "😀",
            "🏠",
            "💻",
            "❤️",
            "👨‍💻",
            "🇷🇺",
        ] {
            let png = extract_emoji_png(&bytes, em)
                .unwrap_or_else(|| panic!("missing CBDT PNG for emoji {em}"));
            assert!(png.starts_with(b"\x89PNG"), "invalid PNG header for {em}");
            assert!(decode_render_image(&png).is_some());
        }
    }
}

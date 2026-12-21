use std::collections::HashMap;
use std::path::{Path, PathBuf};

const EMBED_EN: &str = include_str!("../languages/English.ini");
const EMBED_RU: &str = include_str!("../languages/Russian.ini");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LangPref {
    Auto,
    En,
    Ru,
}

impl LangPref {
    pub fn from_str(s: &str) -> Self {
        match s {
            "en" => Self::En,
            "ru" => Self::Ru,
            _ => Self::Auto,
        }
    }
}

pub struct Catalog {
    en: HashMap<u32, String>,
    ru: HashMap<u32, String>,
}

fn parse_ini(raw: &str) -> HashMap<u32, String> {
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut map = HashMap::new();
    for line in clean.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
            continue;
        }
        let Some((id_str, rest)) = trimmed.split_once('=') else {
            continue;
        };
        let Ok(id) = id_str.trim().parse::<u32>() else {
            continue;
        };
        let translated = match rest.split_once('=') {
            Some((_, tr)) => tr.trim(),
            None => rest.trim(),
        };
        if !translated.is_empty() {
            map.insert(id, translated.to_owned());
        }
    }
    map
}

fn safe_load_file(dir: &Path, filename: &str) -> Option<String> {
    if filename.contains('/') || filename.contains("..") {
        return None;
    }
    let path = dir.join(filename);
    if !path.is_file() {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn find_language_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("../share/hina/languages"));
            candidates.push(parent.join("languages"));
        }
    }
    candidates.push(PathBuf::from("/app/share/hina/languages"));
    candidates.push(PathBuf::from("/usr/share/hina/languages"));
    candidates.push(PathBuf::from("languages"));
    candidates.into_iter().find(|p| p.is_dir())
}

impl Catalog {
    pub fn load() -> Self {
        let dir = find_language_dir();
        let en_raw = dir
            .as_deref()
            .and_then(|d| safe_load_file(d, "English.ini"))
            .unwrap_or_else(|| EMBED_EN.to_owned());
        let ru_raw = dir
            .as_deref()
            .and_then(|d| safe_load_file(d, "Russian.ini"))
            .unwrap_or_else(|| EMBED_RU.to_owned());
        Self {
            en: parse_ini(&en_raw),
            ru: parse_ini(&ru_raw),
        }
    }

    pub fn detect_system_ru() -> bool {
        for key in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(key) {
                let first = val.split(':').next().unwrap_or("").trim();
                if !first.is_empty() {
                    return first.to_ascii_lowercase().starts_with("ru");
                }
            }
        }
        false
    }

    pub fn is_ru(&self, pref: LangPref) -> bool {
        match pref {
            LangPref::Ru => true,
            LangPref::En => false,
            LangPref::Auto => Self::detect_system_ru(),
        }
    }

    pub fn get(&self, pref: LangPref, id: u32) -> &str {
        if self.is_ru(pref) {
            if let Some(v) = self.ru.get(&id).filter(|s| !s.is_empty()) {
                return v.as_str();
            }
        }
        self.en.get(&id).map(String::as_str).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loads_bom_and_falls_back_to_english() {
        let parsed = parse_ini("\u{feff}; code = ru\n1 = Search = Поиск\n2 = Missing =\n");
        assert_eq!(parsed.get(&1).map(String::as_str), Some("Поиск"));
        assert!(!parsed.contains_key(&2));
        let cat = Catalog::load();
        assert_eq!(cat.get(LangPref::En, 1), "Search");
        assert_eq!(cat.get(LangPref::Ru, 1), "Поиск");
    }
}

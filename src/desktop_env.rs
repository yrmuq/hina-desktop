use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn autostart_path() -> Option<PathBuf> {
    let config = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".config"))
        })?;
    Some(
        config
            .join("autostart")
            .join("io.github.yrmuq.hina.desktop"),
    )
}

pub fn is_autostart_enabled() -> bool {
    autostart_path().is_some_and(|p| p.is_file())
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let path =
        autostart_path().ok_or_else(|| "HINA-DESK08 Cannot resolve XDG_CONFIG_HOME".to_owned())?;
    if !enabled {
        if path.exists() {
            fs::remove_file(&path)
                .map_err(|_| "HINA-DESK08 Cannot remove autostart entry".to_owned())?;
        }
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| "HINA-DESK08 Cannot create autostart dir".to_owned())?;
    }
    let exec = std::env::var("APPIMAGE")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .map(|p| p.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "hina-desktop".into());
    let safe_exec = exec
        .replace('\n', "")
        .replace('\r', "")
        .replace('%', "%%")
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let quoted_exec = if safe_exec.contains([' ', '\t']) {
        format!("\"{safe_exec}\"")
    } else {
        safe_exec
    };
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Hina\nExec={quoted_exec}\nIcon=io.github.yrmuq.hina\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    );
    fs::write(&path, entry).map_err(|_| "HINA-DESK08 Cannot write autostart entry".to_owned())
}

/// Read PNG or JPEG bytes from Wayland (`wl-paste`) or X11 (`xclip`) clipboard without a shell.
pub fn read_clipboard_image() -> Result<Vec<u8>, String> {
    if std::env::var("WAYLAND_DISPLAY").is_ok() {
        for mime in ["image/png", "image/jpeg", "image/webp"] {
            if let Ok(out) = Command::new("wl-paste")
                .args(["--no-newline", "--type", mime])
                .output()
            {
                if out.status.success() && !out.stdout.is_empty() {
                    return Ok(out.stdout);
                }
            }
        }
    }
    if std::env::var("DISPLAY").is_ok() {
        for mime in ["image/png", "image/jpeg"] {
            if let Ok(out) = Command::new("xclip")
                .args(["-selection", "clipboard", "-t", mime, "-o"])
                .output()
            {
                if out.status.success() && !out.stdout.is_empty() {
                    return Ok(out.stdout);
                }
            }
        }
    }
    Err("HINA-DESK05 No image found in clipboard (install wl-clipboard or xclip)".into())
}

/// Install the chosen app icon into XDG hicolor icons (skipped inside Flatpak sandboxes).
pub fn install_user_icon(bytes: &[u8]) {
    if std::env::var("FLATPAK_ID").is_ok() {
        return;
    }
    let data_home = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".local/share"))
        });
    if let Some(dir) = data_home.map(|d| d.join("icons/hicolor/256x256/apps")) {
        if fs::create_dir_all(&dir).is_ok() {
            let _ = fs::write(dir.join("io.github.yrmuq.hina.png"), bytes);
        }
    }
}

use serde::{Deserialize, Serialize};
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathMapping {
    pub remote: String,
    pub local: String,
}

pub fn resolve_resource(raw: &str, mappings: &[PathMapping]) -> String {
    let trimmed = raw.trim();
    for m in mappings {
        if !m.remote.is_empty() && !m.local.is_empty() {
            let remote = m.remote.trim_end_matches('/');
            if let Some(rest) = trimmed.strip_prefix(remote) {
                if rest.is_empty() || rest.starts_with('/') {
                    let local = m.local.trim_end_matches('/');
                    return format!("{local}{rest}");
                }
            }
        }
    }
    trimmed.to_owned()
}

pub fn open_web_url(raw: &str) -> Result<(), String> {
    let parsed = url::Url::parse(raw.trim()).map_err(|_| "HINA-DESK07 Invalid URL".to_owned())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("HINA-DESK07 Only HTTP/HTTPS URLs are supported".into());
    }
    Command::new("xdg-open")
        .arg(parsed.as_str())
        .spawn()
        .map_err(|_| "HINA-DESK07 Cannot launch xdg-open".to_owned())?;
    Ok(())
}

pub fn open_resource(raw: &str, mappings: &[PathMapping]) -> Result<(), String> {
    let resolved = resolve_resource(raw, mappings);
    if resolved.is_empty() || resolved.chars().any(char::is_control) {
        return Err("HINA-DESK07 Invalid resource path".into());
    }
    if resolved.contains("://") {
        let parsed =
            url::Url::parse(&resolved).map_err(|_| "HINA-DESK07 Invalid URI".to_owned())?;
        if !matches!(
            parsed.scheme(),
            "file" | "smb" | "nfs" | "sftp" | "https" | "http"
        ) {
            return Err("HINA-DESK07 Unsupported URI scheme".into());
        }
    }
    // Pass target as a single argument, never through a shell.
    if resolved.starts_with('-') {
        Command::new("xdg-open")
            .arg("--")
            .arg(&resolved)
            .spawn()
            .map_err(|_| "HINA-DESK07 Cannot open resource".to_owned())?;
    } else {
        Command::new("xdg-open")
            .arg(&resolved)
            .spawn()
            .map_err(|_| "HINA-DESK07 Cannot open resource".to_owned())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_smb_and_nfs_prefixes() {
        let maps = vec![
            PathMapping {
                remote: "smb://nas/storage".into(),
                local: "/mnt/storage".into(),
            },
            PathMapping {
                remote: "nfs://nas/export/docs/".into(),
                local: "/mnt/docs/".into(),
            },
        ];
        assert_eq!(
            resolve_resource("smb://nas/storage/plan.pdf", &maps),
            "/mnt/storage/plan.pdf"
        );
        assert_eq!(
            resolve_resource("nfs://nas/export/docs/a.txt", &maps),
            "/mnt/docs/a.txt"
        );
        assert_eq!(
            resolve_resource("/home/user/notes", &maps),
            "/home/user/notes"
        );
    }
}

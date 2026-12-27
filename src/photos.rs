use crate::{
    store::{Session, txt, uid},
    vault::Vault,
};
use image::{ImageFormat, ImageReader, Limits};
use serde_json::{Value as V, json};
use std::{
    fs,
    io::{Cursor, Read, Write},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};
use uuid::Uuid;

const MAX: usize = 8 * 1024 * 1024;
type Result<T> = std::result::Result<T, String>;

fn invalid() -> String {
    "HINA-DESK05 JPEG / PNG / WebP · 8 MiB · 16 MP".into()
}
fn uuid(id: &str) -> Result<Uuid> {
    id.parse().map_err(|_| invalid())
}
fn decode(bytes: &[u8]) -> Result<image::DynamicImage> {
    if bytes.len() > MAX {
        return Err(invalid());
    }
    let fmt = image::guess_format(bytes).map_err(|_| invalid())?;
    if !matches!(
        fmt,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP
    ) {
        return Err(invalid());
    }
    let reader = || ImageReader::with_format(Cursor::new(bytes), fmt);
    let (w, h) = reader().into_dimensions().map_err(|_| invalid())?;
    if w == 0 || h == 0 || w > 8192 || h > 8192 || u64::from(w) * u64::from(h) > 16_000_000 {
        return Err(invalid());
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(128 * 1024 * 1024);
    let mut r = reader();
    r.limits(limits);
    r.decode().map_err(|_| invalid())
}
fn upload_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(code) => format!("HTTP {code}"),
        _ => "Offline".to_owned(),
    }
}

fn agent(s: &Session) -> Result<ureq::Agent> {
    if !url::Url::parse(&s.host).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none()
    }) {
        return Err("HINA-DESK05 HTTPS required".into());
    }
    Ok(ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into())
}
fn save(path: PathBuf, key: &Vault, aad: &str, data: &[u8]) -> Result<()> {
    let temp = path.with_file_name(uid());
    let mut file = fs::File::create_new(&temp).map_err(|_| invalid())?;
    file.write_all(&key.encrypt(aad, data))
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::rename(temp, path))
        .map_err(|_| invalid())
}

#[derive(Clone)]
pub struct Photos(pub Arc<Vault>, pub PathBuf);
impl Photos {
    pub fn stage_bytes(&self, profile: &str, bytes: &[u8]) -> Result<V> {
        fs::create_dir_all(&self.1).map_err(|_| invalid())?;
        decode(bytes)?;
        let id = uid();
        save(self.1.join(&id), &self.0, &format!("{profile}|{id}"), bytes)?;
        Ok(json!({"staged": id}))
    }

    pub fn stage(&self, profile: &str, paths: Vec<PathBuf>, space: usize) -> Result<Vec<V>> {
        if paths.len() > space {
            return Err(invalid());
        }
        fs::create_dir_all(&self.1).map_err(|_| invalid())?;
        let mut out = Vec::new();
        for path in paths {
            if !path.is_file() {
                return Err(invalid());
            }
            let mut bytes = Vec::new();
            fs::File::open(path)
                .map_err(|_| invalid())?
                .take(MAX as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| invalid())?;
            out.push(self.stage_bytes(profile, &bytes)?);
        }
        Ok(out)
    }

    fn original(&self, profile: &str, id: &str) -> Result<Vec<u8>> {
        let id = uuid(id)?;
        let data = fs::read(self.1.join(id.to_string())).map_err(|_| invalid())?;
        self.0
            .decrypt(&format!("{profile}|{id}"), &data)
            .ok_or_else(invalid)
    }

    pub fn rekey_staged(&self, from_profile: &str, to_profile: &str, id: &str) -> Result<String> {
        let bytes = self.original(from_profile, id)?;
        let new_id = uid();
        save(
            self.1.join(&new_id),
            &self.0,
            &format!("{to_profile}|{new_id}"),
            &bytes,
        )?;
        Ok(new_id)
    }

    pub fn prepare(&self, s: &Session, profile: &str, edit: &V) -> Result<V> {
        let mut edit = edit.clone();
        for k in ["base", "body"] {
            let Some(item) = edit.get_mut(k) else {
                continue;
            };
            let project = txt(item, "project").to_string();
            let Some(images) = item.get_mut("images").and_then(V::as_array_mut) else {
                continue;
            };
            for entry in images {
                let Some(staged) = entry["staged"].as_str() else {
                    continue;
                };
                let id = uuid(staged)?;
                let project = uuid(&project)?;
                let map = self.1.join(format!("{project}-{id}.ref"));
                let aad = format!("{profile}|{project}|{id}");
                let upload = if map.exists() {
                    let data = fs::read(map).map_err(|_| invalid())?;
                    let plain = self.0.decrypt(&aad, &data).ok_or_else(invalid)?;
                    uuid(std::str::from_utf8(&plain).map_err(|_| invalid())?)?
                } else {
                    let bytes = self.original(profile, staged)?;
                    let mut r = agent(s)?
                        .post(format!(
                            "{}/api/v1/uploads/{project}",
                            s.host.trim_end_matches('/')
                        ))
                        .header("authorization", format!("Bearer {}", s.access_token()))
                        .send(&bytes[..])
                        .map_err(upload_error)?;
                    if !r.status().is_success() {
                        return Err(format!("HTTP {}", r.status().as_u16()));
                    }
                    let reply: V = r.body_mut().read_json().map_err(|_| invalid())?;
                    let upload = uuid(txt(&reply, "uploadId"))?;
                    save(map, &self.0, &aad, upload.to_string().as_bytes())?;
                    upload
                };
                *entry = json!({"uploadId": upload.to_string()});
            }
        }
        Ok(edit)
    }

    pub fn preview(
        &self,
        s: Option<&Session>,
        profile: &str,
        item: &V,
        thumb: bool,
    ) -> Result<Arc<gpui::Image>> {
        let bytes = if let Some(id) = item["staged"].as_str() {
            self.original(profile, id)?
        } else {
            let s = s.ok_or_else(invalid)?;
            let id = uuid(txt(item, "uploadId"))?;
            let suffix = if thumb { "?thumb=1" } else { "" };
            let mut r = agent(s)?
                .get(format!(
                    "{}/api/v1/images/{id}{suffix}",
                    s.host.trim_end_matches('/')
                ))
                .header("authorization", format!("Bearer {}", s.access_token()))
                .call()
                .map_err(|_| invalid())?;
            if !r.status().is_success() {
                return Err(invalid());
            }
            r.body_mut()
                .with_config()
                .limit(MAX as u64)
                .read_to_vec()
                .map_err(|_| invalid())?
        };
        let mut png = Cursor::new(Vec::new());
        decode(&bytes)?
            .thumbnail(800, 600)
            .write_to(&mut png, ImageFormat::Png)
            .map_err(|_| invalid())?;
        Ok(Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Png,
            png.into_inner(),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upload_rejections_are_not_network_errors() {
        for status in [400, 401, 403, 413, 429, 503] {
            assert_eq!(
                upload_error(ureq::Error::StatusCode(status)),
                format!("HTTP {status}")
            );
        }
    }

    #[test]
    fn encrypted_offline_picture() {
        let folder = std::env::temp_dir().join(uid());
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE profiles(id TEXT,body BLOB)")
            .unwrap();
        let photos = Photos(Arc::new(Vault::open(&folder, &db)), folder.clone());
        let path = folder.join("one.png");
        image::DynamicImage::new_rgb8(5, 5).save(&path).unwrap();
        let result = photos.stage("A", vec![path], 100).unwrap();
        assert!(photos.preview(None, "A", &result[0], false).is_ok());
        assert!(photos.preview(None, "B", &result[0], false).is_err());
        assert!(
            photos
                .preview(None, "A", &json!({"staged": "../file"}), false)
                .is_err()
        );
        assert!(decode(b"not an image").is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}

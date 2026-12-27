use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, AeadInOut, Payload},
};
use rusqlite::{Connection, params};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

pub struct Vault(Aes256Gcm);
fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    fs::File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut bytes)
        .unwrap();
    bytes
}
impl Vault {
    pub fn open(path: &Path, db: &Connection) -> Self {
        fs::create_dir_all(path).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        let file = path.join("profiles.key");
        if !file.exists() {
            let existing: bool = db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM profiles WHERE typeof(body)='blob')",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(
                !existing,
                "Restore the original Hina profiles.key to open encrypted data"
            );
            let mut out = OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&file)
                .unwrap();
            out.write_all(&random::<32>()).unwrap();
            out.sync_all().unwrap();
        }
        let key = fs::read(file).expect("Cannot read Hina profile key");
        let vault = Self(Aes256Gcm::new_from_slice(&key).expect("Invalid Hina profile key"));
        db.execute_batch("PRAGMA secure_delete=ON; BEGIN IMMEDIATE;")
            .unwrap();
        let old: Vec<(String, String)> = db
            .prepare("SELECT id,body FROM profiles WHERE typeof(body)='text'")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for (id, plain) in &old {
            let blob = vault.encrypt(id, plain.as_bytes());
            db.execute("UPDATE profiles SET body=?1 WHERE id=?2", params![blob, id])
                .unwrap();
        }
        db.execute_batch("COMMIT").unwrap();
        if !old.is_empty() {
            db.execute_batch("VACUUM").unwrap()
        }
        vault
    }
    pub fn encrypt_profile(&self, profile: &serde_json::Value) -> Vec<u8> {
        let nonce = random::<12>();
        let mut bytes = nonce.to_vec();
        serde_json::to_writer(&mut bytes, profile).expect("Cannot serialize Hina profile");
        let tag = self
            .0
            .encrypt_inout_detached(
                &Nonce::from(nonce),
                crate::store::txt(profile, "id").as_bytes(),
                (&mut bytes[12..]).into(),
            )
            .unwrap();
        bytes.extend_from_slice(&tag);
        bytes
    }
    pub fn encrypt(&self, id: &str, data: &[u8]) -> Vec<u8> {
        let nonce = random::<12>();
        let mut bytes = nonce.to_vec();
        bytes.extend(
            self.0
                .encrypt(
                    &Nonce::from(nonce),
                    Payload {
                        msg: data,
                        aad: id.as_bytes(),
                    },
                )
                .unwrap(),
        );
        bytes
    }
    pub fn decrypt(&self, id: &str, data: &[u8]) -> Option<Vec<u8>> {
        let (nonce, msg) = data.split_at_checked(12)?;
        let nonce: [u8; 12] = nonce.try_into().ok()?;
        self.0
            .decrypt(
                &Nonce::from(nonce),
                Payload {
                    msg,
                    aad: id.as_bytes(),
                },
            )
            .ok()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrate_and_authenticate() {
        let path = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE profiles(id TEXT PRIMARY KEY,body TEXT); INSERT INTO profiles VALUES('a','sensitive')").unwrap();
        let vault = Vault::open(&path, &db);
        let mut blob: Vec<u8> = db
            .query_row("SELECT body FROM profiles", [], |r| r.get(0))
            .unwrap();
        assert!(!blob.windows(9).any(|s| s == b"sensitive"));
        assert_eq!(vault.decrypt("a", &blob).unwrap(), b"sensitive");
        assert!(vault.decrypt("b", &blob).is_none());
        let profile = serde_json::json!({"id":"a","tasks":[{"title":"Встреча"}]});
        let saved = vault.encrypt_profile(&profile);
        assert_eq!(
            vault.decrypt("a", &saved).unwrap(),
            serde_json::to_vec(&profile).unwrap()
        );
        assert!(vault.decrypt("b", &saved).is_none());
        blob[15] ^= 1;
        assert!(vault.decrypt("a", &blob).is_none());
        fs::remove_dir_all(path).unwrap();
    }
}

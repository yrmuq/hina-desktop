use crate::{repeats, vault::Vault};
use chrono::{Datelike, Days, Local, NaiveDate};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value as V, json};
use std::io::Read;
use std::time::Duration;
use uuid::Uuid;
pub fn uid() -> String {
    Uuid::new_v4().to_string()
}
pub fn seed() -> String {
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut bytes)
        .unwrap();
    bytes
        .iter()
        .map(|n| b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"[(n % 32) as usize] as char)
        .collect()
}
pub fn day(offset: u64) -> String {
    (Local::now().date_naive() + Days::new(offset)).to_string()
}
pub fn txt<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
pub fn rows<'a>(v: &'a V, k: &str) -> &'a [V] {
    v[k].as_array().map(Vec::as_slice).unwrap_or_default()
}
pub fn empty() -> V {
    json!({"id":"local","projects":[{"id":"inbox","name":"inbox"},{"id":"date","name":"date"}],"tasks":[],"pending":[],"create":[]})
}
pub fn bound(s: &V, name: &str) -> String {
    rows(s, "projects")
        .iter()
        .find(|p| p["name"] == name)
        .map(|p| txt(p, "id").to_owned())
        .unwrap_or_default()
}
pub fn route(s: &V, b: &mut V) {
    if txt(b, "day").is_empty() && b["project"] == bound(s, "date") {
        b["project"] = json!(bound(s, "inbox"))
    }
    if !txt(b, "day").is_empty() && b["project"] == bound(s, "inbox") {
        b["project"] = json!(bound(s, "date"))
    }
}
pub fn matches_view(s: &V, t: &V, view: &str, now: &str, next: &str) -> bool {
    if t["deleted"] == true {
        return view == "trash";
    }
    if t["done"] == true {
        return view == "completed"
            || (t["daily"] != true
                && t["project"] == view
                && rows(s, "projects")
                    .iter()
                    .any(|p| p["id"] == view && p["shared"] == true));
    }
    let due = txt(t, "day");
    match view {
        "inbox" => t["project"] == bound(s, "inbox"),
        "today" => !due.is_empty() && due <= now,
        "tomorrow" => due == next,
        "next" => due >= next,
        "recurring" => t["daily"] == true,
        "completed" | "trash" => false,
        _ => t["project"] == view,
    }
}
pub fn count(t: &V, today: &str) -> String {
    if t["daily"] == true && t["done"] != true {
        if let (Ok(d), Ok(n)) = (
            txt(t, "day").parse::<NaiveDate>(),
            today.parse::<NaiveDate>(),
        ) {
            if d < n {
                return format!("  ×{}", repeats::missed(t, n).unwrap_or(1));
            }
        }
    }
    String::new()
}
pub fn apply(s: &mut V, mut b: V, project: bool) {
    let k = if project { "projects" } else { "tasks" };
    if !project {
        route(s, &mut b)
    }
    let local = s["id"] == "local";
    let list = s[k].as_array_mut().unwrap();
    let before = list
        .iter()
        .position(|t| t["id"] == b["id"])
        .map(|i| list.remove(i));
    if local
        && !project
        && b["daily"] == true
        && b["done"] == true
        && before.as_ref().is_some_and(|t| t["done"] != true)
    {
        if let Ok(date) = txt(&b, "day").parse::<NaiveDate>() {
            let mut next = b.clone();
            next["id"] = json!(uid());
            next["anchorDay"] = json!(b["anchorDay"].as_u64().unwrap_or(date.day() as u64));
            next["day"] = json!(
                repeats::next(&b, Local::now().date_naive())
                    .unwrap_or(date)
                    .to_string()
            );
            if let Some(items) = next.get_mut("subtasks").and_then(V::as_array_mut) {
                for item in items {
                    item["done"] = json!(false)
                }
            }
            next["done"] = json!(false);
            list.push(next);
        }
    }
    list.insert(0, b.clone());
    if s["id"] != "local" {
        if project {
            s["create"].as_array_mut().unwrap().push(b)
        } else {
            s["pending"]
                .as_array_mut()
                .unwrap()
                .push(json!({"base":before,"body":b,"mutation":uid()}))
        }
    }
}
pub struct Store(Connection, pub crate::photos::Photos);
impl Store {
    pub fn open() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::var("XDG_DATA_HOME")
            .unwrap_or_else(|_| format!("{}/.local/share", std::env::var("HOME").unwrap()));
        let path = std::path::Path::new(&root).join("hina");
        std::fs::create_dir_all(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let db = Connection::open(path.join("tasks.sqlite")).unwrap();
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS profiles(id TEXT PRIMARY KEY,body TEXT NOT NULL)",
        )
        .unwrap();
        let config = std::env::var("XDG_CONFIG_HOME")
            .unwrap_or_else(|_| format!("{}/.config", std::env::var("HOME").unwrap()));
        let vault = Vault::open(&std::path::Path::new(&config).join("hina"), &db);
        Self(
            db,
            crate::photos::Photos(std::sync::Arc::new(vault), path.join("pictures")),
        )
    }
    pub fn load(&self, id: &str) -> V {
        self.0
            .query_row("SELECT body FROM profiles WHERE id=?1", [id], |r| {
                r.get::<_, Vec<u8>>(0)
            })
            .optional()
            .unwrap()
            .map(|x| {
                serde_json::from_slice(
                    &self
                        .1
                        .0
                        .decrypt(id, &x)
                        .expect("Cannot decrypt Hina profile"),
                )
                .expect("Invalid stored profile")
            })
            .unwrap_or_else(|| {
                if id == "local" {
                    empty()
                } else {
                    json!({"id":id,"projects":[],"tasks":[],"pending":[],"create":[]})
                }
            })
    }
    pub fn save(&self, s: &V) -> bool {
        self.0
            .execute(
                "INSERT OR REPLACE INTO profiles VALUES(?1,?2)",
                params![
                    txt(s, "id"),
                    self.1.0.encrypt(txt(s, "id"), s.to_string().as_bytes())
                ],
            )
            .is_ok()
    }
}
#[derive(Clone)]
pub struct Session {
    pub host: String,
    pub token: String,
    pub refresh: String,
    pub renew_at: i64,
}
impl Session {
    pub fn credentials(&mut self, data: &V) -> Result<(), String> {
        if txt(data, "token").len() != 64 || txt(data, "refresh").len() != 64 {
            return Err("Invalid session".into());
        }
        self.token = txt(data, "token").to_owned();
        self.refresh = txt(data, "refresh").to_owned();
        self.renew_at = chrono::Utc::now().timestamp() + 720;
        Ok(())
    }
    pub fn renew(&mut self, id: &str) -> Result<(), String> {
        if (1..=720).contains(&(self.renew_at - chrono::Utc::now().timestamp())) {
            return Ok(());
        }
        let data = self.call("refresh", &json!({"refresh":self.refresh}))?;
        if id.split_once('|').map(|x| x.1) != data["id"].as_str() {
            return Err("Wrong account".into());
        }
        self.credentials(&data)?;
        let _ = self.remember(id);
        Ok(())
    }
    pub fn call(&self, path: &str, data: &V) -> Result<V, String> {
        let url = self.host.trim_end_matches('/');
        if !url.starts_with("https://") || url.contains(['@', '?', '#']) {
            return Err("HTTPS required".into());
        }
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(15)))
            .build()
            .into();
        let mut req = agent.post(format!("{url}/api/v1/{path}"));
        if path != "refresh" && !self.token.is_empty() {
            req = req.header("authorization", format!("Bearer {}", self.token))
        }
        let mut reply = req.send_json(data).map_err(|e| match e {
            ureq::Error::StatusCode(c) => format!("HTTP {c}"),
            _ => "Offline".to_owned(),
        })?;
        if !reply.status().is_success() {
            return Err("Connection refused".into());
        }
        reply
            .body_mut()
            .read_json()
            .map_err(|_| "Invalid response".into())
    }
    pub fn sync(&self, s: &V, photos: &crate::photos::Photos) -> Result<V, String> {
        for p in rows(s, "create") {
            self.call("projects", p)?;
        }
        let prepared = batch(s)
            .iter()
            .map(|edit| photos.prepare(self, txt(s, "id"), edit))
            .collect::<Result<Vec<_>, _>>()?;
        let changes = prepared.iter().collect::<Vec<_>>();
        let mut reply = match self.call("sync", &json!({"changes":changes})) {
            Err(e) if e == "HTTP 409" => {
                let mut blocked = Vec::new();
                // The failed batch rolled back. Retry each task as one unit, keeping mutation IDs.
                let mut groups = std::collections::BTreeMap::<String, Vec<&V>>::new();
                for edit in changes {
                    groups
                        .entry(txt(&edit["body"], "id").into())
                        .or_default()
                        .push(edit);
                }
                for (id, group) in groups {
                    match self.call("sync", &json!({"changes":group})) {
                        Err(msg) if msg == "HTTP 409" => blocked.push(id),
                        Err(other) => return Err(other),
                        _ => (),
                    }
                }
                let mut snapshot = self.call("sync", &json!({"changes":[]}))?;
                snapshot["blocked"] = json!(blocked);
                snapshot
            }
            other => other?,
        };
        if !reply["projects"].is_array() || !reply["tasks"].is_array() {
            return Err("Invalid response".into());
        }
        if reply.get("blocked").is_none() {
            reply["blocked"] = json!([])
        }
        Ok(reply)
    }
}
pub fn batch(s: &V) -> Vec<&V> {
    let mut bytes = 0;
    rows(s, "pending")
        .iter()
        .take(100)
        .take_while(|c| {
            bytes += c.to_string().len() + 1;
            bytes < 950000
        })
        .collect()
}
pub fn reconcile(mut s: V, reply: &V, n: usize, p: usize) -> V {
    let blocked = rows(reply, "blocked");
    let mut drafts = rows(&s, "drafts").to_vec();
    for task in rows(&s, "tasks") {
        if blocked.contains(&task["id"]) {
            drafts.push(task.clone());
        }
    }
    s["drafts"] = json!(drafts);
    let pending = s["pending"].as_array_mut().unwrap();
    pending.drain(..n);
    pending.retain(|c| !blocked.contains(&c["body"]["id"]));
    let mut tasks = rows(reply, "tasks").to_vec();
    for c in pending {
        tasks.retain(|t| t["id"] != c["body"]["id"]);
        tasks.insert(0, c["body"].clone())
    }
    let create = s["create"].as_array_mut().unwrap();
    create.drain(..p);
    let mut projects = rows(reply, "projects").to_vec();
    projects.extend(create.iter().cloned());
    s["projects"] = json!(projects);
    s["tasks"] = json!(tasks);
    s
}
pub fn keep_copy(s: &mut V) {
    let mut copy = s["drafts"].as_array_mut().unwrap().remove(0);
    for field in [
        "by",
        "byName",
        "completedAt",
        "successor",
        "rev",
        "icsUid",
        "parent",
        "parentId",
    ] {
        copy.as_object_mut().unwrap().remove(field);
    }
    copy["id"] = json!(uid());
    copy["done"] = json!(false);
    copy["deleted"] = json!(false);
    copy["project"] = json!(bound(
        s,
        if txt(&copy, "day").is_empty() {
            "inbox"
        } else {
            "date"
        }
    ));
    apply(s, copy, false);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolate_conflict() {
        let mut s = empty();
        s["id"] = json!("u");
        apply(
            &mut s,
            json!({"id":"a","title":"mine","project":"shared"}),
            false,
        );
        apply(&mut s, json!({"id":"b","title":"accepted"}), false);
        let mut reply = empty();
        reply["blocked"] = json!(["a"]);
        reply["tasks"] = json!([{"id":"a","title":"remote"},{"id":"b","title":"accepted"}]);
        let mut out = reconcile(s, &reply, 2, 0);
        assert!(rows(&out, "pending").is_empty());
        assert_eq!(out["drafts"][0]["title"], "mine");
        assert_eq!(out["tasks"][0]["title"], "remote");
        keep_copy(&mut out);
        assert_eq!(out["pending"][0]["body"]["project"], "inbox");
        assert_ne!(out["pending"][0]["body"]["id"], "a");
    }
    #[test]
    fn moving() {
        let mut s = empty();
        let mut b = json!({"id":"1","title":"A","project":"inbox","day":"2026-12-22"});
        apply(&mut s, b.clone(), false);
        assert_eq!(s["tasks"][0]["project"], "date");
        b["project"] = json!("date");
        b["day"] = json!("");
        apply(&mut s, b, false);
        assert_eq!(s["tasks"][0]["project"], "inbox")
    }
    #[test]
    fn overlap() {
        let s = empty();
        let t = json!({"day":"2026-12-22"});
        for v in ["tomorrow", "next"] {
            assert!(matches_view(&s, &t, v, "2026-12-21", "2026-12-22"))
        }
    }
    #[test]
    fn offline_overlay() {
        let mut s = empty();
        s["id"] = json!("u");
        apply(&mut s, json!({"id":"a","title":"late"}), false);
        let r = reconcile(s, &empty(), 0, 0);
        assert_eq!(r["tasks"][0]["title"], "late")
    }
}

impl Store {
    pub fn select(&self, id: &str) -> bool {
        self.save(&json!({"id":"active", "selected":id}))
    }
    pub fn selected(&self) -> V {
        let index = self.load("active");
        self.load(index["selected"].as_str().unwrap_or("local"))
    }
}
impl Session {
    pub fn remember(&self, id: &str) -> std::io::Result<()> {
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        let mut child = Command::new("/usr/bin/secret-tool")
            .args([
                "store",
                "--label=Hina",
                "application",
                "hina",
                "account",
                id,
                "server",
                &self.host,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        child.stdin.take().unwrap().write_all(
            json!({"token":self.token,"refresh":self.refresh,"renew":self.renew_at})
                .to_string()
                .as_bytes(),
        )?;
        if !child.wait()?.success() {
            return Err(std::io::Error::other("Keyring unavailable"));
        }
        Ok(())
    }
    pub fn restore(id: String, host: String) -> Option<Self> {
        let out = std::process::Command::new("/usr/bin/secret-tool")
            .args([
                "lookup",
                "application",
                "hina",
                "account",
                &id,
                "server",
                &host,
            ])
            .output()
            .ok()?;
        let token = String::from_utf8(out.stdout).ok()?.trim().to_owned();
        let data: V = serde_json::from_str(&token).ok()?;
        if out.status.success()
            && txt(&data, "token").len() == 64
            && txt(&data, "refresh").len() == 64
        {
            Some(Self {
                host,
                token: txt(&data, "token").into(),
                refresh: txt(&data, "refresh").into(),
                renew_at: data["renew"].as_i64()?,
            })
        } else {
            None
        }
    }
}

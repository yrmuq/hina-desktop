use crate::{links::PathMapping, repeats, vault::Vault};
use chrono::{Datelike, Days, Local, NaiveDate};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value as V, json};
use sha2::{Digest, Sha256};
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

pub fn random_hex(n: usize) -> String {
    let mut bytes = vec![0u8; n];
    std::fs::File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut bytes)
        .unwrap();
    hex::encode(bytes)
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut key_block = [0u8; 64];
    if key.len() > 64 {
        let hashed = Sha256::digest(key);
        key_block[..32].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }
    let mut o_key_pad = [0x5cu8; 64];
    let mut i_key_pad = [0x36u8; 64];
    for i in 0..64 {
        o_key_pad[i] ^= key_block[i];
        i_key_pad[i] ^= key_block[i];
    }
    let mut inner = Sha256::new();
    inner.update(i_key_pad);
    inner.update(data);
    let inner_hash = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(o_key_pad);
    outer.update(inner_hash);
    outer.finalize().into()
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

pub fn task_tags(t: &V) -> Vec<String> {
    if let Some(arr) = t["tags"].as_array() {
        arr.iter()
            .filter_map(|x| x.as_str())
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect()
    } else if let Some(s) = t["tags"].as_str() {
        s.split([',', ';'])
            .map(|x| x.trim().trim_start_matches('#').to_owned())
            .filter(|x| !x.is_empty())
            .collect()
    } else {
        Vec::new()
    }
}

pub fn empty() -> V {
    json!({
        "id": "local",
        "projects": [
            {"id": "inbox", "name": "inbox", "icon": "", "sortOrder": "a"},
            {"id": "date", "name": "date", "icon": "", "sortOrder": "b"}
        ],
        "tasks": [],
        "pending": [],
        "create": [],
        "preferences": {
            "inboxProject": "inbox",
            "dateProject": "date",
            "defaultReminderTime": "09:00",
            "sortMode": "manual"
        }
    })
}

pub fn bound(s: &V, name: &str) -> String {
    let pref_key = if name == "inbox" {
        "inboxProject"
    } else {
        "dateProject"
    };
    if let Some(id) = s["preferences"][pref_key]
        .as_str()
        .filter(|id| !id.is_empty() && rows(s, "projects").iter().any(|p| p["id"] == *id))
    {
        return id.to_owned();
    }
    rows(s, "projects")
        .iter()
        .find(|p| p["name"] == name)
        .map(|p| txt(p, "id").to_owned())
        .unwrap_or_default()
}

pub fn is_hidden_project(s: &V, p: &V) -> bool {
    let id = txt(p, "id");
    let name = txt(p, "name");
    matches!(name, "inbox" | "date") || id == bound(s, "inbox") || id == bound(s, "date")
}

pub fn deleted_ancestor_ids(s: &V) -> std::collections::HashSet<&str> {
    let tasks = rows(s, "tasks");
    let by_id: std::collections::HashMap<&str, &V> =
        tasks.iter().map(|row| (txt(row, "id"), row)).collect();
    let mut cache: std::collections::HashMap<(&str, &str), bool> =
        std::collections::HashMap::with_capacity(tasks.len());
    let mut out = std::collections::HashSet::new();
    for t in tasks {
        let tid = txt(t, "id");
        let mut chain = Vec::new();
        let mut cur = txt(t, "parent");
        let mut child_proj = txt(t, "project");
        let mut is_del = false;
        for _ in 0..64 {
            if cur.is_empty() {
                break;
            }
            if let Some(&cached) = cache.get(&(cur, child_proj)) {
                is_del = cached;
                break;
            }
            let Some(p) = by_id.get(cur) else {
                break;
            };
            // Cross-project subtasks stay alive if their parent in another project is trashed.
            if txt(p, "project") != child_proj {
                break;
            }
            if p["deleted"] == true {
                is_del = true;
                break;
            }
            chain.push((cur, child_proj));
            child_proj = txt(p, "project");
            cur = txt(p, "parent");
        }
        for key in chain {
            cache.insert(key, is_del);
        }
        if is_del {
            out.insert(tid);
        }
    }
    out
}

#[cfg(test)]
pub fn has_deleted_ancestor(s: &V, t: &V) -> bool {
    let by_id: std::collections::HashMap<&str, &V> = rows(s, "tasks")
        .iter()
        .map(|row| (txt(row, "id"), row))
        .collect();
    let mut cur = txt(t, "parent");
    let mut child_proj = txt(t, "project");
    for _ in 0..64 {
        if cur.is_empty() {
            return false;
        }
        let Some(p) = by_id.get(cur) else {
            return false;
        };
        if txt(p, "project") != child_proj {
            return false;
        }
        if p["deleted"] == true {
            return true;
        }
        child_proj = txt(p, "project");
        cur = txt(p, "parent");
    }
    false
}

#[allow(dead_code)]
pub fn child_tasks<'a>(s: &'a V, parent_id: &str) -> Vec<&'a V> {
    let mut out: Vec<&V> = rows(s, "tasks")
        .iter()
        .filter(|t| txt(t, "parent") == parent_id && t["deleted"] != true)
        .collect();
    out.sort_by(|a, b| {
        txt(a, "sortOrder")
            .cmp(txt(b, "sortOrder"))
            .then_with(|| txt(a, "day").cmp(txt(b, "day")))
            .then_with(|| txt(a, "title").cmp(txt(b, "title")))
    });
    out
}

#[allow(dead_code)]
pub fn descendant_ids(s: &V, root_id: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root_id.to_owned()];
    let mut seen = std::collections::HashSet::new();
    seen.insert(root_id.to_owned());
    while let Some(cur) = stack.pop() {
        for t in rows(s, "tasks") {
            if txt(t, "parent") == cur {
                let cid = txt(t, "id").to_owned();
                if seen.insert(cid.clone()) {
                    out.push(cid.clone());
                    stack.push(cid);
                }
            }
        }
    }
    out
}

/// Idempotently promote any legacy inline `subtasks` arrays into real child task rows.
pub fn migrate_inline_subtasks(s: &mut V) {
    let Some(tasks) = s.get("tasks").and_then(V::as_array).cloned() else {
        return;
    };
    let mut existing_ids: std::collections::HashSet<String> =
        tasks.iter().map(|t| txt(t, "id").to_owned()).collect();
    let mut updated = Vec::with_capacity(tasks.len());
    let mut extracted = Vec::new();
    for mut task in tasks {
        let root_id = txt(&task, "id").to_owned();
        let proj = task["project"].clone();
        if let Some(subs) = task
            .as_object_mut()
            .and_then(|o| o.remove("subtasks"))
            .and_then(|v| v.as_array().cloned())
        {
            let mut local_ids = std::collections::HashSet::new();
            local_ids.insert(root_id.clone());
            for item in subs {
                let cid = {
                    let raw = txt(&item, "id");
                    if raw.is_empty() {
                        uid()
                    } else {
                        raw.to_owned()
                    }
                };
                if !existing_ids.insert(cid.clone()) {
                    continue;
                }
                local_ids.insert(cid.clone());
                let title = txt(&item, "title").trim();
                if title.is_empty() {
                    continue;
                }
                let raw_par = txt(&item, "parent");
                let parent = if !raw_par.is_empty() && local_ids.contains(raw_par) {
                    raw_par.to_owned()
                } else {
                    root_id.clone()
                };
                let mut child = json!({
                    "id": cid,
                    "project": proj,
                    "parent": parent,
                    "title": title,
                    "done": item["done"] == true,
                    "sortOrder": if txt(&item, "sortOrder").is_empty() { "n" } else { txt(&item, "sortOrder") },
                    "rev": 1
                });
                for k in [
                    "day",
                    "time",
                    "priority",
                    "description",
                    "url",
                    "fileUrl",
                    "tags",
                    "color",
                ] {
                    if let Some(val) = item.get(k).filter(|v| !v.is_null()) {
                        child[k] = val.clone();
                    }
                }
                extracted.push(child);
            }
        }
        updated.push(task);
    }
    updated.extend(extracted);
    s["tasks"] = V::Array(updated);
}

pub fn route(s: &V, b: &mut V) {
    // Subtasks keep their chosen project and are never auto-split by inbox/date routing.
    if !txt(b, "parent").is_empty() {
        return;
    }
    let inbox_id = bound(s, "inbox");
    let date_id = bound(s, "date");
    if txt(b, "day").is_empty() && b["project"] == date_id {
        b["project"] = json!(inbox_id);
    }
    if !txt(b, "day").is_empty() && b["project"] == inbox_id {
        b["project"] = json!(date_id);
    }
}

pub fn matches_view_indexed(
    t: &V,
    view: &str,
    now: &str,
    next: &str,
    del_anc: &std::collections::HashSet<&str>,
    inbox_id: &str,
    date_id: &str,
    visible_done_projs: &std::collections::HashSet<&str>,
) -> bool {
    let _ = date_id;
    if t["deleted"] == true {
        return view == "trash";
    }
    if del_anc.contains(txt(t, "id")) {
        return false;
    }
    if let Some(tag) = view.strip_prefix("tag:") {
        if t["done"] == true {
            return false;
        }
        return task_tags(t).iter().any(|x| x.eq_ignore_ascii_case(tag));
    }
    if t["done"] == true {
        if view == "completed" {
            return true;
        }
        if t["daily"] == true {
            // User rule 5C: completed recurring tasks go straight to Completed.
            return false;
        }
        return txt(t, "project") == view && visible_done_projs.contains(view);
    }
    let due = txt(t, "day");
    match view {
        "inbox" => txt(t, "project") == inbox_id,
        "today" => !due.is_empty() && due <= now,
        "tomorrow" => due == next,
        "next" => !due.is_empty() && due >= next,
        "recurring" => t["daily"] == true,
        "completed" | "trash" => false,
        _ => txt(t, "project") == view,
    }
}

#[cfg(test)]
pub fn matches_view(s: &V, t: &V, view: &str, now: &str, next: &str) -> bool {
    let del_anc = deleted_ancestor_ids(s);
    let inbox_id = bound(s, "inbox");
    let date_id = bound(s, "date");
    let visible_done_projs: std::collections::HashSet<&str> = rows(s, "projects")
        .iter()
        .filter(|p| p["shared"] == true || p["showCompleted"] == true)
        .map(|p| txt(p, "id"))
        .collect();
    matches_view_indexed(
        t,
        view,
        now,
        next,
        &del_anc,
        &inbox_id,
        &date_id,
        &visible_done_projs,
    )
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

pub fn undo_repeat(s: &mut V, prev: &V) -> bool {
    let record = &s["repeatUndo"];
    if record["source"]["id"] != prev["id"] {
        return true;
    }
    let generated: std::collections::HashMap<String, &V> = rows(record, "children")
        .iter()
        .chain([&record["next"]])
        .map(|t| (txt(t, "id").to_owned(), t))
        .collect();
    let mut found = 0;
    for t in rows(s, "tasks") {
        if t["id"] == prev["id"] && *t != record["source"] {
            return false;
        }
        if let Some(expected) = generated.get(txt(t, "id")) {
            if *expected != t {
                return false;
            }
            found += 1;
        } else if generated.contains_key(txt(t, "parent")) {
            return false;
        }
    }
    if found != generated.len() {
        return false;
    }
    let ids: std::collections::HashSet<_> = generated.into_keys().collect();
    s["tasks"]
        .as_array_mut()
        .unwrap()
        .retain(|t| !ids.contains(txt(t, "id")));
    s["repeatUndo"] = V::Null;
    true
}

pub fn merge_editor(base: &V, edited: &V, latest: &V) -> Option<V> {
    let mut result = latest.clone();
    for key in base.as_object()?.keys().chain(edited.as_object()?.keys()) {
        if base.get(key) == edited.get(key) {
            continue;
        }
        if latest.get(key) != base.get(key) && latest.get(key) != edited.get(key) {
            return None;
        }
        if let Some(val) = edited.get(key) {
            result[key] = val.clone();
        } else {
            result.as_object_mut()?.remove(key);
        }
    }
    Some(result)
}

pub fn apply(s: &mut V, mut b: V, project: bool) {
    let k = if project { "projects" } else { "tasks" };
    if !project {
        route(s, &mut b);
    }
    let local = s["id"] == "local";
    let mut generated = None;
    let list = s[k].as_array_mut().unwrap();
    let before = list
        .iter()
        .position(|t| t["id"] == b["id"])
        .map(|i| list.remove(i));
    if !project {
        // Restore child as top-level if its parent is still trashed.
        if before.as_ref().is_some_and(|t| t["deleted"] == true)
            && b["deleted"] != true
            && !txt(&b, "parent").is_empty()
            && list
                .iter()
                .any(|t| txt(t, "id") == txt(&b, "parent") && t["deleted"] == true)
        {
            b.as_object_mut().unwrap().remove("parent");
        }
        // Normalize empty parent string away.
        if b.get("parent").is_some_and(|v| v.as_str() == Some("")) {
            b.as_object_mut().unwrap().remove("parent");
        }
        let moved_proj = before
            .as_ref()
            .is_some_and(|old| old["project"] != b["project"]);
        let trashed_now =
            b["deleted"] == true && before.as_ref().is_some_and(|old| old["deleted"] != true);
        let restored_now =
            before.as_ref().is_some_and(|old| old["deleted"] == true) && b["deleted"] != true;
        if local && restored_now {
            b.as_object_mut().unwrap().remove("trashedBy");
        }
        if moved_proj || trashed_now || restored_now {
            let root_id = txt(&b, "id").to_owned();
            let orig_proj = before
                .as_ref()
                .map(|old| txt(old, "project").to_owned())
                .unwrap_or_else(|| txt(&b, "project").to_owned());
            let mut stack = vec![root_id.clone()];
            let mut seen = std::collections::HashSet::new();
            seen.insert(root_id);
            let mut desc_ids = std::collections::HashSet::new();
            while let Some(cur) = stack.pop() {
                for row in list.iter() {
                    if txt(row, "parent") == cur && txt(row, "project") == orig_proj {
                        let cid = txt(row, "id").to_owned();
                        if seen.insert(cid.clone()) {
                            desc_ids.insert(cid.clone());
                            stack.push(cid);
                        }
                    }
                }
            }
            for row in list.iter_mut() {
                if desc_ids.contains(txt(row, "id")) {
                    if moved_proj {
                        row["project"] = b["project"].clone();
                    }
                    if trashed_now && row["deleted"] != true {
                        row["deleted"] = json!(true);
                        if local {
                            row["trashedBy"] = b["id"].clone();
                        }
                    }
                    if restored_now && (!local || row["trashedBy"] == b["id"]) {
                        row["deleted"] = json!(false);
                        row.as_object_mut().unwrap().remove("trashedBy");
                    }
                }
            }
        }
    }
    if local
        && !project
        && b["daily"] == true
        && b["done"] == true
        && before.as_ref().is_some_and(|t| t["done"] != true)
    {
        if let Ok(date) = txt(&b, "day").parse::<NaiveDate>() {
            if let Some(next_date) = repeats::next_after_completion(&b, Local::now().date_naive()) {
                let succ_id = uid();
                let mut next = b.clone();
                next["id"] = json!(succ_id);
                next["anchorDay"] = json!(b["anchorDay"].as_u64().unwrap_or(date.day() as u64));
                next["day"] = json!(next_date.to_string());
                if let Some(rec) = next.get_mut("recurrence").and_then(V::as_object_mut) {
                    let prev = rec.get("completedCount").and_then(V::as_u64).unwrap_or(0);
                    rec.insert("completedCount".into(), json!(prev + 1));
                }
                let prev = next["completedCount"].as_u64().unwrap_or(0);
                next["completedCount"] = json!(prev + 1);
                next.as_object_mut().unwrap().remove("comments");
                next["done"] = json!(false);
                // Clone non-deleted descendant child tasks onto the new recurring occurrence.
                let orig_root = txt(&b, "id").to_owned();
                let mut id_map = std::collections::HashMap::new();
                id_map.insert(orig_root.clone(), succ_id);
                let mut queue = std::collections::VecDeque::new();
                queue.push_back(orig_root);
                let mut cloned = Vec::new();
                while let Some(cur_par) = queue.pop_front() {
                    let new_par = id_map.get(&cur_par).cloned().unwrap_or_default();
                    let matches: Vec<V> = list
                        .iter()
                        .filter(|row| {
                            txt(row, "parent") == cur_par
                                && row["project"] == b["project"]
                                && row["deleted"] != true
                        })
                        .cloned()
                        .collect();
                    for mut child in matches {
                        let old_cid = txt(&child, "id").to_owned();
                        if id_map.contains_key(&old_cid) {
                            continue;
                        }
                        let new_cid = uid();
                        id_map.insert(old_cid.clone(), new_cid.clone());
                        child["id"] = json!(new_cid);
                        child["parent"] = json!(new_par);
                        child["project"] = b["project"].clone();
                        child["done"] = json!(false);
                        child.as_object_mut().unwrap().remove("comments");
                        child.as_object_mut().unwrap().remove("icsUid");
                        cloned.push(child);
                        queue.push_back(old_cid);
                    }
                }
                generated = Some(json!({"source":b,"next":next,"children":cloned}));
                list.push(next);
                list.extend(cloned);
            }
        }
    }
    list.insert(0, b.clone());
    if let Some(record) = generated {
        s["repeatUndo"] = record;
    }
    if s["id"] != "local" {
        if project {
            s["create"].as_array_mut().unwrap().push(b);
        } else {
            if let Some(old) = before.as_ref() {
                for (field, clear) in [
                    ("parent", V::Null),
                    ("zone", json!("")),
                    ("reminders", json!([])),
                ] {
                    if old.get(field).is_some() && b.get(field).is_none() {
                        b[field] = clear;
                    }
                }
            }
            let pending = s["pending"].as_array_mut().unwrap();
            pending.push(json!({"base": before, "body": b, "mutation": uid()}));
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct LocalSettings {
    #[serde(default = "def_auto")]
    pub theme: String,
    #[serde(default = "def_auto")]
    pub language: String,
    #[serde(default = "def_square")]
    pub icon_style: String,
    #[serde(default)]
    pub path_mappings: Vec<PathMapping>,
    #[serde(default = "def_width")]
    pub window_width: f32,
    #[serde(default = "def_height")]
    pub window_height: f32,
    #[serde(default = "def_sidebar_width")]
    pub sidebar_width: f32,
    #[serde(default = "def_true")]
    pub projects_open: bool,
    #[serde(default)]
    pub tags_open: bool,
}

fn def_true() -> bool {
    true
}

fn def_auto() -> String {
    "auto".into()
}
fn def_square() -> String {
    "square".into()
}
fn def_width() -> f32 {
    1180.0
}
fn def_height() -> f32 {
    760.0
}
fn def_sidebar_width() -> f32 {
    264.0
}

impl Default for LocalSettings {
    fn default() -> Self {
        Self {
            theme: def_auto(),
            language: def_auto(),
            icon_style: def_square(),
            path_mappings: Vec::new(),
            window_width: def_width(),
            window_height: def_height(),
            sidebar_width: def_sidebar_width(),
            projects_open: true,
            tags_open: false,
        }
    }
}

pub struct Store(Connection, pub crate::photos::Photos);
impl Store {
    pub fn open() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::var("XDG_DATA_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{}/.local/share", std::env::var("HOME").unwrap()));
        let path = std::path::Path::new(&root).join("hina");
        std::fs::create_dir_all(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let db = Connection::open(path.join("tasks.sqlite")).unwrap();
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS profiles(id TEXT PRIMARY KEY, body BLOB NOT NULL);
             CREATE TABLE IF NOT EXISTS local_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .unwrap();
        let config = std::env::var("XDG_CONFIG_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{}/.config", std::env::var("HOME").unwrap()));
        let vault = Vault::open(&std::path::Path::new(&config).join("hina"), &db);
        Self(
            db,
            crate::photos::Photos(std::sync::Arc::new(vault), path.join("pictures")),
        )
    }

    pub fn load_local_settings(&self) -> LocalSettings {
        self.0
            .query_row("SELECT value FROM local_settings WHERE key='ui'", [], |r| {
                r.get::<_, String>(0)
            })
            .optional()
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_local_settings(&self, cfg: &LocalSettings) {
        if let Ok(raw) = serde_json::to_string(cfg) {
            let _ = self.0.execute(
                "INSERT OR REPLACE INTO local_settings VALUES('ui', ?1)",
                params![raw],
            );
        }
    }

    pub fn load(&self, id: &str) -> V {
        let mut s = self
            .0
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
                        .expect("HINA-DESK01 Cannot decrypt Hina profile"),
                )
                .expect("HINA-DESK01 Invalid stored profile")
            })
            .unwrap_or_else(|| {
                if id == "local" {
                    empty()
                } else {
                    json!({"id": id, "projects": [], "tasks": [], "pending": [], "create": []})
                }
            });
        migrate_inline_subtasks(&mut s);
        s
    }

    pub fn save_blob(&self, id: &str, bytes: Vec<u8>) -> bool {
        self.0
            .execute(
                "INSERT OR REPLACE INTO profiles VALUES(?1,?2)",
                params![id, bytes],
            )
            .is_ok()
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

    pub fn select(&self, id: &str) -> bool {
        self.save(&json!({"id": "active", "selected": id}))
    }

    pub fn selected(&self) -> V {
        let index = self.load("active");
        self.load(index["selected"].as_str().unwrap_or("local"))
    }

    pub fn local_task_count(&self) -> usize {
        let local = self.load("local");
        rows(&local, "tasks")
            .iter()
            .filter(|t| t["deleted"] != true)
            .count()
    }
}

/// Permanently remove all trashed tasks (and trashed projects) from a profile snapshot.
pub fn purge_trash_local(s: &mut V) -> usize {
    let me = s["id"]
        .as_str()
        .and_then(|id| id.split_once('|').map(|x| x.1))
        .unwrap_or("")
        .to_owned();
    let owned_or_local =
        |p: &V| me.is_empty() || txt(p, "owner").is_empty() || txt(p, "owner") == me;
    let allowed_projs: std::collections::HashSet<String> = rows(s, "projects")
        .iter()
        .filter(|p| owned_or_local(p))
        .map(|p| txt(p, "id").to_owned())
        .collect();
    let mut removed = 0usize;
    let to_drop: std::collections::HashSet<String> = rows(s, "tasks")
        .iter()
        .filter(|t| {
            t["deleted"] == true && (me.is_empty() || allowed_projs.contains(txt(t, "project")))
        })
        .map(|t| txt(t, "id").to_owned())
        .collect();
    if let Some(arr) = s["tasks"].as_array_mut() {
        let before = arr.len();
        arr.retain(|t| !to_drop.contains(txt(t, "id")));
        removed += before.saturating_sub(arr.len());
    }
    if let Some(arr) = s["pending"].as_array_mut() {
        arr.retain(|c| !to_drop.contains(txt(&c["body"], "id")));
    }
    let remaining_task_projs: std::collections::HashSet<String> = rows(s, "tasks")
        .iter()
        .map(|t| txt(t, "project").to_owned())
        .collect();
    loop {
        let count = removed;
        let parent_projs: std::collections::HashSet<String> = rows(s, "projects")
            .iter()
            .filter_map(|p| {
                let par = txt(p, "parent");
                if par.is_empty() {
                    None
                } else {
                    Some(par.to_owned())
                }
            })
            .collect();
        if let Some(arr) = s["projects"].as_array_mut() {
            let before = arr.len();
            arr.retain(|p| {
                if p["deleted"] != true || !owned_or_local(p) {
                    return true;
                }
                let pid = txt(p, "id");
                remaining_task_projs.contains(pid) || parent_projs.contains(pid)
            });
            removed += before.saturating_sub(arr.len());
        }
        if removed == count {
            break;
        }
    }
    removed
}

/// Copy non-deleted local tasks and custom local projects into an online profile using fresh IDs.
fn private_target(s: &V, name: &str) -> Option<String> {
    let owner = txt(s, "id").rsplit('|').next()?;
    rows(s, "projects")
        .iter()
        .find(|p| {
            p["name"] == name
                && p["deleted"] != true
                && p["shared"] != true
                && (p["owner"] == owner || (p["owner"].is_null() && p["id"] == name))
        })
        .map(|p| txt(p, "id").to_owned())
}
fn enqueue_copy(s: &mut V, t: V) {
    s["pending"]
        .as_array_mut()
        .unwrap()
        .push(json!({"body":t,"mutation":uid()}));
    s["tasks"].as_array_mut().unwrap().push(t);
}
pub fn migrate_local_to_account(
    local: &V,
    account: &mut V,
    photos: Option<&crate::photos::Photos>,
) -> Result<(usize, usize), String> {
    let mut copies = account["localCopies"].clone();
    if !copies.is_object() {
        copies = json!({});
    }
    let mut proj_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let local_inbox = bound(local, "inbox");
    let local_date = bound(local, "date");
    let acct_inbox = private_target(account, "inbox").ok_or("Missing private inbox")?;
    let acct_date = private_target(account, "date").ok_or("Missing private date project")?;
    proj_map.insert(local_inbox, acct_inbox.clone());
    proj_map.insert(local_date, acct_date);

    let mut added_projects = 0usize;
    let mut custom_projs: Vec<V> = rows(local, "projects")
        .iter()
        .filter(|p| !is_hidden_project(local, p) && p["deleted"] != true)
        .cloned()
        .collect();
    for p in &custom_projs {
        proj_map.insert(
            txt(p, "id").to_owned(),
            copies[txt(p, "id")]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(uid),
        );
    }
    // Sort parents before children so server project creation succeeds on first sync.
    let all_local_projs = rows(local, "projects").to_vec();
    custom_projs.sort_by_key(|p| {
        let mut depth = 0usize;
        let mut cur = txt(p, "parent");
        for _ in 0..64 {
            if cur.is_empty() {
                break;
            }
            depth += 1;
            cur = all_local_projs
                .iter()
                .find(|x| txt(x, "id") == cur)
                .map(|x| txt(x, "parent"))
                .unwrap_or("");
        }
        depth
    });
    for mut p in custom_projs {
        let old_id = txt(&p, "id").to_owned();
        let new_id = proj_map.get(&old_id).cloned().unwrap_or_else(uid);
        if copies.get(&old_id).is_some() {
            continue;
        }
        copies[&old_id] = json!(new_id);
        p["id"] = json!(new_id);
        let old_par = txt(&p, "parent").to_owned();
        if !old_par.is_empty() {
            if let Some(np) = proj_map.get(&old_par) {
                p["parent"] = json!(np);
            } else {
                p.as_object_mut().unwrap().remove("parent");
            }
        }
        if txt(&p, "sortOrder").is_empty() {
            p["sortOrder"] = json!("n");
        }
        apply(account, p, true);
        added_projects += 1;
    }

    let deleted = deleted_ancestor_ids(local);
    let live_tasks: Vec<V> = rows(local, "tasks")
        .iter()
        .filter(|t| t["deleted"] != true && !deleted.contains(txt(t, "id")))
        .cloned()
        .collect();
    let mut task_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for t in &live_tasks {
        task_map.insert(
            txt(t, "id").to_owned(),
            copies[txt(t, "id")]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(uid),
        );
    }
    // Insert parents before children so parent inheritance resolves cleanly.
    let mut ordered = live_tasks;
    ordered.sort_by_key(|t| {
        let mut depth = 0usize;
        let mut cur = txt(t, "parent");
        for _ in 0..64 {
            if cur.is_empty() {
                break;
            }
            depth += 1;
            cur = rows(local, "tasks")
                .iter()
                .find(|x| txt(x, "id") == cur)
                .map(|x| txt(x, "parent"))
                .unwrap_or("");
        }
        depth
    });
    let mut added_tasks = 0usize;
    for mut t in ordered {
        let old_id = txt(&t, "id").to_owned();
        if copies.get(&old_id).is_some() {
            continue;
        }
        t["id"] = json!(task_map[&old_id]);
        copies[&old_id] = t["id"].clone();
        let old_proj = txt(&t, "project").to_owned();
        t["project"] = json!(
            proj_map
                .get(&old_proj)
                .cloned()
                .unwrap_or_else(|| acct_inbox.clone())
        );
        let old_par = txt(&t, "parent").to_owned();
        if !old_par.is_empty() {
            if let Some(np) = task_map.get(&old_par) {
                t["parent"] = json!(np);
            } else {
                t.as_object_mut().unwrap().remove("parent");
            }
        }
        if let Some(o) = t.as_object_mut() {
            o.remove("rev");
            o.remove("successor");
        }
        let acct_id = txt(account, "id").to_owned();
        if let Some(images) = t.get_mut("images").and_then(V::as_array_mut) {
            let mut migrated = Vec::new();
            for img in images.drain(..) {
                if let Some(sid) = img["staged"].as_str() {
                    let new_sid = photos
                        .ok_or("Missing photos")?
                        .rekey_staged("local", &acct_id, sid)?;
                    migrated.push(json!({"staged":new_sid}));
                } else {
                    migrated.push(img);
                }
            }
            *images = migrated;
        }
        enqueue_copy(account, t);
        added_tasks += 1;
    }
    account["localCopies"] = copies;
    Ok((added_projects, added_tasks))
}

#[derive(Default)]
struct SessionTokens {
    token: String,
    refresh: String,
    renew_at: i64,
}

#[derive(Clone)]
pub struct Session {
    pub host: String,
    pub server_id: String,
    pub family: String,
    pub proof_key: String,
    tokens: std::sync::Arc<std::sync::Mutex<SessionTokens>>,
}

impl Session {
    pub fn new(host: String) -> Self {
        Self {
            host,
            server_id: String::new(),
            family: String::new(),
            proof_key: String::new(),
            tokens: std::sync::Arc::new(std::sync::Mutex::new(SessionTokens::default())),
        }
    }

    pub fn access_token(&self) -> String {
        self.tokens
            .lock()
            .map(|t| t.token.clone())
            .unwrap_or_default()
    }

    pub fn credentials(&mut self, data: &V) -> Result<(), String> {
        if txt(data, "token").len() != 64 || txt(data, "refresh").len() != 64 {
            return Err("HINA-DESK04 Invalid session".into());
        }
        if let Ok(mut guard) = self.tokens.lock() {
            guard.token = txt(data, "token").to_owned();
            guard.refresh = txt(data, "refresh").to_owned();
            guard.renew_at = chrono::Utc::now().timestamp() + 720;
        }
        if !txt(data, "serverId").is_empty() {
            self.server_id = txt(data, "serverId").to_owned();
        }
        if !txt(data, "family").is_empty() {
            self.family = txt(data, "family").to_owned();
        }
        if !txt(data, "serverProofKey").is_empty() {
            self.proof_key = txt(data, "serverProofKey").to_owned();
        }
        Ok(())
    }

    pub fn renew(&mut self, id: &str) -> Result<(), String> {
        let mut guard = self
            .tokens
            .lock()
            .map_err(|_| "HINA-DESK04 Session lock poisoned".to_owned())?;
        if (1..=720).contains(&(guard.renew_at - chrono::Utc::now().timestamp())) {
            return Ok(());
        }
        let refresh = guard.refresh.clone();
        let data =
            self.call_with_token("POST", "refresh", Some(&json!({"refresh": refresh})), "")?;
        if id.split_once('|').map(|x| x.1) != data["id"].as_str() {
            return Err("HINA-DESK04 Wrong account".into());
        }
        if txt(&data, "token").len() != 64 || txt(&data, "refresh").len() != 64 {
            return Err("HINA-DESK04 Invalid session".into());
        }
        guard.token = txt(&data, "token").to_owned();
        guard.refresh = txt(&data, "refresh").to_owned();
        guard.renew_at = chrono::Utc::now().timestamp() + 720;
        let snapshot_token = guard.token.clone();
        let snapshot_refresh = guard.refresh.clone();
        let snapshot_renew = guard.renew_at;
        drop(guard);
        let _ = self.remember_tokens(id, &snapshot_token, &snapshot_refresh, snapshot_renew);
        Ok(())
    }

    fn build_agent(&self) -> Result<(ureq::Agent, String), String> {
        let url = self.host.trim_end_matches('/').to_owned();
        if !url.starts_with("https://") || url.contains(['@', '?', '#']) {
            return Err("HINA-DESK04 HTTPS required".into());
        }
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(15)))
            .build()
            .into();
        Ok((agent, url))
    }

    fn call_with_token(
        &self,
        method: &str,
        path: &str,
        data: Option<&V>,
        bearer: &str,
    ) -> Result<V, String> {
        let (agent, url) = self.build_agent()?;
        let full = format!("{url}/api/v1/{path}");
        let reply = match method {
            "GET" => {
                let mut r = agent.get(&full);
                if !bearer.is_empty() {
                    r = r.header("authorization", format!("Bearer {bearer}"));
                }
                r.call()
            }
            "DELETE" => {
                let mut r = agent.delete(&full);
                if !bearer.is_empty() {
                    r = r.header("authorization", format!("Bearer {bearer}"));
                }
                r.call()
            }
            "PATCH" => {
                let mut r = agent.patch(&full);
                if !bearer.is_empty() {
                    r = r.header("authorization", format!("Bearer {bearer}"));
                }
                r.send_json(data.unwrap_or(&json!({})))
            }
            _ => {
                let mut r = agent.post(&full);
                if path != "refresh" && path != "identity/verify" && !bearer.is_empty() {
                    r = r.header("authorization", format!("Bearer {bearer}"));
                }
                r.send_json(data.unwrap_or(&json!({})))
            }
        };
        let mut reply = reply.map_err(|e| match e {
            ureq::Error::StatusCode(c) => format!("HTTP {c}"),
            _ => "Offline".to_owned(),
        })?;
        if !reply.status().is_success() {
            return Err(format!("HTTP {}", reply.status().as_u16()));
        }
        reply
            .body_mut()
            .with_config()
            .limit(128 * 1024 * 1024)
            .read_json()
            .map_err(|_| "HINA-DESK04 Invalid response".into())
    }

    pub fn call_method(&self, method: &str, path: &str, data: Option<&V>) -> Result<V, String> {
        let bearer = self.access_token();
        self.call_with_token(method, path, data, &bearer)
    }

    pub fn call(&self, path: &str, data: &V) -> Result<V, String> {
        self.call_method("POST", path, Some(data))
    }

    /// Cryptographically verify that `new_host` is the exact same Hina server instance
    /// BEFORE updating `self.host` or sending any bearer/refresh tokens to it.
    pub fn verify_new_domain(&self, new_host: &str) -> Result<(), String> {
        if self.server_id.is_empty() || self.family.is_empty() || self.proof_key.is_empty() {
            return Err("HINA-DESK03 Re-sign in to enable domain migration".into());
        }
        let probe = Session {
            host: new_host.trim().trim_end_matches('/').to_owned(),
            server_id: self.server_id.clone(),
            family: self.family.clone(),
            proof_key: self.proof_key.clone(),
            tokens: std::sync::Arc::new(std::sync::Mutex::new(SessionTokens::default())),
        };
        let nonce = random_hex(16);
        let resp = probe.call(
            "identity/verify",
            &json!({"family": self.family, "nonce": nonce}),
        )?;
        let expected = hex::encode(hmac_sha256(
            self.proof_key.as_bytes(),
            format!("{}:{}:{nonce}", self.server_id, self.family).as_bytes(),
        ));
        if txt(&resp, "serverId") != self.server_id || txt(&resp, "proof") != expected {
            return Err("HINA-DESK03 Server identity mismatch — domain change rejected".into());
        }
        Ok(())
    }

    pub fn sync(&self, s: &V, photos: &crate::photos::Photos) -> Result<V, String> {
        let rejected = |msg: &str| matches!(msg, "HTTP 409" | "HTTP 403" | "HTTP 400" | "HTTP 413");
        let mut failed = Vec::new();
        for p in rows(s, "create") {
            if let Err(e) = self.call("projects", p) {
                if !rejected(&e) {
                    return Err(e);
                }
                failed.push(p);
            }
        }
        let mut blocked = Vec::new();
        let mut changes = Vec::new();
        for edit in batch(s) {
            match photos.prepare(self, txt(s, "id"), edit) {
                Ok(cmd) => changes.push(cmd),
                Err(e) if e == "Offline" || e == "HTTP 401" => return Err(e),
                Err(_) => blocked.push(txt(&edit["body"], "id").to_owned()),
            }
        }
        changes.retain(|c| !blocked.iter().any(|id| c["body"]["id"] == *id));
        let snapshot = |batch: &[V], delta: bool| -> Result<V, String> {
            let mut request =
                json!({"changes":batch,"page":0,"afterEvent":s["lastEvent"],"includeTrash":true});
            if delta {
                request["versions"] = s["versions"].clone();
            }
            let mut first = self.call("sync", &request)?;
            let mut offset = 0;
            let mut more = first["moreTasks"] == true;
            while more {
                offset += 80;
                request["page"] = json!(offset);
                let mut page = self.call("sync", &request)?;
                if page["versions"] != first["versions"] {
                    return Err("Snapshot changed".into());
                }
                for key in ["tasks", "removed"] {
                    if let Some(items) = page[key].as_array_mut() {
                        first[key]
                            .as_array_mut()
                            .ok_or("Missing page")?
                            .append(items);
                    }
                }
                more = page["moreTasks"] == true;
            }
            more = first["moreEvents"] == true;
            while more {
                let after = rows(&first, "events")
                    .last()
                    .and_then(|e| e["id"].as_i64())
                    .ok_or("Missing events")?;
                let mut page = self.call(
                    "sync",
                    &json!({"changes":[],"ackOnly":true,"afterEvent":after}),
                )?;
                more = page["moreEvents"] == true;
                first["events"]
                    .as_array_mut()
                    .unwrap()
                    .append(page["events"].as_array_mut().ok_or("Missing events")?);
            }
            let trash = first["trashedProjects"].take();
            if let Some(projects) = first["projects"].as_array_mut() {
                projects.extend(trash.as_array().into_iter().flatten().cloned());
            }
            Ok(first)
        };
        let mut reply = match snapshot(&changes, blocked.is_empty()) {
            Err(e) if rejected(&e) => {
                let mut order = Vec::new();
                let mut groups = std::collections::HashMap::<&str, Vec<&V>>::new();
                for edit in &changes {
                    let id = txt(&edit["body"], "id");
                    if !groups.contains_key(id) {
                        order.push(id);
                    }
                    groups.entry(id).or_default().push(edit);
                }
                for id in order {
                    if let Err(e) = self.call("sync", &json!({"changes":groups[id],"ackOnly":true}))
                    {
                        if !rejected(&e) {
                            return Err(e);
                        }
                        blocked.push(id.to_owned());
                    }
                }
                snapshot(&[], false)?
            }
            other => other?,
        };
        reply["blocked"] = json!(blocked);
        reply["failedProjects"] = json!(failed);
        reply["sent"] = json!(
            batch(s)
                .iter()
                .map(|c| txt(c, "mutation"))
                .collect::<Vec<_>>()
        );
        reply["created"] = json!(
            rows(s, "create")
                .iter()
                .map(|p| txt(p, "id"))
                .collect::<Vec<_>>()
        );
        if !reply["projects"].is_array() || !reply["tasks"].is_array() {
            return Err("HINA-DESK04 Invalid response".into());
        }
        if reply.get("blocked").is_none() {
            reply["blocked"] = json!([]);
        }
        Ok(reply)
    }

    pub fn remember(&self, id: &str) -> std::io::Result<()> {
        let (tok, ref_tok, renew) = self
            .tokens
            .lock()
            .map(|t| (t.token.clone(), t.refresh.clone(), t.renew_at))
            .unwrap_or_default();
        self.remember_tokens(id, &tok, &ref_tok, renew)
    }

    fn remember_tokens(
        &self,
        id: &str,
        token: &str,
        refresh: &str,
        renew_at: i64,
    ) -> std::io::Result<()> {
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
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        child.stdin.take().unwrap().write_all(
            json!({
                "host": self.host,
                "serverId": self.server_id,
                "family": self.family,
                "proofKey": self.proof_key,
                "token": token,
                "refresh": refresh,
                "renew": renew_at
            })
            .to_string()
            .as_bytes(),
        )?;
        if !child.wait()?.success() {
            return Err(std::io::Error::other("HINA-DESK02 Keyring unavailable"));
        }
        Ok(())
    }

    pub fn restore(id: String, fallback_host: String) -> Option<Self> {
        let out = std::process::Command::new("/usr/bin/secret-tool")
            .args(["lookup", "application", "hina", "account", &id])
            .output()
            .ok()?;
        let token = String::from_utf8(out.stdout).ok()?.trim().to_owned();
        let data: V = serde_json::from_str(&token).ok()?;
        if out.status.success()
            && txt(&data, "token").len() == 64
            && txt(&data, "refresh").len() == 64
        {
            Some(Self {
                host: if txt(&data, "host").is_empty() {
                    fallback_host
                } else {
                    txt(&data, "host").into()
                },
                server_id: txt(&data, "serverId").into(),
                family: txt(&data, "family").into(),
                proof_key: txt(&data, "proofKey").into(),
                tokens: std::sync::Arc::new(std::sync::Mutex::new(SessionTokens {
                    token: txt(&data, "token").into(),
                    refresh: txt(&data, "refresh").into(),
                    renew_at: data["renew"].as_i64()?,
                })),
            })
        } else {
            None
        }
    }
}

pub fn batch(s: &V) -> Vec<&V> {
    let mut bytes = 0;
    let mut out = Vec::new();
    for c in rows(s, "pending").iter().take(100) {
        let len = c.to_string().len() + 1;
        if !out.is_empty() && bytes + len >= 950_000 {
            break;
        }
        bytes += len;
        out.push(c);
    }
    out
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
    let mut tasks = rows(reply, "tasks").to_vec();
    if reply["delta"] == true {
        let replaced: std::collections::HashSet<_> =
            rows(reply, "tasks").iter().map(|t| txt(t, "id")).collect();
        let removed: std::collections::HashSet<_> = rows(reply, "removed")
            .iter()
            .map(|t| (txt(t, "id"), txt(t, "project")))
            .collect();
        tasks.extend(
            rows(&s, "tasks")
                .iter()
                .filter(|t| {
                    !replaced.contains(txt(t, "id"))
                        && !removed.contains(&(txt(t, "id"), txt(t, "project")))
                })
                .cloned(),
        );
    }
    s["versions"] = reply["versions"].clone();
    if reply["preferences"].is_object() {
        s["preferences"] = reply["preferences"].clone();
    }
    if reply["serverId"].is_string() {
        s["serverId"] = reply["serverId"].clone();
    }
    let pending = s["pending"].as_array_mut().unwrap();
    if let Some(sent) = reply["sent"].as_array() {
        pending.retain(|c| !sent.contains(&c["mutation"]));
    } else {
        pending.drain(..n.min(pending.len()));
    }
    // Keep newer edits added while sync was in flight; blocked IDs apply only to the failed batch.
    if !pending.is_empty() {
        let mut latest_pending: Vec<V> = Vec::with_capacity(pending.len());
        let mut pending_ids: std::collections::HashSet<String> =
            std::collections::HashSet::with_capacity(pending.len());
        for c in pending.iter().rev() {
            let id = txt(&c["body"], "id").to_owned();
            if pending_ids.insert(id) {
                latest_pending.push(c["body"].clone());
            }
        }
        tasks.retain(|t| !pending_ids.contains(txt(t, "id")));
        let mut merged = Vec::with_capacity(latest_pending.len() + tasks.len());
        merged.extend(latest_pending);
        merged.extend(tasks);
        tasks = merged;
    }
    let create = s["create"].as_array_mut().unwrap();
    if let Some(created) = reply["created"].as_array() {
        create.retain(|c| !created.contains(&c["id"]));
    } else {
        create.drain(..p.min(create.len()));
    }
    let mut projects = rows(reply, "projects").to_vec();
    projects.extend(create.iter().cloned());
    if !rows(reply, "failedProjects").is_empty() {
        let mut rejected = rows(&s, "projectDrafts").to_vec();
        rejected.extend_from_slice(rows(reply, "failedProjects"));
        s["projectDrafts"] = V::Array(rejected);
    }
    s["projects"] = V::Array(projects);
    s["tasks"] = V::Array(tasks);
    migrate_inline_subtasks(&mut s);
    s
}

pub fn keep_copy(s: &mut V) {
    let Some(drafts) = s["drafts"].as_array_mut() else {
        return;
    };
    if drafts.is_empty() {
        return;
    }
    let mut copy = drafts.remove(0);
    let Some(target) = private_target(
        s,
        if txt(&copy, "day").is_empty() {
            "inbox"
        } else {
            "date"
        },
    ) else {
        s["drafts"].as_array_mut().unwrap().insert(0, copy);
        return;
    };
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
    copy["project"] = json!(target);
    enqueue_copy(s, copy);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restoring_parent_leaves_previously_trashed_child_alone() {
        let mut s = empty();
        let parent = json!({"id":"p","project":"inbox","deleted":false});
        s["tasks"] = json!([parent,{"id":"a","project":"inbox","parent":"p","deleted":true},{"id":"b","project":"inbox","parent":"p","deleted":false}]);
        let mut trash = parent.clone();
        trash["deleted"] = json!(true);
        apply(&mut s, trash, false);
        apply(&mut s, parent, false);
        assert_eq!(s["tasks"][1]["deleted"], true);
        assert_eq!(s["tasks"][2]["deleted"], false);
    }
    #[test]
    fn merge_keeps_new_data_and_refuses_conflicting_title() {
        let base = json!({"title":"a","zone":"UTC"});
        let edit = json!({"title":"b"});
        assert_eq!(
            merge_editor(
                &base,
                &edit,
                &json!({"title":"a","zone":"UTC","description":"remote"})
            ),
            Some(json!({"title":"b","description":"remote"}))
        );
        assert!(merge_editor(&base, &edit, &json!({"title":"remote","zone":"UTC"})).is_none());
    }
    #[test]
    fn only_sent_mutations_are_removed() {
        let mut s = empty();
        s["pending"] =
            json!([{"mutation":"new","body":{"id":"b"}},{"mutation":"sent","body":{"id":"a"}}]);
        let out = reconcile(s, &json!({"tasks":[],"projects":[],"sent":["sent"]}), 1, 0);
        assert_eq!(
            out["pending"],
            json!([{"mutation":"new","body":{"id":"b"}}])
        );
    }
    #[test]
    fn repeat_undo_requires_unmodified_successor() {
        let mut s = empty();
        let old =
            json!({"id":"a","daily":true,"day":"2040-01-02","repeat":"daily","project":"date"});
        apply(&mut s, old.clone(), false);
        let mut done = old.clone();
        done["done"] = json!(true);
        apply(&mut s, done, false);
        assert_eq!(rows(&s, "tasks").len(), 2);
        let mut changed = s.clone();
        changed["tasks"][1]["title"] = json!("edited");
        assert!(!undo_repeat(&mut changed, &old));
        assert!(undo_repeat(&mut s, &old));
        assert_eq!(rows(&s, "tasks").len(), 1);
    }
    #[test]
    fn wire_clears_and_private_copy_ignore_shared_binding() {
        let mut s = empty();
        s["id"] = json!("srv|u");
        s["projects"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"shared","shared":true,"name":"work"}));
        s["preferences"] = json!({"inboxProject":"shared"});
        s["tasks"] =
            json!([{"id":"a","project":"inbox","zone":"UTC","parent":"p","reminders":[15]}]);
        apply(&mut s, json!({"id":"a","project":"inbox"}), false);
        let wire = &s["pending"][0]["body"];
        assert_eq!(wire.get("parent"), Some(&V::Null));
        assert_eq!(wire["zone"], "");
        assert_eq!(wire["reminders"], json!([]));
        s["drafts"] = json!([{"id":"d","project":"shared"}]);
        keep_copy(&mut s);
        assert_eq!(s["pending"][1]["body"]["project"], "inbox");
    }
    #[test]
    fn isolate_conflict() {
        let mut s = empty();
        s["id"] = json!("u");
        apply(
            &mut s,
            json!({"id": "a", "title": "mine", "project": "shared"}),
            false,
        );
        apply(&mut s, json!({"id": "b", "title": "accepted"}), false);
        let mut reply = empty();
        reply["blocked"] = json!(["a"]);
        reply["tasks"] = json!([{"id": "a", "title": "remote"}, {"id": "b", "title": "accepted"}]);
        let mut out = reconcile(s, &reply, 2, 0);
        assert!(rows(&out, "pending").is_empty());
        assert_eq!(out["drafts"][0]["title"], "mine");
        assert_eq!(out["tasks"][0]["title"], "remote");
        keep_copy(&mut out);
        assert_eq!(out["pending"][0]["body"]["project"], "inbox");
        assert_ne!(out["pending"][0]["body"]["id"], "a");
    }
    #[test]
    fn moving_and_golden_views() {
        let mut s = empty();
        let mut b = json!({"id": "1", "title": "A", "project": "inbox", "day": "2026-12-22"});
        apply(&mut s, b.clone(), false);
        assert_eq!(s["tasks"][0]["project"], "date");
        b["project"] = json!("date");
        b["day"] = json!("");
        apply(&mut s, b, false);
        assert_eq!(s["tasks"][0]["project"], "inbox");

        let raw = include_str!("../docs/examples.json");
        let doc: V = serde_json::from_str(raw).unwrap();
        let today = doc["views"]["today"].as_str().unwrap();
        let tomorrow = doc["views"]["tomorrow"].as_str().unwrap();
        for c in doc["views"]["cases"].as_array().unwrap() {
            for v in c["in"].as_array().unwrap() {
                assert!(matches_view(
                    &s,
                    &c["task"],
                    v.as_str().unwrap(),
                    today,
                    tomorrow
                ));
            }
            for v in c["not_in"].as_array().unwrap() {
                assert!(!matches_view(
                    &s,
                    &c["task"],
                    v.as_str().unwrap(),
                    today,
                    tomorrow
                ));
            }
        }
    }
    #[test]
    fn delta_removes_moves_and_keeps_edits() {
        let mut s = empty();
        s["tasks"] = json!([{"id": "a", "project": "p"}, {"id": "b", "project": "p"}, {"id": "c", "project": "p"}]);
        s["pending"] = json!([{"body": {"id": "a", "title": "draft"}}]);
        let reply = json!({"delta": true, "versions": {"p": 2}, "tasks": [{"id": "a", "title": "server"}], "removed": [{"id": "b", "project": "p"}]});
        let out = reconcile(s, &reply, 0, 0);
        assert_eq!(
            out["tasks"],
            json!([{"id": "a", "title": "draft"}, {"id": "c", "project": "p"}])
        );
        assert_eq!(out["versions"], reply["versions"]);
    }
    #[test]
    fn full_subtasks_migrate_inherit_and_cascade() {
        let mut s = empty();
        s["projects"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "p2", "name": "Other", "icon": "", "sortOrder": "c"}));
        s["tasks"] = json!([{
            "id": "root",
            "project": "inbox",
            "title": "Trip",
            "subtasks": [{"id": "c1", "title": "Pack", "done": true, "day": "2026-12-22"}]
        }]);
        migrate_inline_subtasks(&mut s);
        assert_eq!(rows(&s, "tasks").len(), 2);
        assert!(rows(&s, "tasks")[0].get("subtasks").is_none());
        assert_eq!(rows(&s, "tasks")[1]["parent"], "root");
        assert_eq!(rows(&s, "tasks")[1]["project"], "inbox");
        // Dating a subtask keeps its parent's project (does not split into date project).
        let mut dated_child = rows(&s, "tasks")[1].clone();
        dated_child["day"] = json!("2026-12-23");
        apply(&mut s, dated_child, false);
        assert_eq!(
            rows(&s, "tasks").iter().find(|t| t["id"] == "c1").unwrap()["project"],
            "inbox"
        );
        // Moving parent cascades to child.
        let mut moved_root = rows(&s, "tasks")
            .iter()
            .find(|t| t["id"] == "root")
            .unwrap()
            .clone();
        moved_root["project"] = json!("p2");
        apply(&mut s, moved_root, false);
        assert_eq!(
            rows(&s, "tasks").iter().find(|t| t["id"] == "c1").unwrap()["project"],
            "p2"
        );
        // Trashing parent cascades to same-project child; restoring restores child.
        let mut trashed = rows(&s, "tasks")
            .iter()
            .find(|t| t["id"] == "root")
            .unwrap()
            .clone();
        trashed["deleted"] = json!(true);
        apply(&mut s, trashed, false);
        assert_eq!(
            rows(&s, "tasks").iter().find(|t| t["id"] == "c1").unwrap()["deleted"],
            true
        );
        let mut restored = rows(&s, "tasks")
            .iter()
            .find(|t| t["id"] == "root")
            .unwrap()
            .clone();
        restored["deleted"] = json!(false);
        apply(&mut s, restored, false);
        assert_eq!(
            rows(&s, "tasks").iter().find(|t| t["id"] == "c1").unwrap()["deleted"],
            false
        );
        // Moving subtask to another project decouples it from parent's move/trash cascades.
        let mut split_child = rows(&s, "tasks")
            .iter()
            .find(|t| t["id"] == "c1")
            .unwrap()
            .clone();
        split_child["project"] = json!("inbox");
        apply(&mut s, split_child, false);
        assert_eq!(
            rows(&s, "tasks").iter().find(|t| t["id"] == "c1").unwrap()["project"],
            "inbox"
        );
        assert_eq!(
            rows(&s, "tasks").iter().find(|t| t["id"] == "c1").unwrap()["parent"],
            "root"
        );
        let mut trashed_again = rows(&s, "tasks")
            .iter()
            .find(|t| t["id"] == "root")
            .unwrap()
            .clone();
        trashed_again["deleted"] = json!(true);
        apply(&mut s, trashed_again, false);
        assert_ne!(
            rows(&s, "tasks").iter().find(|t| t["id"] == "c1").unwrap()["deleted"],
            true
        );
        assert!(!has_deleted_ancestor(
            &s,
            rows(&s, "tasks").iter().find(|t| t["id"] == "c1").unwrap()
        ));
    }
    #[test]
    fn migrates_local_to_account_and_purges_trash() {
        let mut local = empty();
        local["projects"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "lp1", "name": "Work", "icon": "💼"}));
        local["tasks"] = json!([
            {"id": "lt1", "project": "lp1", "title": "Plan","comments":[{"text":"memo"}]},
            {"id": "lt2", "project": "lp1", "parent": "lt1", "title": "Draft"},
            {"id": "lt3", "project": "inbox", "title": "Gone", "deleted": true}
        ]);
        let mut acct = empty();
        acct["id"] = json!("srv|u1");
        let (ap, at) = migrate_local_to_account(&local, &mut acct, None).unwrap();
        assert_eq!(ap, 1);
        assert_eq!(at, 2);
        let parent = rows(&acct, "tasks")
            .iter()
            .find(|t| t["title"] == "Plan")
            .unwrap();
        let child = rows(&acct, "tasks")
            .iter()
            .find(|t| t["title"] == "Draft")
            .unwrap();
        assert_eq!(child["parent"], parent["id"]);
        assert_eq!(parent["comments"][0]["text"], "memo");
        assert_ne!(parent["id"], "lt1");
        assert_eq!(
            migrate_local_to_account(&local, &mut acct, None).unwrap(),
            (0, 0)
        );
        assert_eq!(rows(&acct, "pending").len(), 2);
        assert_eq!(rows(&acct, "create").len(), 1);
        let purged = purge_trash_local(&mut local);
        assert_eq!(purged, 1);
        assert_eq!(rows(&local, "tasks").len(), 2);
    }
}

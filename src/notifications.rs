use crate::store::{rows, txt};
use chrono::{Local, NaiveDateTime, TimeZone};
use serde_json::{Value as V, json};

fn send(body: String) {
    // No shell, no markup or command-line options from project members.
    let safe = body
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let _ = std::process::Command::new("/usr/bin/notify-send")
        .args(["--app-name=Hina", "--", "Hina", &safe])
        .status();
}

pub fn events(state: &mut V, reply: &V, ru: bool) {
    let last = state["lastEvent"].as_i64();
    let mut latest = last.unwrap_or(0);
    let mut notices = Vec::new();
    let me = txt(state, "login");
    for event in rows(reply, "events") {
        let seq = event["id"].as_i64().unwrap_or(0);
        latest = latest.max(seq);
        if last.is_none_or(|n| seq <= n) {
            continue;
        }
        let action = txt(event, "action");
        let proj_id = txt(event, "project");
        let member_pref_key = match action {
            "create" => Some("notifyCreate"),
            "edit" => Some("notifyEdit"),
            "trash" | "restore" => Some("notifyDelete"),
            "complete" => Some("notifyComplete"),
            "comment" => Some("notifyComment"),
            "invite" => Some("notifyInvite"),
            _ => None,
        };
        if let (Some(pref_key), false) = (member_pref_key, me.is_empty()) {
            let muted = rows(state, "projects")
                .iter()
                .find(|p| txt(p, "id") == proj_id)
                .and_then(|p| p["members"].as_array())
                .and_then(|ms| ms.iter().find(|m| txt(m, "login") == me))
                .and_then(|m| m[pref_key].as_bool())
                == Some(false);
            if muted {
                continue;
            }
        }
        let verb = match (action, ru) {
            ("complete", true) => "выполнил(а)",
            ("complete", false) => "completed",
            ("create", true) => "добавил(а)",
            ("create", false) => "created",
            ("comment", true) => "прокомментировал(а)",
            ("comment", false) => "commented on",
            ("trash", true) => "удалил(а)",
            ("trash", false) => "deleted",
            ("edit", true) => "изменил(а)",
            ("edit", false) => "updated",
            _ => continue,
        };
        let title = rows(state, "tasks")
            .iter()
            .find(|t| t["id"] == event["task"])
            .map(|t| txt(t, "title"))
            .unwrap_or("…");
        notices.push(format!("{} {} «{}»", txt(event, "actor"), verb, title));
    }
    state["lastEvent"] = json!(latest);
    if !notices.is_empty() {
        std::thread::spawn(move || {
            for text in notices.into_iter().take(5) {
                send(text)
            }
        });
    }
}

pub fn reminders(state: &mut V) -> bool {
    let now = Local::now().timestamp();
    let default_time = state["preferences"]["defaultReminderTime"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("09:00");
    let mut fresh = serde_json::Map::new();
    let mut notices = Vec::new();
    for t in rows(state, "tasks") {
        if t["done"] == true || t["deleted"] == true {
            continue;
        }
        let mut offsets: Vec<i64> = Vec::new();
        if let Ok(min) = txt(t, "offset").parse::<i64>() {
            if (0..=5_256_000).contains(&min) {
                offsets.push(min);
            }
        }
        if let Some(arr) = t["reminders"].as_array() {
            for r in arr {
                if let Some(m) = r.as_i64().filter(|m| (0..=5_256_000).contains(m)) {
                    if !offsets.contains(&m) {
                        offsets.push(m);
                    }
                }
            }
        }
        if offsets.is_empty() {
            continue;
        }
        let time = match txt(t, "time") {
            "" => default_time,
            v => v,
        };
        let Ok(due) =
            NaiveDateTime::parse_from_str(&format!("{}T{time}", txt(t, "day")), "%Y-%m-%dT%H:%M")
        else {
            continue;
        };
        let Some(local) = Local.from_local_datetime(&due).earliest() else {
            continue;
        };
        let id = txt(t, "id");
        for min in offsets {
            let stamp = local.timestamp() - min * 60;
            let key = format!("{id}:{min}");
            if stamp <= now && now - stamp < 3600 {
                if state["alerts"][&key] != stamp {
                    notices.push(txt(t, "title").to_string());
                }
                fresh.insert(key, json!(stamp));
            }
        }
    }
    if !notices.is_empty() {
        std::thread::spawn(move || {
            for text in notices.into_iter().take(5) {
                send(text)
            }
        });
    }
    let changed = state["alerts"] != V::Object(fresh.clone());
    state["alerts"] = V::Object(fresh);
    changed
}

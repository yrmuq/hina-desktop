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
    for event in rows(reply, "events") {
        let seq = event["id"].as_i64().unwrap_or(0);
        latest = latest.max(seq);
        if last.is_none_or(|n| seq <= n) || event["action"] != "complete" {
            continue;
        }
        if let Some(task) = rows(reply, "tasks")
            .iter()
            .find(|t| t["id"] == event["task"])
        {
            let done = if ru {
                "выполнил(а)"
            } else {
                "completed"
            };
            notices.push(format!(
                "{} {} «{}»",
                txt(event, "actor"),
                done,
                txt(task, "title")
            ));
        }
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
    let mut fresh = serde_json::Map::new();
    let mut notices = Vec::new();
    for t in rows(state, "tasks") {
        if t["done"] == true || t["deleted"] == true {
            continue;
        }
        let Ok(min) = txt(t, "offset").parse::<i64>() else {
            continue;
        };
        if !(0..=5256000).contains(&min) {
            continue;
        }
        let time = match txt(t, "time") {
            "" => "09:00",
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
        let stamp = local.timestamp() - min * 60;
        let id = txt(t, "id");
        if stamp <= now && now - stamp < 3600 {
            if state["alerts"][id] != stamp {
                notices.push(txt(t, "title").to_string())
            }
            fresh.insert(id.to_string(), json!(stamp));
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

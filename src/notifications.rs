use crate::i18n::{Catalog, LangPref};
use crate::store::{LocalSettings, rows, txt};
use chrono::{DateTime, FixedOffset, Local, NaiveDateTime, TimeZone};
use serde_json::{Value as V, json};

fn parse_fixed_offset(zone: &str) -> Option<FixedOffset> {
    if matches!(zone, "UTC" | "GMT" | "Z" | "Etc/UTC" | "Etc/GMT") {
        return FixedOffset::east_opt(0);
    }
    let (sign, rest) = if let Some(r) = zone.strip_prefix('+') {
        (1i32, r)
    } else if let Some(r) = zone.strip_prefix('-') {
        (-1i32, r)
    } else {
        return None;
    };
    let (hh, mm) = if let Some((h, m)) = rest.split_once(':') {
        (h, m)
    } else if rest.is_ascii() && rest.len() == 4 {
        rest.split_at(2)
    } else if rest.is_ascii() && rest.len() == 2 {
        (rest, "0")
    } else {
        return None;
    };
    let h: i32 = hh.parse().ok()?;
    let m: i32 = mm.parse().ok()?;
    if !(0..=18).contains(&h) || !(0..60).contains(&m) {
        return None;
    }
    FixedOffset::east_opt(sign * (h * 3600 + m * 60))
}

fn zone_offset(zone: &str, stamp: i64, wall_time: bool) -> Option<(i32, i64)> {
    if zone.is_empty()
        || zone.starts_with('/')
        || zone.contains("..")
        || !zone
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'+' | b'-'))
    {
        return None;
    }
    use std::io::Read;
    use std::sync::{Arc, Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<std::collections::HashMap<String, Arc<Vec<u8>>>>> =
        OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().ok()?;
    let data = if let Some(hit) = cache.get(zone) {
        hit.clone()
    } else {
        let file = std::fs::File::open(format!("/usr/share/zoneinfo/{zone}")).ok()?;
        let mut buf = Vec::new();
        file.take(1_048_576).read_to_end(&mut buf).ok()?;
        let data = Arc::new(buf);
        if cache.len() >= 256 {
            cache.clear();
        }
        cache.insert(zone.to_owned(), data.clone());
        data
    };
    drop(cache);
    if data.len() < 44 || &data[0..4] != b"TZif" {
        return None;
    }
    let ver = data[4];
    let rd_u32 = |pos: usize| -> Option<usize> {
        let b: [u8; 4] = data.get(pos..pos.checked_add(4)?)?.try_into().ok()?;
        Some(u32::from_be_bytes(b) as usize)
    };
    let v1_isut = rd_u32(20)?;
    let v1_isstd = rd_u32(24)?;
    let v1_leap = rd_u32(28)?;
    let v1_time = rd_u32(32)?;
    let v1_type = rd_u32(36)?;
    let v1_char = rd_u32(40)?;
    let (hdr, t_size) = if ver >= b'2' {
        let v1_end = 44usize
            .checked_add(v1_time.checked_mul(5)?)?
            .checked_add(v1_type.checked_mul(6)?)?
            .checked_add(v1_char)?
            .checked_add(v1_leap.checked_mul(8)?)?
            .checked_add(v1_isstd)?
            .checked_add(v1_isut)?;
        if data.len() < v1_end.checked_add(44)? || &data[v1_end..v1_end + 4] != b"TZif" {
            (0usize, 4usize)
        } else {
            (v1_end, 8usize)
        }
    } else {
        (0usize, 4usize)
    };
    let time_cnt = rd_u32(hdr.checked_add(32)?)?;
    let type_cnt = rd_u32(hdr.checked_add(36)?)?;
    let body = hdr.checked_add(44)?;
    let trans_times_end = body.checked_add(time_cnt.checked_mul(t_size)?)?;
    let trans_types_end = trans_times_end.checked_add(time_cnt)?;
    let ttinfo_end = trans_types_end.checked_add(type_cnt.checked_mul(6)?)?;
    if data.len() < ttinfo_end || type_cnt == 0 {
        return None;
    }
    let read_tt_off = |idx: usize| -> Option<i32> {
        if idx >= type_cnt {
            return None;
        }
        let pos = trans_types_end.checked_add(idx.checked_mul(6)?)?;
        let b: [u8; 4] = data.get(pos..pos.checked_add(4)?)?.try_into().ok()?;
        Some(i32::from_be_bytes(b))
    };
    let read_trans = |idx: usize| -> Option<i64> {
        let pos = body.checked_add(idx.checked_mul(t_size)?)?;
        if t_size == 8 {
            let b: [u8; 8] = data.get(pos..pos.checked_add(8)?)?.try_into().ok()?;
            Some(i64::from_be_bytes(b))
        } else {
            let b: [u8; 4] = data.get(pos..pos.checked_add(4)?)?.try_into().ok()?;
            Some(i32::from_be_bytes(b) as i64)
        }
    };
    // Transition type indices follow the transition times, before the offset records.
    let offset_after = |count: usize| {
        let kind = if count == 0 {
            0
        } else {
            *data.get(trans_times_end + count - 1)? as usize
        };
        read_tt_off(kind)
    };
    let (mut lo, mut hi) = (0, time_cnt);
    while lo < hi {
        let i = (lo + hi) / 2;
        let before = if wall_time {
            i64::from(offset_after(i)?)
        } else {
            0
        };
        if read_trans(i)?.checked_add(before)? <= stamp {
            lo = i + 1;
        } else {
            hi = i;
        }
    }
    let offset = offset_after(lo)?;
    // Clamp a nonexistent local time to the first instant after the gap.
    let adjusted = if wall_time && lo > 0 {
        stamp.max(read_trans(lo - 1)?.checked_add(i64::from(offset))?)
    } else {
        stamp
    };
    Some((offset, adjusted))
}

pub fn valid_zone(zone: &str) -> bool {
    zone.len() <= 64
        && zone
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'+' | b'-'))
        && (parse_fixed_offset(zone).is_some()
            || zone_offset(zone, Local::now().timestamp(), false).is_some())
}

pub fn task_clock(zone: &str, now: DateTime<Local>) -> DateTime<FixedOffset> {
    let z = zone.trim();
    let offset = parse_fixed_offset(z).or_else(|| {
        zone_offset(z, now.timestamp(), false).and_then(|(o, _)| FixedOffset::east_opt(o))
    });
    now.with_timezone(&offset.unwrap_or(*now.offset()))
}

pub fn resolve_due_timestamp(due: NaiveDateTime, zone: &str) -> Option<i64> {
    let z = zone.trim();
    if let Some(off) = parse_fixed_offset(z) {
        return off
            .from_local_datetime(&due)
            .earliest()
            .map(|d| d.timestamp());
    }
    if let Some((secs, stamp)) = zone_offset(z, due.and_utc().timestamp(), true) {
        return stamp.checked_sub(i64::from(secs));
    }
    let mut at = due;
    for _ in 0..=1440 {
        if let Some(dt) = Local.from_local_datetime(&at).earliest() {
            return Some(dt.timestamp());
        }
        at = at.checked_add_signed(chrono::Duration::minutes(1))?;
    }
    None
}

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
        .args([
            &format!("--app-name={}", crate::APP_NAME),
            "--",
            crate::APP_NAME,
            &safe,
        ])
        .status();
}

fn dispatch(notices: Vec<String>) {
    if !notices.is_empty() {
        std::thread::spawn(move || {
            for text in notices {
                send(text)
            }
        });
    }
}

pub fn events(state: &mut V, reply: &V, ru: bool, cfg: &LocalSettings) {
    dispatch(event_notices(state, reply, ru, cfg));
}

fn event_notices(state: &mut V, reply: &V, ru: bool, cfg: &LocalSettings) -> Vec<String> {
    let last = state["lastEvent"].as_i64();
    let mut latest = last.unwrap_or(0);
    let mut notices = Vec::new();
    let me = txt(state, "login");
    for event in rows(reply, "events") {
        let seq = event["id"].as_i64().unwrap_or(0);
        latest = latest.max(seq);
        // Even when muted, advance the cursor so re-enabling won't replay old events.
        if !cfg.notifications
            || (cfg.hide_notification_text && !notices.is_empty())
            || last.is_none_or(|n| seq <= n)
        {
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
            ("restore", true) => "восстановил(а)",
            ("restore", false) => "restored",
            ("invite", true) => "пригласил(а) в проект",
            ("invite", false) => "invited to project",
            ("edit", true) => "изменил(а)",
            ("edit", false) => "updated",
            _ => continue,
        };
        if cfg.hide_notification_text {
            notices.push(
                if ru {
                    "Изменения в проекте"
                } else {
                    "Project update"
                }
                .to_owned(),
            );
            continue;
        }
        let title = if action == "invite" {
            rows(state, "projects")
                .iter()
                .find(|p| p["id"] == proj_id)
                .map(|p| txt(p, "name"))
                .unwrap_or("…")
        } else {
            rows(state, "tasks")
                .iter()
                .find(|t| t["id"] == event["task"])
                .map(|t| txt(t, "title"))
                .unwrap_or("…")
        };
        notices.push(format!("{} {} «{}»", txt(event, "actor"), verb, title));
    }
    state["lastEvent"] = json!(latest);
    notices
}

pub fn reminders(state: &mut V, cfg: &LocalSettings) -> bool {
    let (changed, notices) = due_notices(state, cfg, Local::now().timestamp());
    dispatch(notices);
    changed
}

fn due_notices(state: &mut V, cfg: &LocalSettings, now: i64) -> (bool, Vec<String>) {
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
        let zone = match txt(t, "zone").trim() {
            "" => cfg.timezone.as_str(),
            explicit => explicit,
        };
        let Some(local_ts) = resolve_due_timestamp(due, zone) else {
            continue;
        };
        let id = txt(t, "id");
        for min in offsets {
            let stamp = local_ts - min * 60;
            if stamp <= now && now - stamp < 3600 {
                let key = format!("{id}:{min}");
                if cfg.notifications && state["alerts"][&key] != stamp {
                    if !cfg.hide_notification_text {
                        notices.push(txt(t, "title").to_owned());
                    } else if notices.is_empty() {
                        let ru = match LangPref::from_str(&cfg.language) {
                            LangPref::Ru => true,
                            LangPref::En => false,
                            LangPref::Auto => Catalog::detect_system_ru(),
                        };
                        notices.push(
                            if ru {
                                "Напоминание о задаче"
                            } else {
                                "Task reminder"
                            }
                            .to_owned(),
                        );
                    }
                }
                fresh.insert(key, json!(stamp));
            }
        }
    }
    let changed = state["alerts"].as_object() != Some(&fresh);
    if changed {
        state["alerts"] = V::Object(fresh);
    }
    (changed, notices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_and_muted_events_never_replay_sensitive_text() {
        let mut state = json!({"lastEvent":1,"tasks":[{"id":"a","title":"secret"}]});
        let reply = json!({"events":[{"id":2,"task":"a","actor":"guest","action":"create"}]});
        let mut cfg = LocalSettings::default();
        assert_eq!(
            event_notices(&mut state, &reply, false, &cfg),
            ["Project update"]
        );
        cfg.hide_notification_text = false;
        assert!(event_notices(&mut state, &reply, false, &cfg).is_empty());
        state["lastEvent"] = json!(1);
        assert_eq!(
            event_notices(&mut state, &reply, false, &cfg),
            ["guest created «secret»"]
        );
        state["lastEvent"] = json!(1);
        cfg.notifications = false;
        assert!(event_notices(&mut state, &reply, false, &cfg).is_empty());
        assert_eq!(state["lastEvent"], 2);
    }

    #[test]
    fn reminder_uses_default_zone_unless_task_has_its_own() {
        let mut cfg = LocalSettings {
            timezone: "Europe/Moscow".into(),
            language: "en".into(),
            ..LocalSettings::default()
        };
        let mut state = json!({"tasks":[
            {"id":"a","title":"secret","day":"2026-06-15","offset":"0"},
            {"id":"b","title":"later","day":"2026-06-15","zone":"UTC","reminders":[0]}
        ]});
        let now = DateTime::parse_from_rfc3339("2026-06-15T06:00:00Z")
            .unwrap()
            .timestamp();
        assert_eq!(due_notices(&mut state, &cfg, now).1, ["Task reminder"]);
        assert_eq!(state["alerts"], json!({"a:0":now}));
        cfg.hide_notification_text = false;
        assert_eq!(
            due_notices(&mut state, &cfg, now),
            (false, Vec::<String>::new())
        );
        let later = now + 3 * 3600;
        assert_eq!(due_notices(&mut state.clone(), &cfg, later).1, ["later"]);
        cfg.notifications = false;
        assert_eq!(
            due_notices(&mut state, &cfg, later),
            (true, Vec::<String>::new())
        );
        cfg.notifications = true;
        assert_eq!(
            due_notices(&mut state, &cfg, later),
            (false, Vec::<String>::new())
        );
    }

    #[test]
    fn rejects_unknown_editor_zones_before_saving() {
        assert!(valid_zone("Europe/Berlin"));
        assert!(valid_zone("UTC"));
        assert!(!valid_zone("Missing/City"));
        assert!(!valid_zone("../etc/passwd"));
    }

    #[test]
    fn resolves_iana_time_and_daylight_transitions() {
        let check = |wall: &str, utc: &str| {
            let time = |s: &str| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").unwrap();
            assert_eq!(
                resolve_due_timestamp(time(wall), "Europe/Berlin"),
                Some(time(utc).and_utc().timestamp())
            );
        };
        check("2026-03-29T02:35", "2026-03-29T01:00");
        check("2026-10-25T02:35", "2026-10-25T00:35");
        check("2026-06-15T12:00", "2026-06-15T10:00");
    }

    #[test]
    fn resolves_utc_and_fixed_offset_zones() {
        let due = NaiveDateTime::parse_from_str("2026-06-15T12:00", "%Y-%m-%dT%H:%M").unwrap();
        let utc_ts = resolve_due_timestamp(due, "UTC").unwrap();
        let msk_ts = resolve_due_timestamp(due, "+03:00").unwrap();
        assert_eq!(utc_ts - msk_ts, 3 * 3600);
        assert!(resolve_due_timestamp(due, "../etc/passwd").is_some());
    }
}

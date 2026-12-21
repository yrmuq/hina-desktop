use crate::store::{bound, rows, txt, uid};
use chrono::NaiveDate;
use serde_json::{Value as V, json};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

pub fn read(path: &Path) -> Result<V, String> {
    let file = std::fs::File::open(path).map_err(|_| "HINA-DESK06 ICS open failed")?;
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 4_000_000)
    {
        return Err("HINA-DESK06 ICS max 4 MB".into());
    }
    let mut s = String::new();
    file.take(4_000_001)
        .read_to_string(&mut s)
        .map_err(|_| "HINA-DESK06 ICS invalid UTF-8")?;
    if s.len() > 4_000_000 {
        return Err("HINA-DESK06 ICS max 4 MB".into());
    }
    parse(&s)
}

fn parse_rrule(raw: &str) -> Option<V> {
    if raw.is_empty() {
        return None;
    }
    let mut parts = HashMap::new();
    for seg in raw.split(';') {
        if let Some((k, v)) = seg.split_once('=') {
            parts.insert(k.trim().to_ascii_uppercase(), v.trim().to_ascii_uppercase());
        }
    }
    let freq = match parts.get("FREQ").map(String::as_str) {
        Some("DAILY") => "daily",
        Some("WEEKLY") => "weekly",
        Some("MONTHLY") => "monthly",
        Some("YEARLY") => "yearly",
        _ => return None,
    };
    let interval = parts
        .get("INTERVAL")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(1)
        .clamp(1, 365);
    let by_weekday: Vec<String> = parts
        .get("BYDAY")
        .map(|s| {
            s.split(',')
                .map(|w| {
                    w.trim()
                        .chars()
                        .rev()
                        .take(2)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect()
                })
                .filter(|w: &String| {
                    matches!(w.as_str(), "MO" | "TU" | "WE" | "TH" | "FR" | "SA" | "SU")
                })
                .collect()
        })
        .unwrap_or_default();
    let mut rule = json!({
        "mode": "scheduled",
        "freq": freq,
        "interval": interval,
        "byWeekday": by_weekday
    });
    if let Some(count) = parts.get("COUNT").and_then(|v| v.parse::<u32>().ok()) {
        if (1..=10_000).contains(&count) {
            rule["maxCount"] = json!(count);
        }
    }
    if let Some(until) = parts.get("UNTIL").and_then(|s| s.get(..8)) {
        if let Ok(d) = NaiveDate::parse_from_str(until, "%Y%m%d") {
            rule["endDate"] = json!(d.to_string());
        }
    }
    Some(rule)
}

fn parse_trigger_minutes(raw: &str) -> Option<u32> {
    // Handles RFC 5545 negative durations like -PT15M, -PT1H, -P1D, -P1DT2H30M.
    let s = raw.trim().strip_prefix("-P")?;
    let mut days = 0u32;
    let mut hours = 0u32;
    let mut mins = 0u32;
    let (date_part, time_part) = s.split_once('T').unwrap_or((s, ""));
    let mut num = String::new();
    for ch in date_part.chars() {
        if ch.is_ascii_digit() {
            num.push(ch);
        } else {
            let v = num.parse::<u32>().unwrap_or(0);
            num.clear();
            match ch {
                'D' => days = days.saturating_add(v),
                'W' => days = days.saturating_add(v.saturating_mul(7)),
                _ => {}
            }
        }
    }
    num.clear();
    for ch in time_part.chars() {
        if ch.is_ascii_digit() {
            num.push(ch);
        } else {
            let v = num.parse::<u32>().unwrap_or(0);
            num.clear();
            match ch {
                'H' => hours = hours.saturating_add(v),
                'M' => mins = mins.saturating_add(v),
                _ => {}
            }
        }
    }
    let total = days
        .saturating_mul(1440)
        .saturating_add(hours.saturating_mul(60))
        .saturating_add(mins);
    (total <= 5_256_000).then_some(total)
}

pub fn parse(s: &str) -> Result<V, String> {
    let mut tasks = vec![];
    let mut skipped = 0;
    let mut seen = HashSet::new();
    let mut fields = HashMap::<String, String>::new();
    let mut alarm_offset: Option<u32> = None;
    let mut inside = false;
    let mut alarm = false;
    let unfolded = s
        .replace("\r\n", "\n")
        .replace("\n ", "")
        .replace("\n\t", "");
    for line in unfolded.lines() {
        match line {
            "BEGIN:VTODO" => {
                inside = true;
                alarm = false;
                alarm_offset = None;
                fields.clear()
            }
            "BEGIN:VEVENT" => skipped += 1,
            "BEGIN:VALARM" => alarm = true,
            "END:VALARM" => alarm = false,
            "END:VTODO" if inside => {
                inside = false;
                let get = |k: &str| fields.get(k).map(String::as_str).unwrap_or("");
                let key = get("UID");
                let deadline = fields.get("DUE").or(fields.get("DTSTART"));
                let date = deadline
                    .and_then(|s| s.get(..8))
                    .and_then(|d| NaiveDate::parse_from_str(d, "%Y%m%d").ok());
                let time = deadline
                    .and_then(|s| s.split_once('T').map(|x| x.1))
                    .filter(|t| t.len() >= 4 && t.bytes().take(4).all(|b| b.is_ascii_digit()))
                    .map(|t| format!("{}:{}", &t[..2], &t[2..4]))
                    .filter(|t| chrono::NaiveTime::parse_from_str(t, "%H:%M").is_ok())
                    .unwrap_or_default();
                let title = get("SUMMARY").trim();
                let rrule_raw = get("RRULE");
                let recurrence = if rrule_raw.is_empty() {
                    None
                } else {
                    match parse_rrule(rrule_raw) {
                        Some(r) if date.is_some() => Some(r),
                        _ => {
                            skipped += 1;
                            continue;
                        }
                    }
                };
                if key.is_empty()
                    || title.is_empty()
                    || title.len() > 2000
                    || deadline.is_some() && date.is_none()
                    || !seen.insert(key.to_owned())
                {
                    skipped += 1;
                    continue;
                }
                let prio = match get("PRIORITY").parse::<u8>().unwrap_or(0) {
                    1..=3 => 1,
                    4..=5 => 2,
                    6..=8 => 3,
                    _ => 4,
                };
                let mut item = json!({
                    "id": uid(),
                    "icsUid": key,
                    "title": title,
                    "description": get("DESCRIPTION"),
                    "url": get("URL"),
                    "tags": get("CATEGORIES"),
                    "priority": prio,
                    "done": get("STATUS") == "COMPLETED",
                    "daily": recurrence.is_some(),
                    "day": date.map(|d| d.to_string()).unwrap_or_default(),
                    "time": time,
                    "offset": alarm_offset.map(|m| m.to_string()).unwrap_or_default(),
                });
                if let Some(rec) = recurrence {
                    item["repeat"] = rec["freq"].clone();
                    item["recurrence"] = rec;
                }
                if item.to_string().len() > 60_000 {
                    skipped += 1;
                    continue;
                }
                tasks.push(item);
                if tasks.len() > 2000 {
                    return Err("HINA-DESK06 ICS max 2000 tasks".into());
                }
            }
            _ if inside && alarm => {
                if let Some((key, value)) = line.split_once(':') {
                    let k = key.split(';').next().unwrap().to_ascii_uppercase();
                    if k == "TRIGGER" && alarm_offset.is_none() {
                        alarm_offset = parse_trigger_minutes(value);
                    }
                }
            }
            _ if inside && !alarm => {
                if let Some((key, value)) = line.split_once(':') {
                    let k = key.split(';').next().unwrap().to_ascii_uppercase();
                    fields.insert(
                        k,
                        value
                            .replace("\\n", "\n")
                            .replace("\\,", ",")
                            .replace("\\;", ";"),
                    );
                }
            }
            _ => (),
        }
    }
    Ok(json!({"tasks": tasks, "skipped": skipped}))
}

pub fn include(state: &mut V, preview: &V) {
    let existing: HashSet<String> = rows(state, "tasks")
        .iter()
        .map(|t| txt(t, "icsUid").to_string())
        .collect();
    let mut tasks = Vec::new();
    for item in rows(preview, "tasks") {
        if existing.contains(txt(item, "icsUid")) {
            continue;
        }
        let mut b = item.clone();
        b["project"] = json!(bound(
            state,
            if txt(item, "day").is_empty() {
                "inbox"
            } else {
                "date"
            }
        ));
        if state["id"] != "local" {
            state["pending"]
                .as_array_mut()
                .unwrap()
                .push(json!({"mutation": uid(), "body": b}))
        }
        tasks.push(b)
    }
    state["tasks"].as_array_mut().unwrap().extend(tasks)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_time_priority_tags_rrule_and_alarm() {
        let ics = "BEGIN:VTODO\r\nUID:u1\r\nSUMMARY:Review\\, docs\r\nDUE:20261222T143000\r\nPRIORITY:1\r\nCATEGORIES:work,hina\r\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR\r\nBEGIN:VALARM\r\nTRIGGER:-PT30M\r\nEND:VALARM\r\nEND:VTODO";
        let p = parse(ics).unwrap();
        let t = &p["tasks"][0];
        assert_eq!(t["title"], "Review, docs");
        assert_eq!(t["day"], "2026-12-22");
        assert_eq!(t["time"], "14:30");
        assert_eq!(t["priority"], 1);
        assert_eq!(t["tags"], "work,hina");
        assert_eq!(t["offset"], "30");
        assert_eq!(t["recurrence"]["freq"], "weekly");
        assert_eq!(t["recurrence"]["interval"], 2);
    }
}

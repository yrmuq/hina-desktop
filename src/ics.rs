use crate::store::{bound, rows, txt, uid};
use chrono::NaiveDate;
use serde_json::{Value as V, json};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

pub fn read(path: &Path) -> Result<V, String> {
    let file = std::fs::File::open(path).map_err(|_| "ICS · open")?;
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 2_000_000)
    {
        return Err("ICS · max 2 MB".into());
    }
    let mut s = String::new();
    file.take(2_000_001)
        .read_to_string(&mut s)
        .map_err(|_| "ICS · UTF-8")?;
    if s.len() > 2_000_000 {
        return Err("ICS · max 2 MB".into());
    }
    parse(&s)
}

fn parse(s: &str) -> Result<V, String> {
    let mut tasks = vec![];
    let mut skipped = 0;
    let mut seen = HashSet::new();
    let mut fields = HashMap::<String, String>::new();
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
                let title = get("SUMMARY").trim();
                if key.is_empty()
                    || title.is_empty()
                    || title.len() > 2000
                    || fields.contains_key("RECURRENCE-ID")
                    || fields.contains_key("EXDATE")
                    || deadline.is_some() && date.is_none()
                    || !matches!(get("RRULE"), "" | "FREQ=DAILY")
                    || !get("RRULE").is_empty() && date.is_none()
                    || !seen.insert(key.to_owned())
                {
                    skipped += 1;
                    continue;
                }
                let item = json!({"id":uid(),"icsUid":key,"title":title,"description":get("DESCRIPTION"),"url":get("URL"),"done":get("STATUS")=="COMPLETED","daily":get("RRULE")=="FREQ=DAILY","day":date.map(|d|d.to_string()).unwrap_or_default()});
                if item.to_string().len() > 60_000 {
                    skipped += 1;
                    continue;
                }
                tasks.push(item);
                if tasks.len() > 2000 {
                    return Err("ICS · max 2000".into());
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
    Ok(json!({"tasks":tasks,"skipped":skipped}))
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
                .push(json!({"mutation":uid(),"body":b}))
        }
        tasks.push(b)
    }
    state["tasks"].as_array_mut().unwrap().extend(tasks)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folded_and_reimport() {
        let mut state = crate::store::empty();
        let p=parse("BEGIN:VTODO\r\nSUMMARY:Hello\\,\r\n  world\r\nUID:abc\r\nDUE;VALUE=DATE:20261222\r\nEND:VTODO").unwrap();
        include(&mut state, &p);
        include(&mut state, &p);
        assert_eq!(rows(&state, "tasks").len(), 1);
        assert_eq!(state["tasks"][0]["project"], "date");
        assert_eq!(state["tasks"][0]["title"], "Hello, world");
    }
    #[test]
    fn skip_unsupported() {
        let p = parse("BEGIN:VTODO\nUID:t\nSUMMARY:Water\nRRULE:FREQ=MONTHLY\nEND:VTODO").unwrap();
        assert_eq!(p["skipped"], 1);
    }
}

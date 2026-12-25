use crate::store::{bound, rows, txt, uid};
use chrono::{DateTime, FixedOffset, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde_json::{Value as V, json};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

const MAX_FILE_BYTES: u64 = 32_000_000;
const MAX_TASKS_PER_COLLECTION: usize = 50_000;
const MAX_REMINDERS: usize = 20;

pub fn read(path: &Path) -> Result<V, String> {
    let file = std::fs::File::open(path).map_err(|_| "HINA-DESK06 ICS open failed")?;
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE_BYTES)
    {
        return Err("HINA-DESK06 ICS max 32 MB".into());
    }
    let mut s = String::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_string(&mut s)
        .map_err(|_| "HINA-DESK06 ICS invalid UTF-8")?;
    if s.len() as u64 > MAX_FILE_BYTES {
        return Err("HINA-DESK06 ICS max 32 MB".into());
    }
    parse(&s)
}

#[derive(Default)]
struct ImportStats {
    skipped: usize,
    events_skipped: usize,
    cancelled_skipped: usize,
    tz_converted: usize,
    dtstart_collapsed: usize,
    unsupported_rrule: usize,
    recurring_no_date: usize,
    ignored_alarms: usize,
    flattened_subtask_notes: usize,
    unknown_tzids: HashSet<String>,
}

impl ImportStats {
    fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.tz_converted > 0 {
            out.push(format!(
                "Converted {} UTC/TZID timestamps to local time",
                self.tz_converted
            ));
        }
        if !self.unknown_tzids.is_empty() {
            let mut list: Vec<&str> = self.unknown_tzids.iter().map(String::as_str).collect();
            list.sort_unstable();
            out.push(format!(
                "Unknown timezone(s) kept as wall time: {}",
                list.join(", ")
            ));
        }
        if self.dtstart_collapsed > 0 {
            out.push(format!(
                "DTSTART omitted on {} tasks that also had DUE",
                self.dtstart_collapsed
            ));
        }
        if self.unsupported_rrule > 0 {
            out.push(format!(
                "Skipped {} tasks with unsupported recurrence rules",
                self.unsupported_rrule
            ));
        }
        if self.recurring_no_date > 0 {
            out.push(format!(
                "Skipped {} recurring tasks without due or start date",
                self.recurring_no_date
            ));
        }
        if self.cancelled_skipped > 0 {
            out.push(format!(
                "Skipped {} cancelled tasks",
                self.cancelled_skipped
            ));
        }
        if self.events_skipped > 0 {
            out.push(format!("Ignored {} calendar events", self.events_skipped));
        }
        if self.ignored_alarms > 0 {
            out.push(format!(
                "Ignored {} unsupported/absolute reminders",
                self.ignored_alarms
            ));
        }
        if self.flattened_subtask_notes > 0 {
            out.push(format!(
                "Flattened {} subtasks that had extra metadata (notes/dates)",
                self.flattened_subtask_notes
            ));
        }
        out
    }
}

fn unescape_ical(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(',') => out.push(','),
                Some(';') => out.push(';'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn parse_param(key_and_params: &str, wanted: &str) -> Option<String> {
    for seg in key_and_params.split(';').skip(1) {
        let (k, v) = seg.split_once('=')?;
        if k.trim().eq_ignore_ascii_case(wanted) {
            return Some(v.trim().trim_matches('"').to_owned());
        }
    }
    None
}

fn parse_utc_offset(raw: &str) -> Option<FixedOffset> {
    let s = raw.trim();
    let (sign, rest) = if let Some(r) = s.strip_prefix('+') {
        (1i32, r)
    } else if let Some(r) = s.strip_prefix('-') {
        (-1i32, r)
    } else {
        return None;
    };
    let digits: String = rest.chars().filter(char::is_ascii_digit).collect();
    if digits.len() != 4 && digits.len() != 6 {
        return None;
    }
    let h: i32 = digits[..2].parse().ok()?;
    let m: i32 = digits[2..4].parse().ok()?;
    let sec: i32 = if digits.len() == 6 {
        digits[4..6].parse().ok()?
    } else {
        0
    };
    if h > 23 || m > 59 || sec > 59 {
        return None;
    }
    FixedOffset::east_opt(sign * (h * 3600 + m * 60 + sec))
}

/// Safe lookup of IANA TZif v2/v3 UTC offset at `naive_local` from `/usr/share/zoneinfo`.
fn tzif_offset_at(tzid: &str, naive_local: NaiveDateTime) -> Option<FixedOffset> {
    if tzid.is_empty()
        || tzid.starts_with('/')
        || tzid.contains("..")
        || !tzid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'+' | b'-' | b'.'))
    {
        return None;
    }
    let path = Path::new("/usr/share/zoneinfo").join(tzid);
    if !path.is_file() {
        return None;
    }
    let mut data = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(65_536)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() < 44 || &data[..4] != b"TZif" {
        return None;
    }
    let be_u32 = |off: usize| -> Option<usize> {
        Some(u32::from_be_bytes(data.get(off..off + 4)?.try_into().ok()?) as usize)
    };
    let be_i32 = |off: usize| -> Option<i32> {
        Some(i32::from_be_bytes(data.get(off..off + 4)?.try_into().ok()?))
    };
    let be_i64 = |off: usize| -> Option<i64> {
        Some(i64::from_be_bytes(data.get(off..off + 8)?.try_into().ok()?))
    };
    let version = data[4];
    let tzh_v1_end = {
        let isut = be_u32(20)?;
        let isstd = be_u32(24)?;
        let leap = be_u32(28)?;
        let timecnt = be_u32(32)?;
        let typecnt = be_u32(36)?;
        let charcnt = be_u32(40)?;
        44 + timecnt * 4 + timecnt + typecnt * 6 + charcnt + leap * 8 + isstd + isut
    };
    let (hdr, time_size) = if version >= b'2' && data.len() >= tzh_v1_end + 44 {
        if data.get(tzh_v1_end..tzh_v1_end + 4)? == b"TZif" {
            (tzh_v1_end, 8usize)
        } else {
            (0, 4)
        }
    } else {
        (0, 4)
    };
    let timecnt = be_u32(hdr + 32)?;
    let typecnt = be_u32(hdr + 36)?;
    if typecnt == 0 {
        return None;
    }
    let times_start = hdr + 44;
    let types_idx_start = times_start + timecnt * time_size;
    let ttinfo_start = types_idx_start + timecnt;
    let first_offset = be_i32(ttinfo_start)?;
    let approx_utc = naive_local.and_utc().timestamp() - first_offset as i64;
    let mut chosen_idx = 0usize;
    for i in 0..timecnt {
        let t = if time_size == 8 {
            be_i64(times_start + i * 8)?
        } else {
            be_i32(times_start + i * 4)? as i64
        };
        let next_idx = *data.get(types_idx_start + i)? as usize;
        if next_idx >= typecnt {
            continue;
        }
        let prev_off = be_i32(ttinfo_start + chosen_idx * 6)? as i64;
        if naive_local.and_utc().timestamp() >= t + prev_off || approx_utc >= t {
            // Re-evaluate against the transition instant using previous offset.
            if naive_local.and_utc().timestamp() - prev_off >= t {
                chosen_idx = next_idx;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    let off = be_i32(ttinfo_start + chosen_idx * 6)?;
    FixedOffset::east_opt(off)
}

fn parse_vtimezones(unfolded: &str) -> HashMap<String, FixedOffset> {
    let mut map = HashMap::new();
    let mut in_vz = false;
    let mut in_std = false;
    let mut tzid = String::new();
    let mut offset: Option<FixedOffset> = None;
    for line in unfolded.lines() {
        match line {
            "BEGIN:VTIMEZONE" => {
                in_vz = true;
                in_std = false;
                tzid.clear();
                offset = None;
            }
            "END:VTIMEZONE" if in_vz => {
                if !tzid.is_empty() {
                    if let Some(off) = offset {
                        map.insert(tzid.clone(), off);
                    }
                }
                in_vz = false;
            }
            "BEGIN:STANDARD" if in_vz => in_std = true,
            "END:STANDARD" if in_vz => in_std = false,
            _ if in_vz => {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.split(';').next().unwrap_or("").to_ascii_uppercase();
                    if key == "TZID" {
                        tzid = v.trim().to_owned();
                    } else if key == "TZOFFSETTO" && (in_std || offset.is_none()) {
                        if let Some(off) = parse_utc_offset(v) {
                            offset = Some(off);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    map
}

fn resolve_tz_offset(
    tzid: &str,
    naive_local: NaiveDateTime,
    vtz: &HashMap<String, FixedOffset>,
) -> Option<FixedOffset> {
    let upper = tzid.trim().to_ascii_uppercase();
    if matches!(upper.as_str(), "UTC" | "GMT" | "ETC/UTC" | "ETC/GMT" | "Z") {
        return FixedOffset::east_opt(0);
    }
    if let Some(off) = tzif_offset_at(tzid, naive_local) {
        return Some(off);
    }
    vtz.get(tzid).copied()
}

fn parse_naive_datetime_value(raw: &str) -> Option<(NaiveDate, Option<(u32, u32, u32)>, bool)> {
    let s = raw.trim();
    if !s.is_ascii() || s.len() < 8 {
        return None;
    }
    let date = NaiveDate::parse_from_str(&s[..8], "%Y%m%d").ok()?;
    let is_utc = s.ends_with('Z') || s.ends_with('z');
    if let Some(rest) = s.split_once('T').map(|x| x.1) {
        let time_digits = rest.trim_end_matches(['Z', 'z']);
        if time_digits.len() >= 4 && time_digits.bytes().take(4).all(|b| b.is_ascii_digit()) {
            let h: u32 = time_digits[..2].parse().ok()?;
            let m: u32 = time_digits[2..4].parse().ok()?;
            let sec: u32 = if time_digits.len() >= 6
                && time_digits
                    .bytes()
                    .skip(4)
                    .take(2)
                    .all(|b| b.is_ascii_digit())
            {
                time_digits[4..6].parse().ok()?
            } else {
                0
            };
            if h < 24 && m < 60 && sec < 60 {
                return Some((date, Some((h, m, sec)), is_utc));
            }
        }
        return None;
    }
    Some((date, None, false))
}

fn parse_ical_datetime<F>(
    raw: &str,
    value_param: Option<&str>,
    tzid_param: Option<&str>,
    vtz: &HashMap<String, FixedOffset>,
    to_target_local: &F,
    stats: &mut ImportStats,
) -> Option<(NaiveDate, String)>
where
    F: Fn(DateTime<Utc>) -> NaiveDateTime,
{
    let (date, time_opt, is_utc) = parse_naive_datetime_value(raw)?;
    if value_param.is_some_and(|v| v.eq_ignore_ascii_case("DATE")) || time_opt.is_none() {
        return Some((date, String::new()));
    }
    let (h, m, sec) = time_opt?;
    let naive = date.and_hms_opt(h, m, sec)?;
    if is_utc {
        let local_dt = to_target_local(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc));
        stats.tz_converted += 1;
        return Some((local_dt.date(), local_dt.format("%H:%M").to_string()));
    }
    if let Some(tzid) = tzid_param.filter(|z| !z.trim().is_empty()) {
        if let Some(src_off) = resolve_tz_offset(tzid, naive, vtz) {
            if let Some(utc_dt) = src_off.from_local_datetime(&naive).earliest() {
                let local_dt = to_target_local(utc_dt.with_timezone(&Utc));
                if local_dt != naive {
                    stats.tz_converted += 1;
                }
                return Some((local_dt.date(), local_dt.format("%H:%M").to_string()));
            }
        }
        stats.unknown_tzids.insert(tzid.to_owned());
    }
    Some((date, format!("{h:02}:{m:02}")))
}

fn parse_ordinal_weekday(token: &str) -> Option<(Option<i8>, &'static str)> {
    let t = token.trim().to_ascii_uppercase();
    if !t.is_ascii() || t.len() < 2 {
        return None;
    }
    let (num_part, wd_part) = t.split_at(t.len() - 2);
    let wd = match wd_part {
        "MO" => "MO",
        "TU" => "TU",
        "WE" => "WE",
        "TH" => "TH",
        "FR" => "FR",
        "SA" => "SA",
        "SU" => "SU",
        _ => return None,
    };
    if num_part.is_empty() {
        return Some((None, wd));
    }
    let n: i8 = num_part.parse().ok()?;
    if n == 0 || !(-5..=5).contains(&n) {
        return None;
    }
    Some((Some(n), wd))
}

fn parse_rrule<F>(
    raw: &str,
    vtz: &HashMap<String, FixedOffset>,
    to_target_local: &F,
) -> Option<(V, Option<u32>)>
where
    F: Fn(DateTime<Utc>) -> NaiveDateTime,
{
    if raw.is_empty() {
        return None;
    }
    let mut parts = HashMap::new();
    for seg in raw.split(';') {
        if let Some((k, v)) = seg.split_once('=') {
            parts.insert(k.trim().to_ascii_uppercase(), v.trim().to_ascii_uppercase());
        }
    }
    for unsupported in ["BYWEEKNO", "BYYEARDAY", "BYHOUR", "BYMINUTE", "BYSECOND"] {
        if parts.contains_key(unsupported) {
            return None;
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
    let mut rule = json!({
        "mode": "scheduled",
        "freq": freq,
        "interval": interval,
        "byWeekday": []
    });
    let mut anchor_override: Option<u32> = None;

    if freq == "weekly" {
        if let Some(byday) = parts.get("BYDAY") {
            let mut wds = Vec::new();
            for tok in byday.split(',') {
                let (ord, wd) = parse_ordinal_weekday(tok)?;
                if ord.is_some() {
                    return None;
                }
                if !wds.iter().any(|x| x == wd) {
                    wds.push(wd.to_owned());
                }
            }
            rule["byWeekday"] = json!(wds);
        }
    } else if freq == "monthly" || freq == "yearly" {
        if freq == "yearly" {
            if let Some(bm) = parts.get("BYMONTH") {
                let mut months = Vec::new();
                for tok in bm.split(',') {
                    let m: u8 = tok.trim().parse().ok()?;
                    if !(1..=12).contains(&m) {
                        return None;
                    }
                    if !months.contains(&m) {
                        months.push(m);
                    }
                }
                if !months.is_empty() {
                    months.sort_unstable();
                    rule["byMonth"] = json!(months);
                }
            }
        }
        if let Some(bmd) = parts.get("BYMONTHDAY") {
            let mut days = Vec::new();
            for tok in bmd.split(',') {
                let d: i8 = tok.trim().parse().ok()?;
                if d != -1 && !(1..=31).contains(&d) {
                    return None;
                }
                if !days.contains(&d) {
                    days.push(d);
                }
            }
            if days.is_empty() {
                return None;
            }
            if freq == "monthly" && days.len() == 1 && !parts.contains_key("BYDAY") {
                if days[0] == -1 {
                    rule["monthlyMode"] = json!("last_day");
                } else {
                    rule["monthlyMode"] = json!("day_of_month");
                    anchor_override = Some(days[0] as u32);
                }
            } else {
                rule["monthlyDays"] = json!(days);
            }
        }
        if let Some(byday) = parts.get("BYDAY") {
            let setpos_list: Vec<i8> = parts
                .get("BYSETPOS")
                .map(|raw| {
                    raw.split(',')
                        .filter_map(|s| s.trim().parse::<i8>().ok())
                        .filter(|&n| n != 0 && (-5..=5).contains(&n))
                        .collect()
                })
                .unwrap_or_default();
            let mut wds: Vec<(i8, &'static str)> = Vec::new();
            for tok in byday.split(',') {
                let (ord, wd) = parse_ordinal_weekday(tok)?;
                if let Some(n) = ord {
                    if !wds.contains(&(n, wd)) {
                        wds.push((n, wd));
                    }
                } else if !setpos_list.is_empty() {
                    // Only single-weekday BYSETPOS maps cleanly to nth_weekday/monthlyWeekdays.
                    if byday.split(',').count() != 1 {
                        return None;
                    }
                    for &sp in &setpos_list {
                        if !wds.contains(&(sp, wd)) {
                            wds.push((sp, wd));
                        }
                    }
                } else {
                    return None;
                }
            }
            if wds.is_empty() {
                return None;
            }
            if freq == "monthly" && wds.len() == 1 && !parts.contains_key("BYMONTHDAY") {
                rule["monthlyMode"] = json!("nth_weekday");
                rule["nth"] = json!(wds[0].0);
                rule["weekday"] = json!(wds[0].1);
            } else {
                rule["monthlyWeekdays"] = json!(
                    wds.into_iter()
                        .map(|(n, wd)| json!({"nth": n, "weekday": wd}))
                        .collect::<Vec<_>>()
                );
            }
        }
    }

    if let Some(count) = parts.get("COUNT").and_then(|v| v.parse::<u32>().ok()) {
        if (1..=10_000).contains(&count) {
            rule["maxCount"] = json!(count);
        }
    }
    if let Some(until_raw) = parts.get("UNTIL") {
        let mut dummy = ImportStats::default();
        if let Some((d, _)) =
            parse_ical_datetime(until_raw, None, None, vtz, to_target_local, &mut dummy)
        {
            rule["endDate"] = json!(d.to_string());
        }
    }
    Some((rule, anchor_override))
}

fn parse_trigger_minutes(raw: &str) -> Option<u32> {
    // Handles RFC 5545 negative durations like -PT15M, -PT1H, -P1D, -P1DT2H30M.
    let trimmed = raw.trim();
    if trimmed == "PT0S" || trimmed == "P0D" || trimmed == "-PT0S" || trimmed == "-P0D" {
        return Some(0);
    }
    let s = trimmed.strip_prefix("-P")?;
    let mut days = 0u32;
    let mut hours = 0u32;
    let mut mins = 0u32;
    let (date_part, time_part) = s.split_once('T').unwrap_or((s, ""));
    let mut num = String::new();
    for ch in date_part.chars() {
        if ch.is_ascii_digit() {
            num.push(ch);
        } else {
            let v = num.parse::<u32>().ok()?;
            num.clear();
            match ch {
                'D' => days = days.saturating_add(v),
                'W' => days = days.saturating_add(v.saturating_mul(7)),
                _ => return None,
            }
        }
    }
    num.clear();
    for ch in time_part.chars() {
        if ch.is_ascii_digit() {
            num.push(ch);
        } else {
            let v = num.parse::<u32>().ok()?;
            num.clear();
            match ch {
                'H' => hours = hours.saturating_add(v),
                'M' => mins = mins.saturating_add(v),
                'S' if v >= 30 => mins = mins.saturating_add(1),
                'S' => {}
                _ => return None,
            }
        }
    }
    let total = days
        .saturating_mul(1440)
        .saturating_add(hours.saturating_mul(60))
        .saturating_add(mins);
    (total <= 5_256_000).then_some(total)
}

#[derive(Clone)]
struct PropVal {
    value: String,
    value_param: Option<String>,
    tzid_param: Option<String>,
}

fn unfold_ical(s: &str) -> String {
    s.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace("\n ", "")
        .replace("\n\t", "")
}

/// Resolve parent-child `RELATED-TO` links into full-fledged child tasks with `parent` UUIDs.
/// Every child keeps all fields (description, due date/time, reminders, recurrence, tags, etc.).
fn resolve_subtasks(mut items: Vec<(V, Option<String>)>) -> Vec<V> {
    let n = items.len();
    let uid_to_idx: HashMap<String, usize> = items
        .iter()
        .enumerate()
        .map(|(i, (t, _))| (txt(t, "icsUid").to_owned(), i))
        .collect();
    let mut parent_idx: Vec<Option<usize>> = vec![None; n];
    for (i, (_, p_uid)) in items.iter().enumerate() {
        if let Some(pu) = p_uid.as_deref() {
            if let Some(&pi) = uid_to_idx.get(pu) {
                if pi != i {
                    parent_idx[i] = Some(pi);
                }
            }
        }
    }
    for i in 0..n {
        let mut cur = parent_idx[i];
        let mut steps = 0usize;
        while let Some(p) = cur {
            if p == i || steps > n {
                parent_idx[i] = None;
                break;
            }
            cur = parent_idx[p];
            steps += 1;
        }
    }
    let mut depth = vec![0usize; n];
    for i in 0..n {
        let mut cur = i;
        let mut d = 0usize;
        while let Some(p) = parent_idx[cur] {
            cur = p;
            d += 1;
        }
        depth[i] = d;
    }
    let parent_ids: Vec<Option<String>> = parent_idx
        .iter()
        .map(|p| p.map(|pi| txt(&items[pi].0, "id").to_owned()))
        .collect();
    for (i, pid) in parent_ids.into_iter().enumerate() {
        if let Some(p) = pid {
            items[i].0["parent"] = json!(p);
        }
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| (depth[i], i));
    order.into_iter().map(|i| items[i].0.clone()).collect()
}

/// Resolve parent-child `RELATED-TO` links across all CalDAV lists without flattening subtasks.
/// Child tasks move into their root ancestor's list and keep every imported field intact.
pub fn resolve_subtasks_grouped(
    groups: Vec<(String, String, Vec<(V, Option<String>)>, usize)>,
) -> (Vec<V>, Vec<V>, usize, usize, Vec<String>) {
    let mut flat: Vec<(usize, V, Option<String>)> = Vec::new();
    let mut seen_uids: HashSet<String> = HashSet::new();
    let mut meta: Vec<(String, String, usize)> = Vec::new();
    for (list_idx, (name, color, items, skipped)) in groups.into_iter().enumerate() {
        meta.push((name, color, skipped));
        for (task, p_uid) in items {
            let u = txt(&task, "icsUid").to_owned();
            if !u.is_empty() && !seen_uids.insert(u) {
                continue;
            }
            flat.push((list_idx, task, p_uid));
        }
    }
    let n = flat.len();
    let uid_to_idx: HashMap<String, usize> = flat
        .iter()
        .enumerate()
        .map(|(i, (_, t, _))| (txt(t, "icsUid").to_owned(), i))
        .collect();
    let mut parent_idx: Vec<Option<usize>> = vec![None; n];
    for (i, (_, _, p_uid)) in flat.iter().enumerate() {
        if let Some(pu) = p_uid.as_deref() {
            if let Some(&pi) = uid_to_idx.get(pu) {
                if pi != i {
                    parent_idx[i] = Some(pi);
                }
            }
        }
    }
    for i in 0..n {
        let mut cur = parent_idx[i];
        let mut steps = 0usize;
        while let Some(p) = cur {
            if p == i || steps > n {
                parent_idx[i] = None;
                break;
            }
            cur = parent_idx[p];
            steps += 1;
        }
    }
    let mut depth = vec![0usize; n];
    let mut root_of = vec![0usize; n];
    for i in 0..n {
        let mut cur = i;
        let mut d = 0usize;
        while let Some(p) = parent_idx[cur] {
            cur = p;
            d += 1;
        }
        root_of[i] = cur;
        depth[i] = d;
    }
    let parent_ids: Vec<Option<String>> = parent_idx
        .iter()
        .map(|p| p.map(|pi| txt(&flat[pi].1, "id").to_owned()))
        .collect();
    for (i, pid) in parent_ids.into_iter().enumerate() {
        if let Some(p) = pid {
            flat[i].1["parent"] = json!(p);
        }
        flat[i].0 = flat[root_of[i]].0;
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| (depth[i], i));

    let mut per_list_tasks: Vec<Vec<V>> = vec![Vec::new(); meta.len()];
    let mut all_tasks = Vec::new();
    let mut total_subs = 0usize;
    let mut total_done = 0usize;
    for i in order {
        let (list_idx, ref task, _) = flat[i];
        if !txt(task, "parent").is_empty() {
            total_subs += 1;
        }
        if task["done"] == true {
            total_done += 1;
        }
        all_tasks.push(task.clone());
        per_list_tasks[list_idx].push(task.clone());
    }

    let mut lists = Vec::new();
    for ((name, color, skipped), tasks) in meta.into_iter().zip(per_list_tasks) {
        if tasks.is_empty() {
            continue;
        }
        let sub_count = tasks
            .iter()
            .filter(|t| !txt(t, "parent").is_empty())
            .count();
        let done_count = tasks.iter().filter(|t| t["done"] == true).count();
        lists.push(json!({
            "name": name,
            "color": color,
            "tasks": tasks,
            "skipped": skipped,
            "subtasks": sub_count,
            "done": done_count,
        }));
    }
    (lists, all_tasks, total_subs, total_done, Vec::new())
}

pub fn parse_raw(s: &str) -> Result<(Vec<(V, Option<String>)>, usize, Vec<String>), String> {
    parse_raw_with_converter(s, |utc| utc.with_timezone(&Local).naive_local())
}

pub fn parse_with_converter<F>(s: &str, to_target_local: F) -> Result<V, String>
where
    F: Fn(DateTime<Utc>) -> NaiveDateTime,
{
    let (raw_items, skipped, warnings) = parse_raw_with_converter(s, to_target_local)?;
    let tasks = resolve_subtasks(raw_items);
    Ok(json!({
        "tasks": tasks,
        "skipped": skipped,
        "warnings": warnings
    }))
}

fn parse_raw_with_converter<F>(
    s: &str,
    to_target_local: F,
) -> Result<(Vec<(V, Option<String>)>, usize, Vec<String>), String>
where
    F: Fn(DateTime<Utc>) -> NaiveDateTime,
{
    let unfolded = unfold_ical(s);
    let vtz = parse_vtimezones(&unfolded);
    let mut raw_items: Vec<(V, Option<String>)> = Vec::new();
    let mut stats = ImportStats::default();
    let mut seen = HashSet::new();
    let mut fields: HashMap<String, PropVal> = HashMap::new();
    let mut parent_uid: Option<String> = None;
    let mut alarms: Vec<u32> = Vec::new();
    let mut alarm_action = String::new();
    let mut alarm_trigger: Option<(String, Option<String>)> = None;
    let mut inside = false;
    let mut alarm = false;

    for line in unfolded.lines() {
        let trimmed = line.trim_end();
        match trimmed {
            "BEGIN:VTODO" => {
                inside = true;
                alarm = false;
                fields.clear();
                parent_uid = None;
                alarms.clear();
            }
            "BEGIN:VEVENT" if !inside => stats.events_skipped += 1,
            "BEGIN:VALARM" if inside => {
                alarm = true;
                alarm_action.clear();
                alarm_trigger = None;
            }
            "END:VALARM" if inside && alarm => {
                alarm = false;
                let action_ok = alarm_action.is_empty()
                    || alarm_action.eq_ignore_ascii_case("DISPLAY")
                    || alarm_action.eq_ignore_ascii_case("AUDIO");
                if let Some((trig, val_param)) = alarm_trigger.take() {
                    let is_abs = val_param.is_some_and(|v| v.eq_ignore_ascii_case("DATE-TIME"));
                    if action_ok && !is_abs {
                        if let Some(mins) = parse_trigger_minutes(&trig) {
                            if !alarms.contains(&mins) && alarms.len() < MAX_REMINDERS {
                                alarms.push(mins);
                            }
                        } else {
                            stats.ignored_alarms += 1;
                        }
                    } else {
                        stats.ignored_alarms += 1;
                    }
                }
            }
            "END:VTODO" if inside => {
                inside = false;
                alarm = false;
                let get = |k: &str| fields.get(k).map(|p| p.value.as_str()).unwrap_or("");
                let key = get("UID").trim().to_owned();
                let title = get("SUMMARY").trim().to_owned();
                let status = get("STATUS").trim().to_ascii_uppercase();
                if status == "CANCELLED" {
                    stats.cancelled_skipped += 1;
                    stats.skipped += 1;
                    continue;
                }
                if key.is_empty()
                    || title.is_empty()
                    || title.len() > 2000
                    || !seen.insert(key.clone())
                {
                    stats.skipped += 1;
                    continue;
                }

                let due_prop = fields.get("DUE");
                let start_prop = fields.get("DTSTART");
                let tz_conv_before = stats.tz_converted;
                let due_parsed = due_prop.and_then(|p| {
                    parse_ical_datetime(
                        &p.value,
                        p.value_param.as_deref(),
                        p.tzid_param.as_deref(),
                        &vtz,
                        &to_target_local,
                        &mut stats,
                    )
                });
                let start_parsed = start_prop.and_then(|p| {
                    parse_ical_datetime(
                        &p.value,
                        p.value_param.as_deref(),
                        p.tzid_param.as_deref(),
                        &vtz,
                        &to_target_local,
                        &mut stats,
                    )
                });
                if due_prop.is_some() && due_parsed.is_none()
                    || start_prop.is_some() && start_parsed.is_none()
                {
                    stats.skipped += 1;
                    continue;
                }
                if let (Some((dd, _)), Some((sd, _))) = (&due_parsed, &start_parsed) {
                    if dd != sd {
                        stats.dtstart_collapsed += 1;
                    }
                }
                let chosen = due_parsed.or(start_parsed);

                let rrule_raw = get("RRULE");
                let (recurrence, anchor_override) = if rrule_raw.is_empty() {
                    (None, None)
                } else {
                    match parse_rrule(rrule_raw, &vtz, &to_target_local) {
                        Some((r, ao)) if chosen.is_some() => (Some(r), ao),
                        Some(_) => {
                            stats.recurring_no_date += 1;
                            stats.skipped += 1;
                            continue;
                        }
                        None => {
                            stats.unsupported_rrule += 1;
                            stats.skipped += 1;
                            continue;
                        }
                    }
                };

                let prio = match get("PRIORITY").parse::<u8>().unwrap_or(0) {
                    1..=3 => 1,
                    4..=5 => 2,
                    6..=8 => 3,
                    _ => 4,
                };
                alarms.sort_unstable();
                let mut item = json!({
                    "id": uid(),
                    "icsUid": key,
                    "title": title,
                    "description": get("DESCRIPTION"),
                    "url": get("URL"),
                    "tags": get("CATEGORIES"),
                    "priority": prio,
                    "done": status == "COMPLETED",
                    "daily": recurrence.is_some(),
                    "day": chosen.as_ref().map(|(d, _)| d.to_string()).unwrap_or_default(),
                    "time": chosen.as_ref().map(|(_, t)| t.clone()).unwrap_or_default(),
                    "offset": alarms.first().map(u32::to_string).unwrap_or_default(),
                });
                // Omit `zone` when converted to local wall time to avoid double-shifting reminders.
                if let Some(tz) = due_prop
                    .or(start_prop)
                    .and_then(|p| p.tzid_param.as_deref())
                    .map(str::trim)
                    .filter(|z| {
                        !z.is_empty()
                            && z.len() <= 64
                            && z.bytes().all(|b| {
                                b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'+' | b'-')
                            })
                    })
                {
                    if stats.tz_converted == tz_conv_before {
                        item["zone"] = json!(tz);
                    }
                }
                if status == "COMPLETED" {
                    let comp_raw = get("COMPLETED");
                    if !comp_raw.is_empty() {
                        if let Some((cd, ct, _)) = parse_naive_datetime_value(comp_raw) {
                            let (h, m, sec) = ct.unwrap_or((0, 0, 0));
                            if let Some(ndt) = cd.and_hms_opt(h, m, sec) {
                                let utc_dt = DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc);
                                item["completedAt"] = json!(utc_dt.to_rfc3339());
                            }
                        }
                    }
                }
                if !alarms.is_empty() {
                    item["reminders"] = json!(alarms);
                }
                if let Some(rec) = recurrence {
                    item["repeat"] = rec["freq"].clone();
                    item["recurrence"] = rec;
                    if let Some(ao) = anchor_override {
                        item["anchorDay"] = json!(ao);
                    } else if let Some((d, _)) = &chosen {
                        use chrono::Datelike;
                        item["anchorDay"] = json!(d.day());
                    }
                }
                if item.to_string().len() > 60_000 {
                    stats.skipped += 1;
                    continue;
                }
                raw_items.push((item, parent_uid.clone()));
                if raw_items.len() > MAX_TASKS_PER_COLLECTION {
                    return Err("HINA-DESK06 ICS max 50000 tasks per list".into());
                }
            }
            _ if inside && alarm => {
                if let Some((key_raw, value)) = trimmed.split_once(':') {
                    let k = key_raw.split(';').next().unwrap_or("").to_ascii_uppercase();
                    if k == "ACTION" {
                        alarm_action = value.trim().to_owned();
                    } else if k == "TRIGGER" {
                        alarm_trigger = Some((value.to_owned(), parse_param(key_raw, "VALUE")));
                    }
                }
            }
            _ if inside && !alarm => {
                if let Some((key_raw, value)) = trimmed.split_once(':') {
                    let k = key_raw.split(';').next().unwrap_or("").to_ascii_uppercase();
                    if k == "RELATED-TO" {
                        let rel = parse_param(key_raw, "RELTYPE")
                            .unwrap_or_else(|| "PARENT".into())
                            .to_ascii_uppercase();
                        if rel == "PARENT" && parent_uid.is_none() {
                            let pu = unescape_ical(value.trim());
                            if !pu.is_empty() {
                                parent_uid = Some(pu);
                            }
                        }
                    } else if k == "CATEGORIES" {
                        let incoming = unescape_ical(value);
                        if let Some(existing) = fields.get_mut("CATEGORIES") {
                            let mut merged: Vec<String> = existing
                                .value
                                .split(',')
                                .chain(incoming.split(','))
                                .map(|s| s.trim().to_owned())
                                .filter(|s| !s.is_empty())
                                .collect();
                            let mut seen_cat = HashSet::new();
                            merged.retain(|c| seen_cat.insert(c.to_ascii_lowercase()));
                            existing.value = merged.join(",");
                        } else {
                            fields.insert(
                                k,
                                PropVal {
                                    value: incoming,
                                    value_param: parse_param(key_raw, "VALUE"),
                                    tzid_param: parse_param(key_raw, "TZID"),
                                },
                            );
                        }
                    } else {
                        fields.insert(
                            k,
                            PropVal {
                                value: unescape_ical(value),
                                value_param: parse_param(key_raw, "VALUE"),
                                tzid_param: parse_param(key_raw, "TZID"),
                            },
                        );
                    }
                }
            }
            _ => (),
        }
    }

    Ok((raw_items, stats.skipped, stats.warnings()))
}

pub fn parse(s: &str) -> Result<V, String> {
    parse_with_converter(s, |utc| utc.with_timezone(&Local).naive_local())
}

pub fn include(state: &mut V, preview: &V) {
    let mut uid_to_id: HashMap<String, String> = rows(state, "tasks")
        .iter()
        .filter_map(|t| {
            let u = txt(t, "icsUid");
            if u.is_empty() {
                None
            } else {
                Some((u.to_owned(), txt(t, "id").to_owned()))
            }
        })
        .collect();
    let mut id_remap: HashMap<String, String> = HashMap::new();
    let mut id_to_proj: HashMap<String, String> = rows(state, "tasks")
        .iter()
        .map(|t| (txt(t, "id").to_owned(), txt(t, "project").to_owned()))
        .collect();
    let mut tasks = Vec::new();
    for item in rows(preview, "tasks") {
        let orig_id = txt(item, "id").to_owned();
        let ics_uid = txt(item, "icsUid");
        if !ics_uid.is_empty() {
            if let Some(existing_id) = uid_to_id.get(ics_uid) {
                id_remap.insert(orig_id, existing_id.clone());
                continue;
            }
            uid_to_id.insert(ics_uid.to_owned(), orig_id.clone());
        }
        let mut b = item.clone();
        let raw_par = txt(&b, "parent").to_owned();
        let eff_par = id_remap.get(&raw_par).cloned().unwrap_or(raw_par);
        let target_proj = if !eff_par.is_empty() {
            if let Some(pp) = id_to_proj.get(&eff_par) {
                b["parent"] = json!(eff_par);
                pp.clone()
            } else {
                if let Some(o) = b.as_object_mut() {
                    o.remove("parent");
                }
                bound(
                    state,
                    if txt(item, "day").is_empty() {
                        "inbox"
                    } else {
                        "date"
                    },
                )
            }
        } else {
            bound(
                state,
                if txt(item, "day").is_empty() {
                    "inbox"
                } else {
                    "date"
                },
            )
        };
        b["project"] = json!(target_proj);
        id_to_proj.insert(orig_id, target_proj);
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

    fn to_msk(utc: DateTime<Utc>) -> NaiveDateTime {
        utc.with_timezone(&FixedOffset::east_opt(3 * 3600).unwrap())
            .naive_local()
    }

    #[test]
    fn imports_time_priority_tags_rrule_and_alarms() {
        let ics = "BEGIN:VTODO\r\nUID:u1\r\nSUMMARY:Review\\, docs\\\\v2\r\nDUE:20261222T143000\r\nPRIORITY:1\r\nCATEGORIES:work,hina\r\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT30M\r\nEND:VALARM\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-P1D\r\nEND:VALARM\r\nEND:VTODO";
        let p = parse_with_converter(ics, to_msk).unwrap();
        let t = &p["tasks"][0];
        assert_eq!(t["title"], "Review, docs\\v2");
        assert_eq!(t["day"], "2026-12-22");
        assert_eq!(t["time"], "14:30");
        assert_eq!(t["priority"], 1);
        assert_eq!(t["tags"], "work,hina");
        assert_eq!(t["offset"], "30");
        assert_eq!(t["reminders"], json!([30, 1440]));
        assert_eq!(t["recurrence"]["freq"], "weekly");
        assert_eq!(t["recurrence"]["interval"], 2);
    }

    #[test]
    fn converts_utc_and_vtimezone_to_local_and_shifts_day() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VTIMEZONE\r\nTZID:Custom/West2\r\nBEGIN:STANDARD\r\nTZOFFSETTO:-0200\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\nBEGIN:VTODO\r\nUID:utc1\r\nSUMMARY:Late UTC\r\nDUE:20261225T223000Z\r\nEND:VTODO\r\nBEGIN:VTODO\r\nUID:tz1\r\nSUMMARY:West zone\r\nDUE;TZID=Custom/West2:20261225T100000\r\nEND:VTODO\r\nBEGIN:VTODO\r\nUID:date1\r\nSUMMARY:All day\r\nDUE;VALUE=DATE:20261225\r\nEND:VTODO\r\nEND:VCALENDAR";
        let p = parse_with_converter(ics, to_msk).unwrap();
        let tasks = rows(&p, "tasks");
        assert_eq!(tasks[0]["day"], "2026-12-26");
        assert_eq!(tasks[0]["time"], "01:30");
        assert_eq!(tasks[1]["day"], "2026-12-25");
        assert_eq!(tasks[1]["time"], "15:00");
        assert_eq!(tasks[2]["day"], "2026-12-25");
        assert_eq!(tasks[2]["time"], "");
    }

    #[test]
    fn links_related_to_subtasks_and_monthly_last_day() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:child1\r\nSUMMARY:Sub A\r\nDESCRIPTION:Full note\r\nDUE;VALUE=DATE:20261220\r\nPRIORITY:1\r\nSTATUS:COMPLETED\r\nRELATED-TO:root1\r\nEND:VTODO\r\nBEGIN:VTODO\r\nUID:root1\r\nSUMMARY:Parent\r\nDTSTART;VALUE=DATE:20261201\r\nDUE;VALUE=DATE:20261231\r\nRRULE:FREQ=MONTHLY;BYMONTHDAY=-1\r\nEND:VTODO\r\nBEGIN:VTODO\r\nUID:cancel1\r\nSUMMARY:Drop me\r\nSTATUS:CANCELLED\r\nEND:VTODO\r\nEND:VCALENDAR";
        let p = parse_with_converter(ics, to_msk).unwrap();
        let tasks = rows(&p, "tasks");
        assert_eq!(tasks.len(), 2);
        let root = &tasks[0];
        let child = &tasks[1];
        assert_eq!(root["title"], "Parent");
        assert_eq!(root["recurrence"]["monthlyMode"], "last_day");
        assert_eq!(child["title"], "Sub A");
        assert_eq!(child["parent"], root["id"]);
        assert_eq!(child["description"], "Full note");
        assert_eq!(child["day"], "2026-12-20");
        assert_eq!(child["priority"], 1);
        assert_eq!(child["done"], true);
        assert_eq!(p["skipped"], 1);
        let warns = p["warnings"].as_array().unwrap();
        assert!(
            warns
                .iter()
                .any(|w| w.as_str().unwrap().contains("DTSTART"))
        );
        assert!(
            warns
                .iter()
                .any(|w| w.as_str().unwrap().contains("cancelled"))
        );
    }

    #[test]
    fn warns_and_skips_recurring_without_date_and_unsupported_rrule() {
        let ics = "BEGIN:VTODO\r\nUID:nodate\r\nSUMMARY:Bad repeat\r\nRRULE:FREQ=DAILY\r\nEND:VTODO\r\nBEGIN:VTODO\r\nUID:hourly\r\nSUMMARY:Hourly\r\nDUE:20261225T100000\r\nRRULE:FREQ=HOURLY\r\nEND:VTODO";
        let p = parse_with_converter(ics, to_msk).unwrap();
        assert_eq!(rows(&p, "tasks").len(), 0);
        assert_eq!(p["skipped"], 2);
        assert!(p["warnings"].as_array().unwrap().len() >= 2);
    }

    #[test]
    fn parses_multi_monthly_and_yearly_ordinal_rules() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:m1\r\nSUMMARY:Twice monthly\r\nDUE;VALUE=DATE:20261201\r\nRRULE:FREQ=MONTHLY;BYMONTHDAY=1,15\r\nEND:VTODO\r\nBEGIN:VTODO\r\nUID:m2\r\nSUMMARY:Two Fridays\r\nDUE;VALUE=DATE:20261204\r\nRRULE:FREQ=MONTHLY;BYDAY=1FR,3FR\r\nEND:VTODO\r\nBEGIN:VTODO\r\nUID:y1\r\nSUMMARY:Last Mon May\r\nDUE;VALUE=DATE:20260525\r\nRRULE:FREQ=YEARLY;BYMONTH=5;BYDAY=-1MO\r\nEND:VTODO\r\nBEGIN:VTODO\r\nUID:y2\r\nSUMMARY:Jan and Jul 1\r\nDUE;VALUE=DATE:20260101\r\nRRULE:FREQ=YEARLY;BYMONTH=1,7;BYMONTHDAY=1\r\nEND:VTODO\r\nEND:VCALENDAR";
        let p = parse_with_converter(ics, to_msk).unwrap();
        let tasks = rows(&p, "tasks");
        assert_eq!(tasks.len(), 4);
        assert_eq!(tasks[0]["recurrence"]["monthlyDays"], json!([1, 15]));
        assert_eq!(
            tasks[1]["recurrence"]["monthlyWeekdays"],
            json!([{"nth": 1, "weekday": "FR"}, {"nth": 3, "weekday": "FR"}])
        );
        assert_eq!(tasks[2]["recurrence"]["byMonth"], json!([5]));
        assert_eq!(
            tasks[2]["recurrence"]["monthlyWeekdays"],
            json!([{"nth": -1, "weekday": "MO"}])
        );
        assert_eq!(tasks[3]["recurrence"]["byMonth"], json!([1, 7]));
        assert_eq!(tasks[3]["recurrence"]["monthlyDays"], json!([1]));
    }

    #[test]
    fn links_subtasks_across_different_caldav_lists() {
        let g1 = (
            "Work".into(),
            "#112233".into(),
            vec![(
                json!({"id": "p1", "icsUid": "parent-1", "title": "Release"}),
                None,
            )],
            0,
        );
        let g2 = (
            "Home".into(),
            "#445566".into(),
            vec![(
                json!({"id": "c1", "icsUid": "child-1", "title": "Checklist", "done": true}),
                Some("parent-1".into()),
            )],
            0,
        );
        let (lists, all_tasks, total_subs, total_done, _) = resolve_subtasks_grouped(vec![g1, g2]);
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0]["name"], "Work");
        assert_eq!(all_tasks.len(), 2);
        assert_eq!(total_subs, 1);
        assert_eq!(total_done, 1);
        assert_eq!(all_tasks[0]["id"], "p1");
        assert_eq!(all_tasks[1]["id"], "c1");
        assert_eq!(all_tasks[1]["parent"], "p1");
    }

    #[test]
    fn merges_multiple_categories_preserves_zone_and_completed_at() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:z1\r\nSUMMARY:Done item\r\nCATEGORIES:alpha,beta\r\nCATEGORIES:beta,gamma\r\nDUE;TZID=Europe/Moscow:20261225T120000\r\nSTATUS:COMPLETED\r\nCOMPLETED:20261225T093000Z\r\nEND:VTODO\r\nEND:VCALENDAR";
        let p = parse_with_converter(ics, to_msk).unwrap();
        let t = &rows(&p, "tasks")[0];
        assert_eq!(t["tags"], "alpha,beta,gamma");
        assert_eq!(t["zone"], "Europe/Moscow");
        assert_eq!(t["completedAt"], "2026-12-25T09:30:00+00:00");
    }
}

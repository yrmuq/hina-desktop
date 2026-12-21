use chrono::{Datelike, Days, Months, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurrenceRule {
    #[serde(default = "default_mode")]
    pub mode: String,
    pub freq: String,
    #[serde(default = "default_interval")]
    pub interval: u32,
    #[serde(default)]
    pub by_weekday: Vec<String>,
    #[serde(default)]
    pub monthly_mode: Option<String>,
    #[serde(default)]
    pub nth: Option<i8>,
    #[serde(default)]
    pub weekday: Option<String>,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub max_count: Option<u32>,
    #[serde(default)]
    pub completed_count: u32,
}

fn default_mode() -> String {
    "scheduled".into()
}
fn default_interval() -> u32 {
    1
}

pub fn parse_weekday(code: &str) -> Option<Weekday> {
    match code {
        "MO" => Some(Weekday::Mon),
        "TU" => Some(Weekday::Tue),
        "WE" => Some(Weekday::Wed),
        "TH" => Some(Weekday::Thu),
        "FR" => Some(Weekday::Fri),
        "SA" => Some(Weekday::Sat),
        "SU" => Some(Weekday::Sun),
        _ => None,
    }
}

pub fn extract_rule(task: &Value) -> Option<RecurrenceRule> {
    if let Some(obj) = task.get("recurrence").filter(|v| v.is_object()) {
        return serde_json::from_value(obj.clone()).ok();
    }
    if task["daily"] == true {
        let freq = match task["repeat"].as_str() {
            Some("weekly") => "weekly",
            Some("monthly") => "monthly",
            Some("yearly") => "yearly",
            _ => "daily",
        };
        return Some(RecurrenceRule {
            mode: "scheduled".into(),
            freq: freq.into(),
            interval: 1,
            by_weekday: vec![],
            monthly_mode: None,
            nth: None,
            weekday: None,
            end_date: None,
            max_count: None,
            completed_count: task["completedCount"].as_u64().unwrap_or(0) as u32,
        });
    }
    None
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
    let next = first.checked_add_months(Months::new(1)).unwrap();
    (next - first).num_days() as u32
}

fn nth_weekday_of_month(year: i32, month: u32, weekday: Weekday, nth: i8) -> Option<NaiveDate> {
    let total = days_in_month(year, month);
    if nth > 0 {
        let first = NaiveDate::from_ymd_opt(year, month, 1)?;
        let first_wd = first.weekday().num_days_from_monday() as i32;
        let target_wd = weekday.num_days_from_monday() as i32;
        let delta = (target_wd - first_wd).rem_euclid(7) as u32;
        let day = 1 + delta + ((nth as u32 - 1) * 7);
        if day <= total {
            NaiveDate::from_ymd_opt(year, month, day)
        } else {
            None
        }
    } else {
        let last = NaiveDate::from_ymd_opt(year, month, total)?;
        let last_wd = last.weekday().num_days_from_monday() as i32;
        let target_wd = weekday.num_days_from_monday() as i32;
        let back = (last_wd - target_wd).rem_euclid(7) as u32;
        NaiveDate::from_ymd_opt(year, month, total - back)
    }
}

fn add_month_rule(
    base: NaiveDate,
    months: u32,
    anchor: u32,
    rule: &RecurrenceRule,
) -> Option<NaiveDate> {
    let month = base.with_day(1)?.checked_add_months(Months::new(months))?;
    match rule.monthly_mode.as_deref() {
        Some("last_day") => month.with_day(days_in_month(month.year(), month.month())),
        Some("nth_weekday") => {
            let wd = parse_weekday(rule.weekday.as_deref()?)?;
            nth_weekday_of_month(month.year(), month.month(), wd, rule.nth?)
        }
        _ => {
            let last = days_in_month(month.year(), month.month());
            month.with_day(anchor.min(last))
        }
    }
}

fn step_scheduled(current: NaiveDate, anchor: u32, rule: &RecurrenceRule) -> Option<NaiveDate> {
    let interval = rule.interval.max(1);
    match rule.freq.as_str() {
        "daily" => current.checked_add_days(Days::new(interval as u64)),
        "weekly" => {
            if rule.by_weekday.is_empty() {
                return current.checked_add_days(Days::new(interval as u64 * 7));
            }
            let mut wanted: Vec<u32> = rule
                .by_weekday
                .iter()
                .filter_map(|w| parse_weekday(w).map(|d| d.num_days_from_monday()))
                .collect();
            wanted.sort_unstable();
            wanted.dedup();
            if wanted.is_empty() {
                return current.checked_add_days(Days::new(interval as u64 * 7));
            }
            let cur_wd = current.weekday().num_days_from_monday();
            if let Some(&next_wd) = wanted.iter().find(|&&wd| wd > cur_wd) {
                return current.checked_add_days(Days::new((next_wd - cur_wd) as u64));
            }
            let monday = current.checked_sub_days(Days::new(cur_wd as u64))?;
            let next_monday = monday.checked_add_days(Days::new(interval as u64 * 7))?;
            next_monday.checked_add_days(Days::new(wanted[0] as u64))
        }
        "monthly" => add_month_rule(current, interval, anchor, rule),
        "yearly" => {
            let months = interval.checked_mul(12)?;
            let target = current
                .with_day(1)?
                .checked_add_months(Months::new(months))?;
            let last = days_in_month(target.year(), target.month());
            target.with_day(anchor.min(last))
        }
        _ => None,
    }
}

pub fn missed(task: &Value, today: NaiveDate) -> Option<u32> {
    let rule = extract_rule(task)?;
    let start = task["day"].as_str()?.parse::<NaiveDate>().ok()?;
    if today <= start {
        return Some(0);
    }
    if rule.mode == "after_completion" {
        return Some(1);
    }
    let anchor = task["anchorDay"]
        .as_u64()
        .unwrap_or(start.day() as u64)
        .clamp(1, 31) as u32;
    let end_limit = rule
        .end_date
        .as_deref()
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
    if rule.freq == "daily" {
        let step = rule.interval.max(1) as i64;
        let effective_end = end_limit
            .map(|e| e.min(today.pred_opt().unwrap_or(today)))
            .unwrap_or_else(|| today.pred_opt().unwrap_or(today));
        if effective_end < start {
            return Some(0);
        }
        return Some(((effective_end - start).num_days() / step + 1) as u32);
    }
    if rule.freq == "weekly" && rule.by_weekday.is_empty() {
        let step = rule.interval.max(1) as i64 * 7;
        let effective_end = end_limit
            .map(|e| e.min(today.pred_opt().unwrap_or(today)))
            .unwrap_or_else(|| today.pred_opt().unwrap_or(today));
        if effective_end < start {
            return Some(0);
        }
        return Some(((effective_end - start).num_days() / step + 1) as u32);
    }
    let mut cur = start;
    let mut count = 0u32;
    while cur < today {
        if let Some(end) = end_limit {
            if cur > end {
                break;
            }
        }
        count = count.saturating_add(1);
        if count >= 10_000 {
            break;
        }
        let Some(next_date) = step_scheduled(cur, anchor, &rule) else {
            break;
        };
        if next_date <= cur {
            break;
        }
        cur = next_date;
    }
    Some(count)
}

pub fn next_after_completion(task: &Value, today: NaiveDate) -> Option<NaiveDate> {
    let rule = extract_rule(task)?;
    let start = task["day"].as_str()?.parse::<NaiveDate>().ok()?;
    let anchor = task["anchorDay"]
        .as_u64()
        .unwrap_or(start.day() as u64)
        .clamp(1, 31) as u32;
    let new_completed = rule.completed_count.saturating_add(1);
    if let Some(max) = rule.max_count {
        if new_completed >= max {
            return None;
        }
    }
    let candidate = if rule.mode == "after_completion" {
        step_scheduled(today, today.day(), &rule)?
    } else {
        let cutoff = today.max(start);
        if rule.freq == "daily" {
            let step = rule.interval.max(1) as i64;
            let k = ((cutoff - start).num_days() / step + 1).max(1);
            start.checked_add_days(Days::new((k * step) as u64))?
        } else if rule.freq == "weekly" && rule.by_weekday.is_empty() {
            let step = rule.interval.max(1) as i64 * 7;
            let k = ((cutoff - start).num_days() / step + 1).max(1);
            start.checked_add_days(Days::new((k * step) as u64))?
        } else {
            let mut cur = start;
            let mut guard = 0u32;
            while cur <= cutoff {
                guard += 1;
                if guard > 20_000 {
                    return None;
                }
                cur = step_scheduled(cur, anchor, &rule)?;
            }
            cur
        }
    };
    if let Some(end) = rule
        .end_date
        .as_deref()
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
    {
        if candidate > end {
            return None;
        }
    }
    Some(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_golden_fixtures() {
        let raw = include_str!("../docs/examples.json");
        let doc: Value = serde_json::from_str(raw).unwrap();
        for case in doc["recurrence"].as_array().unwrap() {
            let today: NaiveDate = case["today"].as_str().unwrap().parse().unwrap();
            let exp_missed = case["missed"].as_u64().unwrap() as u32;
            let exp_next = case["next"].as_str().map(str::to_owned);
            assert_eq!(missed(&case["task"], today), Some(exp_missed));
            assert_eq!(
                next_after_completion(&case["task"], today).map(|d| d.to_string()),
                exp_next
            );
        }
    }
}

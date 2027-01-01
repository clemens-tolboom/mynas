//! Present a schedule snapshot without reordering the actual transfer plan.
use jiff::{Timestamp, Zoned};
use mynas_core::schedule::Due;
use mynas_core::summary::{Row, Selection, elapsed, sessions};
use std::collections::HashMap;

fn due_since(due: &Due, now: &Zoned) -> String {
    let Some(at) = due.due_at.and_then(|t| Timestamp::try_from(t).ok()) else {
        return "—".into();
    };
    let local = at.to_zoned(now.time_zone().clone());
    let format = if local.date() == now.date() {
        "%H:%M"
    } else {
        "%Y-%m-%d %H:%M"
    };
    local.strftime(format).to_string()
}

fn ago(seconds: i64) -> String {
    if seconds < 0 {
        return "—".into();
    }
    let minutes = seconds / 60;
    let days = minutes / 1440;
    let time = format!("{}:{:02} hours ago", minutes / 60 % 24, minutes % 60);
    match days {
        0 => time,
        1 => format!("1 day, {time}"),
        _ => format!("{days} days, {time}"),
    }
}

fn last_run(row: Option<&Row>, now: &Zoned) -> (String, String) {
    let Some(row) = row else {
        return ("—".into(), "—".into());
    };
    let Some(stop) = &row.stop else {
        return ("Incomplete".into(), "—".into());
    };
    let duration = match elapsed(&row.start, stop) {
        ..0 => "—".into(),
        0..60 => "<1 min".into(),
        seconds => format!("{} min", seconds / 60),
    };
    let mut when = ago(elapsed(stop, now));
    if row.failed {
        when.push_str(" (failed)");
    }
    (when, duration)
}

fn latest() -> HashMap<String, Row> {
    let history = mynas_core::plan::log_path()
        .map_err(Into::into)
        .and_then(|path| sessions(&path, Selection::All));
    match history {
        Ok(history) => history
            .into_iter()
            .flat_map(|session| session.rows)
            .map(|row| (row.name.clone(), row))
            .collect(),
        Err(e) => {
            eprintln!("Cannot read backup history: {e}");
            HashMap::new()
        }
    }
}

pub(super) fn print(plan: &[Due], now: &Zoned) {
    let mut due: Vec<_> = plan.iter().filter(|d| d.ready()).collect();
    if !due.is_empty() {
        due.sort_by_key(|d| (d.due_at.is_none(), d.due_at));
        let history = latest();
        let mut rows = vec![[
            "Source".into(),
            "Due since".into(),
            "Last run".into(),
            "Last run took".into(),
            "Interval".into(),
        ]];
        println!("\nBackups due · {}\n", now.strftime("%H:%M"));
        for d in due {
            let (last, took) = last_run(history.get(&d.id), now);
            rows.push([
                d.id.clone(),
                due_since(d, now),
                last,
                took,
                format!("{}h", d.hours),
            ]);
        }
        let width = |i: usize| rows.iter().map(|r| r[i].chars().count()).max().unwrap_or(0);
        let (a, b, c, d) = (width(0), width(1), width(2), width(3));
        for [source, since, last, took, interval] in rows {
            println!("{source:<a$}  {since:<b$}  {last:<c$}  {took:>d$}  {interval}");
        }
        println!();
    }
    for source in plan.iter().filter(|d| !d.ready()) {
        println!(
            "[SKIP] {} due in {} min",
            source.id,
            source.remaining.as_secs().div_ceil(60).max(1)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn digital_age_and_duration() {
        let now: Zoned = "2027-01-02T14:30:00Z[UTC]".parse().unwrap();
        let row = Row {
            name: "cloud/drive".into(),
            start: "2027-01-01T11:47:00Z[UTC]".parse().unwrap(),
            stop: Some("2027-01-01T12:00:00Z[UTC]".parse().unwrap()),
            failed: false,
        };
        assert_eq!(
            last_run(Some(&row), &now),
            ("1 day, 2:30 hours ago".into(), "13 min".into())
        );
        assert_eq!(ago(75 * 60), "1:15 hours ago");
        assert_eq!(ago(49 * 3600), "2 days, 1:00 hours ago");
    }
}

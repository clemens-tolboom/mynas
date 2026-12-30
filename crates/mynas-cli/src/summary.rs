use jiff::Zoned;
use mynas_core::summary::{Selection, Session, elapsed, sessions};
use serde_json::Value;
use std::path::Path;

fn timing(start: &Zoned, stop: Option<&Zoned>) -> String {
    let first = start.strftime("%H:%M:%S");
    let Some(stop) = stop else {
        return format!("{first}  --:--:--  --:--:--");
    };
    let secs = elapsed(start, stop);
    format!(
        "{first}  {}  {:02}:{:02}:{:02}",
        stop.strftime("%H:%M:%S"),
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

pub fn render(session: &Session, brief: bool) -> String {
    let failed = session.rows.iter().filter(|row| row.failed).count();
    let ok = session
        .rows
        .iter()
        .filter(|row| row.stop.is_some() && !row.failed)
        .count();
    let mut counts = format!("{ok} succeeded, {failed} failed");
    if session.stop.is_none() || ok + failed != session.rows.len() {
        counts.push_str(", session incomplete");
    }
    let total = timing(&session.start, session.stop.as_ref());
    let note = if session.inferred {
        " (estimated grouping)"
    } else {
        ""
    };
    if brief {
        return format!("{:<23}  {total}  {counts}{note}", session.id);
    }
    let width = session
        .rows
        .iter()
        .map(|r| r.name.len())
        .max()
        .unwrap_or(0)
        .max(6);
    let mut lines = vec![
        format!(
            "Backup summary — {}  {}{note}",
            session.start.date(),
            session.id
        ),
        String::new(),
        format!("{:<width$}  Start     Stop      Duration  Status", "Source"),
    ];
    for row in &session.rows {
        let status = row.status();
        lines.push(format!(
            "{:<width$}  {}  {status}",
            row.name,
            timing(&row.start, row.stop.as_ref())
        ));
    }
    lines.push(String::new());
    lines.push(format!("{:<width$}  {total}", "Total"));
    lines.push(counts);
    lines.join("\n")
}

pub fn summarize(
    path: &Path,
    mode: Selection,
    json: bool,
) -> Result<String, Box<dyn std::error::Error>> {
    let single = matches!(mode, Selection::Last | Selection::Session(_));
    let brief = matches!(mode, Selection::List);
    let sessions = sessions(path, mode)?;
    if json {
        let mut items = sessions.iter().map(Session::json);
        let value = if single {
            items.next().unwrap_or(Value::Null)
        } else {
            Value::Array(items.collect())
        };
        return Ok(value.to_string());
    }
    if sessions.is_empty() {
        return Ok("No backup sessions found.".into());
    }
    let mut lines = Vec::new();
    if brief {
        lines.push(format!(
            "{:<23}  Start     Stop      Duration  Result",
            "Session"
        ));
    }
    lines.extend(sessions.iter().map(|s| render(s, brief)));
    Ok(lines.join(if brief { "\n" } else { "\n\n" }))
}

//! Backup timing tables and read-only history. No rclone session is required.
use crate::config::valid_id;
use jiff::{Zoned, civil::Date};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::Path;

pub(crate) const STAMP: &str = "%Y-%m-%dT%H:%M:%S%:z";

#[derive(Debug)]
pub enum Selection {
    Last,
    List,
    All,
    Date(String),
    Session(String),
}

pub struct Row {
    pub name: String,
    pub start: Zoned,
    pub stop: Option<Zoned>,
    pub failed: bool,
}

impl Row {
    pub fn status(&self) -> &'static str {
        if self.stop.is_none() {
            "INCOMPLETE"
        } else if self.failed {
            "FAILED"
        } else {
            "OK"
        }
    }
}

fn json_timing(start: &Zoned, stop: Option<&Zoned>) -> Value {
    json!({
        "start": start.strftime(STAMP).to_string(),
        "stop": stop.map(|t| t.strftime(STAMP).to_string()),
        "duration_seconds": stop.map(|t| elapsed(start, t)),
    })
}

pub struct Session {
    pub id: String,
    pub start: Zoned,
    pub stop: Option<Zoned>,
    pub rows: Vec<Row>,
    pub inferred: bool,
}

pub fn elapsed(start: &Zoned, stop: &Zoned) -> i64 {
    stop.timestamp().as_second() - start.timestamp().as_second()
}

impl Session {
    fn new(id: String, start: Zoned, inferred: bool) -> Self {
        Self {
            id,
            start,
            stop: None,
            rows: Vec::new(),
            inferred,
        }
    }

    #[cfg(feature = "librclone")]
    pub(crate) fn begin() -> Self {
        let start = Zoned::now();
        let id = format!("{}-{}", start.strftime("%Y%m%d-%H%M%S"), std::process::id());
        Self::new(id, start, false)
    }

    pub(crate) fn start_source(&mut self, name: &str, at: &Zoned) {
        self.rows.push(Row {
            name: name.into(),
            start: at.clone(),
            stop: None,
            failed: false,
        });
    }

    pub(crate) fn finish_source(&mut self, name: &str, at: &Zoned, failed: bool) {
        if let Some(row) = self.rows.last_mut()
            && row.name == name
            && row.stop.is_none()
        {
            row.stop = Some(at.clone());
            row.failed = failed;
        }
    }

    pub fn json(&self) -> Value {
        let mut session = json_timing(&self.start, self.stop.as_ref());
        session["id"] = json!(self.id);
        session["inferred"] = json!(self.inferred);
        session["sources"] = Value::Array(
            self.rows
                .iter()
                .map(|row| {
                    let mut source = json_timing(&row.start, row.stop.as_ref());
                    source["source"] = json!(row.name);
                    source["status"] = json!(row.status());
                    source
                })
                .collect(),
        );
        session
    }
}

fn history(reader: &mut impl BufRead) -> io::Result<Vec<Session>> {
    let mut sessions: Vec<Session> = Vec::new();
    let mut active = HashMap::<String, usize>::new();
    let mut legacy: Option<usize> = None;
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        // Match only the project's timestamped events, ignoring arbitrary rclone output.
        let Some(rest) = line.get(25..) else { continue };
        if !rest.starts_with(b" session ") && !rest.starts_with(b" backup sync ") {
            continue;
        }
        let Ok(at) = Zoned::strptime(STAMP, &line[..25]) else {
            continue;
        };
        let text = String::from_utf8_lossy(rest);
        let mut message = text.trim();
        let mut index = None;
        if let Some(tagged) = message.strip_prefix("session ") {
            legacy = None;
            let Some((id, event)) = tagged.split_once(' ') else {
                continue;
            };
            if id.is_empty()
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            {
                continue;
            }
            if event == "begin" {
                active.insert(id.into(), sessions.len());
                sessions.push(Session::new(id.into(), at, false));
                continue;
            }
            let Some(&i) = active.get(id) else { continue };
            if event == "end" {
                sessions[i].stop = Some(at);
                active.remove(id);
                continue;
            }
            index = Some(i);
            message = event;
        }
        let Some((action, tail)) = message.split_once(" for ") else {
            continue;
        };
        let (start, failed) = match action {
            "backup sync started" => (true, false),
            "backup sync finished (exit=0)" => (false, false),
            "backup sync failed" => (false, true),
            _ => continue,
        };
        let name = tail.split([' ', ':']).next().unwrap_or_default();
        if !valid_id(name) {
            continue;
        }
        let session = if let Some(i) = index {
            &mut sessions[i]
        } else {
            // Old logs lack session IDs. Join adjacent distinct sources only.
            if start
                && !legacy.is_some_and(|i| {
                    let s = &sessions[i];
                    s.stop
                        .as_ref()
                        .is_some_and(|t| (0..=1).contains(&elapsed(t, &at)))
                        && !s.rows.iter().any(|r| r.name == name)
                })
            {
                legacy = Some(sessions.len());
                let id = format!("{}-{}", at.strftime("%Y%m%d-%H%M%S"), sessions.len() + 1);
                sessions.push(Session::new(id, at.clone(), true));
            }
            let Some(i) = legacy else { continue };
            let s = &mut sessions[i];
            if !start && !s.rows.last().is_some_and(|r| r.name == name) {
                continue;
            }
            s.stop = (!start).then(|| at.clone());
            s
        };
        if start {
            session.start_source(name, &at);
        } else {
            session.finish_source(name, &at, failed);
        }
    }
    Ok(sessions)
}

// Older versions recorded the macOS notification URL instead of the event.
fn legacy_event(query: &str) -> Option<crate::event::Event<'static>> {
    use crate::event::Event::*;
    let mut fields = query.split('&');
    let name = fields.next()?;
    let field = |key| fields.clone().find_map(|s| s.strip_prefix(key));
    let count = || field("count=")?.parse().ok();
    Some(match name {
        "running" => BackupStarted(count()?),
        "done" | "failed" => BackupFinished {
            count: count()?,
            ok: field("ok=")?.parse().ok()?,
            seconds: field("seconds=")?.parse().ok()?,
        },
        "check" => Checked(count()?),
        "preview" => Preview(count()?),
        "preview_failed" => PreviewFailed,
        "error" => ScheduleFailed,
        "nas" => NasFailed,
        "idle" => Idle,
        "network" => NetworkBlocked,
        "busy" => Busy,
        "locked" => Locked,
        _ => return None,
    })
}

/// New events identify their session. Legacy notifications bracketed the
/// session, so retain the preceding start and the following result.
pub fn events(path: &Path, all: bool) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut reader = BufReader::with_capacity(65536, file);
    let mut line = Vec::new();
    let mut events = Vec::new();
    let mut active = None;
    let mut pending_start = None;
    let mut awaiting_result = false;
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        let Some(rest) = line.get(25..) else { continue };
        if !rest.starts_with(b" event ")
            && !rest.starts_with(b" notification ")
            && (all || !rest.starts_with(b" session "))
        {
            continue;
        }
        let Ok(text) = std::str::from_utf8(&line) else {
            continue;
        };
        if Zoned::strptime(STAMP, &line[..25]).is_err() {
            continue;
        }
        let stamp = &text[..25];
        let message = text[26..].trim_end();
        if let Some(record) = message.strip_prefix("event ") {
            if let Some((id, body)) = record.split_once(' ')
                && (all || active.as_deref() == Some(id))
            {
                events.push(format!("{stamp} {body}"));
            }
            continue;
        }
        if let Some(tag) = message.strip_prefix("session ") {
            let Some((id, action)) = tag.split_once(' ') else {
                continue;
            };
            if !matches!(action, "begin" | "end") {
                continue;
            }
            if action == "begin" {
                events.clear();
                events.extend(pending_start.take());
                active = Some(id.to_owned());
                awaiting_result = false;
            } else if active.as_deref() == Some(id) {
                active = None;
                awaiting_result = true;
            }
            continue;
        }
        let Some(query) = message
            .strip_prefix("notification hammerspoon://mynas?event=")
            .and_then(|tail| tail.split_whitespace().next())
        else {
            continue;
        };
        let Some(event) = legacy_event(query) else {
            continue;
        };
        let rendered = format!("{stamp} {event}");
        if all {
            events.push(rendered);
        } else if matches!(event, crate::event::Event::BackupStarted(_)) {
            pending_start = Some(rendered);
            awaiting_result = false;
        } else if active.is_some()
            || awaiting_result && matches!(event, crate::event::Event::BackupFinished { .. })
        {
            events.push(rendered);
            awaiting_result = false;
        }
    }
    Ok(events)
}

pub fn sessions(path: &Path, mode: Selection) -> Result<Vec<Session>, Box<dyn std::error::Error>> {
    if let Selection::Date(date) = &mode
        && (date.len() != 8
            || !date.bytes().all(|b| b.is_ascii_digit())
            || Date::strptime("%Y%m%d", date).is_err())
    {
        return Err("use --date YYYYMMDD".into());
    }
    let mut sessions = match File::open(path) {
        Ok(file) => history(&mut BufReader::with_capacity(65536, file))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.into()),
    };
    match mode {
        Selection::Last => sessions = sessions.pop().into_iter().collect(),
        Selection::Session(id) => {
            sessions.retain(|s| s.id == id);
            if sessions.is_empty() {
                return Err("unknown session ID".into());
            }
        }
        Selection::Date(date) => {
            sessions.retain(|s| s.start.strftime("%Y%m%d").to_string() == date)
        }
        _ => {}
    }
    Ok(sessions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_counts_elapsed_seconds_across_clock_changes() {
        let start = Zoned::strptime(STAMP, "2026-10-25T02:59:50+02:00").unwrap();
        let stop = Zoned::strptime(STAMP, "2026-10-25T02:00:10+01:00").unwrap();
        assert_eq!(elapsed(&start, &stop), 20);
    }
}

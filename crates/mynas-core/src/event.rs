//! Progress shared by the CLI and platform notification providers.
use std::fmt;

#[derive(Debug, Clone, Copy)]
pub enum Event<'a> {
    ScheduleStarted,
    NetworkAccepted,
    NetworkBlocked,
    NasAccessible,
    NasFailed,
    ScheduleFailed,
    Busy,
    Locked,
    Idle,
    Preview(usize),
    PreviewFailed,
    Checked(usize),
    Due(usize),
    BackupStarted(usize),
    SourceStarted(&'a str),
    SourceFinished {
        name: &'a str,
        ok: bool,
        seconds: i64,
    },
    BackupFinished {
        count: usize,
        ok: usize,
        seconds: i64,
    },
}

impl fmt::Display for Event<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Event::*;
        match self {
            ScheduleStarted => write!(f, "Schedule check started"),
            NetworkAccepted => write!(f, "Network accepted"),
            NetworkBlocked => write!(f, "Skipped: network requirement not met"),
            NasAccessible => write!(f, "NAS accessible"),
            NasFailed => write!(f, "Cannot read the NAS"),
            ScheduleFailed => write!(f, "Schedule failed"),
            Busy => write!(f, "Skipped: another transfer is running"),
            Locked => write!(f, "Skipped: another scheduler is running"),
            Idle => write!(f, "No backups due"),
            Preview(n) => write!(f, "Preview: {n} due"),
            PreviewFailed => write!(f, "Preview failed"),
            Checked(n) => write!(f, "Check completed: {n} due"),
            Due(n) => write!(f, "Backups due: {n}"),
            BackupStarted(n) => write!(f, "Backup started: {n} selected"),
            SourceStarted(name) => write!(f, "{name} started"),
            SourceFinished { name, ok, seconds } => {
                let status = if *ok { "completed" } else { "failed" };
                write!(f, "{name} {status} in {}:{:02}", seconds / 60, seconds % 60)
            }
            BackupFinished { count, ok, seconds } => {
                let status = if ok == count { "completed" } else { "failed" };
                write!(
                    f,
                    "Backup {status}: {ok}/{count} successful in {}:{:02}",
                    seconds / 60,
                    seconds % 60
                )
            }
        }
    }
}

pub type Notifier = fn(Event<'_>) -> std::io::Result<()>;

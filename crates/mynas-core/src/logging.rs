//! Shared state files and timestamped log records, also available to offline commands.
use crate::config::Config;
use crate::plan::log_path;
use crate::summary::STAMP;
use jiff::Zoned;
use std::fmt;
use std::fs::{DirBuilder, File};
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(crate) fn open_state_file(path: &Path) -> Result<File> {
    let mut dirs = DirBuilder::new();
    let mut options = File::options();
    #[cfg(unix)]
    {
        dirs.mode(0o700);
        options.mode(0o600);
    }
    dirs.recursive(true)
        .create(path.parent().ok_or("missing state directory")?)?;
    Ok(options.create(true).append(true).open(path)?)
}

pub(crate) fn write_line(file: &mut File, time: &Zoned, message: fmt::Arguments<'_>) -> Result<()> {
    let line = format!("{} {message}\n", time.strftime(STAMP));
    file.write_all(line.as_bytes())?;
    Ok(())
}

impl Config {
    pub fn with_notifier(mut self, notifier: crate::event::Notifier) -> Self {
        self.notifier = Some(notifier);
        self
    }

    fn record(&self, message: fmt::Arguments<'_>) -> Result<()> {
        if self.log_enabled {
            write_line(&mut open_state_file(&log_path()?)?, &Zoned::now(), message)?;
        }
        Ok(())
    }

    pub fn emit(&self, event: crate::event::Event<'_>) {
        self.emit_for("-", event);
    }

    pub(crate) fn emit_for(&self, session: &str, event: crate::event::Event<'_>) {
        if let Err(e) = self.record(format_args!("event {session} {event}")) {
            eprintln!("Cannot record event: {e}");
        }
        if let Some(notify) = self.notifier
            && let Err(e) = notify(event)
        {
            eprintln!("Cannot deliver notification: {e}");
            if let Err(err) = self.record(format_args!("diagnostic notification failed: {e}")) {
                eprintln!("Cannot log notification failure: {err}");
            }
        }
    }
}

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
    pub fn log_notification(&self, event: &str, status: &str) -> Result<()> {
        if self.log_enabled {
            let mut file = open_state_file(&log_path()?)?;
            write_line(
                &mut file,
                &Zoned::now(),
                format_args!("notification {event} {status}"),
            )?;
        }
        Ok(())
    }
}

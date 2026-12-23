//! Sequential source execution, post-sync retention and per-user outcome logging.
use crate::Rclone;
use crate::config::Config;
use crate::plan::log_path;
use crate::sources::Source;
use jiff::{Timestamp, tz::TimeZone};
use serde_json::json;
use std::fmt;
use std::fs::{DirBuilder, File};
use std::io::Write;
use std::os::fd::AsRawFd;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy)]
pub enum Action<'a> {
    Sync,
    List,
    Search(&'a Path),
}

impl Action<'_> {
    fn name(self) -> &'static str {
        match self {
            Self::Sync => "sync",
            Self::List => "list",
            Self::Search(_) => "search",
        }
    }
}

pub enum Outcome {
    Synced {
        origin: String,
        current: String,
        backup_dir: String,
        pruned: Vec<String>,
    },
    Versions(Vec<String>),
    Matches(Vec<String>),
}

pub struct Report {
    pub name: String,
    pub result: Result<Outcome>,
}

struct Log {
    path: PathBuf,
    file: File,
}

impl Log {
    fn open() -> Result<Self> {
        let path = log_path()?;
        let mut dirs = DirBuilder::new();
        let mut options = File::options();
        #[cfg(unix)]
        {
            dirs.mode(0o700);
            options.mode(0o600);
        }
        dirs.recursive(true)
            .create(path.parent().ok_or("missing log directory")?)?;
        let file = options.create(true).append(true).open(&path)?;
        Ok(Self { path, file })
    }

    fn record(log: &mut Option<Self>, message: fmt::Arguments<'_>) -> Result<()> {
        if let Some(log) = log {
            let time = Timestamp::now().to_zoned(TimeZone::try_system()?);
            writeln!(
                log.file,
                "{} {message}",
                time.strftime("%Y-%m-%dT%H:%M:%S%:z")
            )?;
        }
        Ok(())
    }
}

impl Rclone {
    /// Return individual failures in source order so the caller can report a partial run.
    pub fn run(
        &mut self,
        cfg: &Config,
        action: Action<'_>,
        selected: Option<&str>,
    ) -> Result<Vec<Report>> {
        let log = cfg.log_enabled.then(Log::open).transpose()?;
        let level = match cfg.log_verbosity {
            0 => "NOTICE",
            1 => "INFO",
            _ => "DEBUG",
        };
        // The Go runtime guesses from argv before Rust has parsed the config.
        // Set the effective level once, before any source or history operations.
        self.rpc("options/set", &json!({"main": {"LogLevel": level}}))?;
        let Some(log) = log else {
            return self.run_sources(cfg, action, selected, None);
        };
        // The native handler duplicates this descriptor synchronously. Always
        // detach it, even when writing a source's outcome failed.
        self.rpc("mynas/log", &json!({"fd": log.file.as_raw_fd()}))?;
        let reports = self.run_sources(cfg, action, selected, Some(log));
        self.rpc("mynas/log", &json!({}))?;
        reports
    }

    fn run_sources(
        &mut self,
        cfg: &Config,
        action: Action<'_>,
        selected: Option<&str>,
        mut log: Option<Log>,
    ) -> Result<Vec<Report>> {
        let mut reports = Vec::new();
        let names: Vec<_> = match selected {
            Some(name) => vec![name],
            None => cfg.sources.iter().map(String::as_str).collect(),
        };
        let verb = action.name();
        for name in names {
            let result = (|| {
                let source = cfg.source(name)?;
                Log::record(
                    &mut log,
                    format_args!(
                        "backup {verb} started for {name} (verbosity={})",
                        cfg.log_verbosity
                    ),
                )?;
                let outcome = self.run_source(cfg, &source, action, &mut log)?;
                Log::record(
                    &mut log,
                    format_args!("backup {verb} finished (exit=0) for {name}"),
                )?;
                Ok(outcome)
            })();
            if let Err(error) = &result {
                Log::record(
                    &mut log,
                    format_args!("backup {verb} failed for {name}: {error}"),
                )?;
            }
            reports.push(Report {
                name: name.into(),
                result,
            });
        }
        Ok(reports)
    }

    fn run_source(
        &mut self,
        cfg: &Config,
        source: &Source,
        action: Action<'_>,
        log: &mut Option<Log>,
    ) -> Result<Outcome> {
        match action {
            Action::Sync => {
                let plan = source.prepare_sync(log.as_ref().map(|l| l.path.as_path()))?;
                Log::record(
                    log,
                    format_args!(
                        "sync {} -> {} (backup dir {})",
                        source.origin, plan.current, plan.backup_dir
                    ),
                )?;
                self.sync(&plan)?;
                let pruned = self.prune(source, cfg, |name| {
                    Log::record(log, format_args!("pruned {name}"))
                })?;
                Ok(Outcome::Synced {
                    origin: source.origin.to_string(),
                    current: plan.current,
                    backup_dir: plan.backup_dir,
                    pruned,
                })
            }
            Action::List => Ok(Outcome::Versions(self.list_versions(source)?)),
            Action::Search(path) => {
                let hits = self.search(source, path)?;
                Log::record(log, format_args!("backup search matches: {}", hits.len()))?;
                Ok(Outcome::Matches(hits))
            }
        }
    }
}

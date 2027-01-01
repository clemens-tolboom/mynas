//! Sequential source execution, post-sync retention and per-user outcome logging.
use crate::Rclone;
use crate::config::Config;
use crate::event::Event;
use crate::logging::{open_state_file, write_line};
use crate::plan::{log_path, state_dir};
use crate::sources::Source;
use crate::summary::Session;
use crate::summary::elapsed;
use jiff::Zoned;
use serde_json::json;
use std::fmt;
use std::fs::{File, TryLockError};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Debug)]
pub struct TransferBusy(PathBuf);

impl fmt::Display for TransferBusy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "another mynas transfer holds {}", self.0.display())
    }
}

impl std::error::Error for TransferBusy {}

pub(crate) struct TransferGuard {
    _file: File,
}

pub(crate) fn transfer_lock() -> Result<TransferGuard> {
    let path = state_dir()?.join("transfer.lock");
    let file = open_state_file(&path)?;
    match file.try_lock() {
        Ok(()) => Ok(TransferGuard { _file: file }),
        Err(TryLockError::WouldBlock) => Err(TransferBusy(path).into()),
        Err(TryLockError::Error(err)) => Err(err.into()),
    }
}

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
        let file = open_state_file(&path)?;
        Ok(Self { path, file })
    }

    fn record(log: &mut Option<Self>, message: fmt::Arguments<'_>) -> Result<()> {
        Self::at(log, &Zoned::now(), message)
    }

    fn at(log: &mut Option<Self>, time: &Zoned, message: fmt::Arguments<'_>) -> Result<()> {
        if let Some(log) = log {
            write_line(&mut log.file, time, message)?;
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
    ) -> Result<(Vec<Report>, Option<Session>)> {
        // One lock covers every selected source, including retention and logging.
        let _transfer = match action {
            Action::Sync => Some(transfer_lock()?),
            Action::List | Action::Search(_) => None,
        };
        self.execute(cfg, action, |_, _| Ok(()))
    }

    pub(crate) fn scheduled_sync(
        &mut self,
        cfg: &Config,
        _guard: &TransferGuard,
        on_success: impl FnMut(&str, &Zoned) -> Result<()>,
    ) -> Result<(Vec<Report>, Session)> {
        let (reports, session) = self.execute(cfg, Action::Sync, on_success)?;
        Ok((reports, session.ok_or("missing sync session")?))
    }

    fn execute(
        &mut self,
        cfg: &Config,
        action: Action<'_>,
        on_success: impl FnMut(&str, &Zoned) -> Result<()>,
    ) -> Result<(Vec<Report>, Option<Session>)> {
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
            return self.run_sources(cfg, action, None, on_success);
        };
        // The native handler duplicates this descriptor synchronously. Always
        // detach it, even when writing a source's outcome failed.
        self.rpc("mynas/log", &json!({"fd": log.file.as_raw_fd()}))?;
        let reports = self.run_sources(cfg, action, Some(log), on_success);
        self.rpc("mynas/log", &json!({}))?;
        reports
    }

    fn run_sources(
        &mut self,
        cfg: &Config,
        action: Action<'_>,
        mut log: Option<Log>,
        mut on_success: impl FnMut(&str, &Zoned) -> Result<()>,
    ) -> Result<(Vec<Report>, Option<Session>)> {
        let mut reports = Vec::new();
        let verb = action.name();
        let mut session = matches!(action, Action::Sync).then(Session::begin);
        let tag = session
            .as_ref()
            .map(|s| format!("session {} ", s.id))
            .unwrap_or_default();
        if let Some(s) = &session {
            Log::at(&mut log, &s.start, format_args!("{tag}begin"))?;
            cfg.emit_for(&s.id, Event::BackupStarted(cfg.source_ids().len()));
        }
        for name in cfg.source_ids() {
            let start = Zoned::now();
            if let Some(s) = &mut session {
                s.start_source(name, &start);
                cfg.emit_for(&s.id, Event::SourceStarted(name));
            }
            Log::at(
                &mut log,
                &start,
                format_args!(
                    "{tag}backup {verb} started for {name} (verbosity={})",
                    cfg.log_verbosity
                ),
            )?;
            let result = (|| {
                let source = cfg.source(name)?;
                self.run_source(cfg, &source, action, &mut log)
            })();
            let stop = Zoned::now();
            if let Some(s) = &mut session {
                s.finish_source(name, &stop, result.is_err());
            }
            match &result {
                Ok(_) => {
                    on_success(name, &stop)?;
                    Log::at(
                        &mut log,
                        &stop,
                        format_args!("{tag}backup {verb} finished (exit=0) for {name}"),
                    )?;
                }
                Err(error) => Log::at(
                    &mut log,
                    &stop,
                    format_args!("{tag}backup {verb} failed for {name}: {error}"),
                )?,
            }
            if let Some(s) = &session {
                cfg.emit_for(
                    &s.id,
                    Event::SourceFinished {
                        name,
                        ok: result.is_ok(),
                        seconds: elapsed(&start, &stop).max(0),
                    },
                );
            }
            reports.push(Report {
                name: name.clone(),
                result,
            });
        }
        if let Some(s) = &mut session {
            let stop = Zoned::now();
            cfg.emit_for(
                &s.id,
                Event::BackupFinished {
                    count: reports.len(),
                    ok: reports.iter().filter(|r| r.result.is_ok()).count(),
                    seconds: elapsed(&s.start, &stop).max(0),
                },
            );
            Log::at(&mut log, &stop, format_args!("{tag}end"))?;
            s.stop = Some(stop);
        }
        Ok((reports, session))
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
                self.sync_locked(&plan)?;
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

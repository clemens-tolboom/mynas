//! Offline diagnostics for every front end. Never open a remote or run another executable.
use crate::config::{Config, ConfigError, Settings};
use crate::plan::{log_path, state_dir};
use crate::sources::Origin;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::{env, fs, io};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Ok,
    Warning,
    Error,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

pub struct Finding {
    pub level: Level,
    pub component: &'static str,
    pub subject: String,
    pub detail: String,
}

#[derive(Default)]
pub struct Report {
    pub findings: Vec<Finding>,
}

use Level::{Error, Ok as Pass, Warning};

impl Report {
    pub fn healthy(&self) -> bool {
        self.findings.iter().all(|f| f.level != Error)
    }

    pub fn json(&self) -> Value {
        let findings: Vec<_> = self
            .findings
            .iter()
            .map(|f| {
                json!({
                    "level": f.level.name(),
                    "component": f.component,
                    "subject": f.subject,
                    "detail": f.detail
                })
            })
            .collect();
        json!({"healthy": self.healthy(), "findings": findings})
    }

    fn add(
        &mut self,
        level: Level,
        component: &'static str,
        subject: impl ToString,
        detail: impl ToString,
    ) {
        self.findings.push(Finding {
            level,
            component,
            subject: subject.to_string(),
            detail: detail.to_string(),
        });
    }

    fn file(&mut self, kind: &'static str, path: &Path) {
        let readable = path.is_file() && fs::File::open(path).is_ok();
        self.add(
            if readable { Pass } else { Error },
            kind,
            path.display(),
            if readable {
                "readable"
            } else {
                "missing or unreadable"
            },
        );
    }
}

/// Fast configuration checks shared by check and doctor.
pub fn check(path: &Path) -> Report {
    inspect(path, false)
}

pub fn doctor(path: &Path, cli_version: &str) -> Report {
    let mut report = inspect(path, true);
    report.installation(cli_version);
    report
}

fn inspect(path: &Path, full: bool) -> Report {
    let mut report = Report::default();
    let config = Settings::read(path).and_then(|settings| {
        let missing = settings.missing_optional();
        if !missing.is_empty() {
            report.add(
                Warning,
                "settings",
                "missing optional settings",
                missing.join(", "),
            );
        }
        settings.validate()
    });
    let cfg = match config {
        Ok(cfg) => cfg,
        Err(e) => {
            let missing =
                matches!(&e,ConfigError::Io(_,cause) if cause.kind()==io::ErrorKind::NotFound);
            report.add(
                Error,
                "config",
                path.display(),
                if missing {
                    "missing".into()
                } else if full {
                    "invalid configuration".into()
                } else {
                    e.to_string()
                },
            );
            return report;
        }
    };
    report.add(Pass, "config", path.display(), "");
    if cfg.log_enabled {
        match log_path() {
            Ok(log) => report.add(
                Pass,
                "log",
                log.display(),
                format!("verbosity={}", cfg.log_verbosity),
            ),
            Err(e) => report.add(Error, "log", "log path", e),
        }
    }
    let mut remotes = BTreeSet::new();
    for id in cfg.source_ids() {
        match cfg.source(id).and_then(|s| {
            s.check_inputs()?;
            Ok(s)
        }) {
            Ok(source) => {
                if let Some((nas, _)) = source.destination.split_once(':') {
                    remotes.insert(nas.to_owned());
                }
                if let Origin::Cloud(name) = &source.origin {
                    remotes.insert(name.trim_end_matches(':').to_owned());
                }
                report.add(
                    Pass,
                    "source",
                    id,
                    format!(
                        "({}): {} -> {}",
                        source.owner, source.origin, source.destination
                    ),
                );
                let dir = cfg.directory.join(id);
                for exclude in &source.excludes {
                    let display = match exclude.strip_prefix(&dir) {
                        Ok(rel) => Path::new("...").join(rel),
                        Err(_) => exclude
                            .strip_prefix(&cfg.directory)
                            .unwrap_or(exclude)
                            .to_owned(),
                    };
                    report.add(Pass, "exclude", display.display(), "");
                }
            }
            Err(e) => report.add(
                Error,
                "source",
                id,
                if full {
                    "invalid profile or missing input".to_owned()
                } else {
                    e.to_string()
                },
            ),
        }
    }
    match cfg.discover() {
        Ok(found) => {
            for id in found.inactive {
                report.add(Warning, "inactive", id, "inactive");
            }
            for (id, missing) in found.incomplete {
                report.add(
                    Warning,
                    "incomplete",
                    id,
                    format!("missing {}", missing.join(", ")),
                );
            }
        }
        Err(e) => report.add(Error, "discovery", "cannot list sources", e),
    }
    if full {
        report.schedule(&cfg, &mut remotes);
        report.remotes(remotes);
    }
    report
}

impl Report {
    fn installation(&mut self, cli_version: &str) {
        self.add(
            if cli_version == crate::VERSION {
                Pass
            } else {
                Error
            },
            "version",
            "CLI / core",
            format!("{cli_version} / {}", crate::VERSION),
        );
        self.add(
            if cfg!(feature = "librclone") {
                Pass
            } else {
                Warning
            },
            "librclone",
            "embedded",
            if cfg!(feature = "librclone") {
                crate::LIBRCLONE_PIN
            } else {
                "unavailable"
            },
        );
        if let Ok(exe) = env::current_exe() {
            self.add(Pass, "executable", exe.display(), "running");
            if let Some(home) = env::home_dir() {
                let installed = home.join(".local/bin/mynas");
                let same = installed.canonicalize().is_ok_and(|p| p == exe);
                let detail = if same {
                    "running this copy"
                } else if installed.is_file() {
                    "different executable"
                } else {
                    "not installed here"
                };
                self.add(
                    if same { Pass } else { Warning },
                    "installation",
                    installed.display(),
                    detail,
                );
            }
            let on_path = env::var_os("PATH").and_then(|p| {
                env::split_paths(&p)
                    .map(|d| d.join("mynas"))
                    .find(|p| p.is_file())
            });
            let same = on_path
                .as_ref()
                .and_then(|p| p.canonicalize().ok())
                .is_some_and(|p| p == exe);
            self.add(
                if same { Pass } else { Warning },
                "path",
                "PATH",
                on_path.map_or_else(|| "mynas not found".into(), |p| p.display().to_string()),
            );
        }
        match state_dir() {
            Ok(dir) => {
                let mut parent = dir.as_path();
                while !parent.exists() && parent.parent().is_some() {
                    parent = parent.parent().unwrap();
                }
                let usable =
                    parent.is_dir() && parent.metadata().is_ok_and(|m| !m.permissions().readonly());
                self.add(
                    if usable { Pass } else { Error },
                    "state",
                    dir.display(),
                    if !usable {
                        "invalid state path"
                    } else if dir.exists() {
                        "present"
                    } else {
                        "created on first run"
                    },
                );
            }
            Err(e) => self.add(Error, "state", "state directory", e),
        }
    }

    fn schedule(&mut self, cfg: &Config, remotes: &mut BTreeSet<String>) {
        let path = cfg.directory.join("schedules.env");
        if !path.exists() {
            self.add(
                Warning,
                "schedule",
                path.display(),
                "optional schedule missing",
            );
            return;
        }
        match crate::schedule::Schedule::read(&path) {
            Ok(settings) => {
                remotes.insert(settings.probe_remote().into());
                self.add(Pass, "schedule", path.display(), "valid");
            }
            Err(e) => self.add(Error, "schedule", path.display(), e),
        }
    }

    fn remotes(&mut self, required: BTreeSet<String>) {
        let path = env::var_os("RCLONE_CONFIG")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                env::var_os("XDG_CONFIG_HOME")
                    .filter(|p| !p.is_empty())
                    .map(PathBuf::from)
                    .or_else(|| env::home_dir().map(|p| p.join(".config")))
                    .map(|p| p.join("rclone/rclone.conf"))
            });
        let Some(path) = path else {
            self.add(Error, "rclone", "rclone.conf", "unknown location");
            return;
        };
        let Ok(text) = fs::read_to_string(&path) else {
            self.add(Error, "rclone", path.display(), "missing or unreadable");
            return;
        };
        if text.lines().any(|s| s.starts_with("RCLONE_ENCRYPT_V")) {
            self.add(
                Warning,
                "rclone",
                path.display(),
                "encrypted, remotes not inspected",
            );
            return;
        }
        self.add(Pass, "rclone", path.display(), "readable");
        // Collect only named sections and the file references we actually check.
        let mut sections = BTreeMap::new();
        let mut current = None;
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                current = Some(sections.entry(name).or_insert_with(BTreeMap::new));
            } else if let Some((key, value)) = line.split_once('=')
                && matches!(key.trim(), "type" | "key_file" | "known_hosts_file")
                && let Some(section) = current.as_mut()
            {
                section.insert(key.trim(), value.trim());
            }
        }
        for name in required {
            let Some(section) = sections
                .get(name.as_str())
                .filter(|s| s.get("type").is_some_and(|v| !v.is_empty()))
            else {
                self.add(Error, "remote", name, "missing remote or type");
                continue;
            };
            self.add(Pass, "remote", name, "configured");
            if section["type"] == "sftp" {
                for key in ["key_file", "known_hosts_file"] {
                    if let Some(value) = section.get(key).filter(|v| !v.is_empty()) {
                        let file = Path::new(value);
                        let expanded = file
                            .strip_prefix("~")
                            .ok()
                            .and_then(|rel| env::home_dir().map(|p| p.join(rel)));
                        self.file(key, expanded.as_deref().unwrap_or(file));
                    }
                }
            }
        }
    }
}

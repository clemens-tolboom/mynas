//! Offline diagnostics for every front end. Never open a remote or run another executable.
use crate::config::{ConfigError, Settings};
use crate::plan::{log_path, state_dir};
use crate::release::{self, Comparison};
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
    pub comparison: Option<Comparison>,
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
                let mut row = json!({
                    "level": f.level.name(),
                    "component": f.component,
                    "subject": f.subject,
                    "detail": f.detail
                });
                if let Some(c) = &f.comparison {
                    row["required"] = json!(c.required);
                    row["status"] = json!(c.status);
                    row["expected"] = json!(c.expected);
                    row["actual"] = json!(c.actual);
                }
                row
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
            comparison: None,
        });
    }

    fn ssh_file(&mut self, kind: &'static str, path: &Path, host: &str, port: &str) {
        if !path.is_file() || fs::File::open(path).is_err() {
            self.add(Error, kind, path.display(), "missing or unreadable");
            return;
        }
        if kind == "key_file" {
            self.add(Pass, kind, path.display(), "readable");
            return;
        }
        if host.is_empty() {
            self.add(Error, kind, path.display(), "missing SFTP host");
            return;
        }
        let target = match port.parse::<u16>() {
            Ok(22) => host.to_owned(),
            Ok(1..) => format!("[{host}]:{port}"),
            _ => {
                self.add(Error, kind, path.display(), "invalid SFTP port");
                return;
            }
        };
        let Ok(entries) = fs::read_to_string(path) else {
            self.add(Error, kind, path.display(), "cannot read host entries");
            return;
        };
        let (level, detail) = host_entry(&entries, &target);
        self.add(
            level,
            kind,
            path.display(),
            format!("{detail} for {target}"),
        );
    }
}

// Check literal host names offline. Only the SFTP connection authenticates the server.
fn host_entry(entries: &str, target: &str) -> (Level, &'static str) {
    let mut unverified = false;
    for line in entries.lines() {
        let mut fields = line.split_whitespace();
        let Some(names) = fields.next() else { continue };
        if names.starts_with('#') || names == "@revoked" {
            continue;
        }
        if fields.next().is_none() || fields.next().is_none() {
            continue;
        }
        if names.starts_with(['|', '@']) || names.contains(['*', '?', '!']) {
            unverified = true;
            continue;
        }
        if names
            .split(',')
            .any(|name| name.eq_ignore_ascii_case(target))
        {
            return (Pass, "found entry");
        }
    }
    if unverified {
        (Warning, "cannot verify hashed or special entries")
    } else {
        (Error, "missing entry")
    }
}

/// Fast configuration checks shared by check and doctor.
pub fn check(path: &Path) -> Report {
    inspect(path, false)
}

pub fn doctor(path: &Path, cli_version: &str, manifest: Option<&Path>) -> Report {
    let mut report = inspect(path, true);
    report.release(cli_version, manifest);
    report.installation();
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
            if let ConfigError::Schedule(detail) = &e {
                report.add(Error, "schedule", path.display(), detail);
                return report;
            }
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
        if let Some(schedule) = cfg.schedule() {
            remotes.insert(schedule.probe_remote().into());
            report.add(Pass, "schedule", path.display(), "valid");
        } else {
            report.add(Pass, "schedule", path.display(), "not configured");
        }
        report.remotes(remotes);
    }
    report
}

impl Report {
    fn release(&mut self, cli_version: &str, path: Option<&Path>) {
        let source = path.map_or_else(|| "embedded".to_owned(), |p| p.display().to_string());
        let doc = match release::load(path) {
            Ok(doc) => doc,
            Err(e) => {
                self.add(Error, "manifest", source, e);
                return;
            }
        };
        self.add(Pass, "manifest", source, "");
        if cli_version != crate::VERSION {
            self.add(
                Error,
                "version",
                "CLI / core",
                "incompatible build versions",
            );
        }
        for (component, comparison) in release::comparisons(&doc, cli_version) {
            let level = match (comparison.required, comparison.status) {
                (_, "current") | (false, "missing") => Pass,
                (true, "missing" | "incompatible") => Error,
                _ => Warning,
            };
            let subject = if comparison.required {
                "required"
            } else {
                "optional"
            };
            let detail = match (comparison.status, comparison.actual.as_deref()) {
                ("current", Some(actual)) => format!("{actual} (current)"),
                (_, None) if !comparison.required => "not installed".to_owned(),
                (_, None) => format!("missing (expected {})", comparison.expected),
                (status, Some(actual)) => {
                    format!("{actual} ({status}, expected {})", comparison.expected)
                }
            };
            self.findings.push(Finding {
                level,
                component,
                subject: subject.into(),
                detail,
                comparison: Some(comparison),
            });
        }
    }

    fn installation(&mut self) {
        if let Ok(exe) = env::current_exe() {
            self.add(Pass, "executable", exe.display(), "running");
            // macOS can return the symlink used to launch the process.
            let exe = exe.canonicalize().unwrap_or(exe);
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
                && matches!(
                    key.trim(),
                    "type" | "host" | "port" | "key_file" | "known_hosts_file"
                )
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
                        self.ssh_file(
                            key,
                            expanded.as_deref().unwrap_or(file),
                            section.get("host").copied().unwrap_or_default(),
                            section
                                .get("port")
                                .copied()
                                .filter(|s| !s.is_empty())
                                .unwrap_or("22"),
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_names_are_exact_and_port_specific() {
        let entries = "# nas.local ssh-ed25519 key\nother,nas.local.example ssh-ed25519 key\n[NaS.LoCaL]:2222 ssh-ed25519 key";
        assert_eq!(host_entry(entries, "nas.local").0, Error);
        assert_eq!(host_entry(entries, "[nas.local]:2222").0, Pass);
        assert_eq!(
            host_entry("@revoked nas.local ssh-ed25519 key", "nas.local").0,
            Error
        );
        assert_eq!(
            host_entry("|1|salt|hash ssh-ed25519 key", "nas.local").0,
            Warning
        );
    }
}

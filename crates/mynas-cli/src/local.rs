use crate::args::Command;
use jiff::{Timestamp, tz::TimeZone};
use mynas_core::config::{Config, ConfigError, Settings, default_path};
use mynas_core::plan::log_path;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub fn run(command: Command, path: Option<PathBuf>) -> ExitCode {
    let checking = matches!(command, Command::Check);
    let path = match path.map_or_else(default_path, Ok) {
        Ok(path) => path,
        Err(e) => return bad_config(None, e, checking),
    };
    let settings = match Settings::read(&path) {
        Ok(s) => s,
        Err(e) => return bad_config(Some(&path), e, checking),
    };
    if checking {
        let missing = settings.missing_optional();
        if !missing.is_empty() {
            println!("warning missing optional settings: {}", missing.join(", "));
        }
    }
    let cfg = match settings.validate() {
        Ok(cfg) => cfg,
        Err(e) => return bad_config(Some(&path), e, checking),
    };
    match command {
        Command::List => list(&cfg),
        Command::Check => check(&cfg, &path),
        Command::Preview { source, verbosity } => preview(&cfg, source.as_deref(), verbosity),
        _ => unreachable!("help and version are handled before loading the config"),
    }
}

fn bad_config(path: Option<&Path>, error: ConfigError, checking: bool) -> ExitCode {
    let missing =
        matches!(&error, ConfigError::Io(_, cause) if cause.kind() == io::ErrorKind::NotFound);
    let path = path.unwrap_or(Path::new("mynas.conf")).display();
    if checking {
        if missing {
            println!("missing {path}");
        } else {
            println!("invalid {path}: {error}");
        }
        ExitCode::FAILURE
    } else {
        if missing {
            eprintln!("config not found: {path}");
        } else {
            eprintln!("bad config: {error}");
        }
        ExitCode::from(2)
    }
}

fn list(cfg: &Config) -> ExitCode {
    let discovered = match cfg.discover() {
        Ok(found) => found,
        Err(e) => {
            eprintln!("cannot list sources: {e}");
            return ExitCode::from(2);
        }
    };
    println!("Backups");
    for id in &cfg.sources {
        println!("  {id}");
    }
    for id in discovered.inactive {
        println!("  {id} (inactive)");
    }
    for (id, missing) in discovered.incomplete {
        println!("warning {id}: missing {}", missing.join(", "));
    }
    ExitCode::SUCCESS
}

fn check(cfg: &Config, path: &Path) -> ExitCode {
    println!("ok      {}", path.display());
    let mut status = ExitCode::SUCCESS;
    if cfg.log_enabled {
        match log_path() {
            Ok(log) => println!(
                "log     {} (verbosity={})",
                log.display(),
                cfg.log_verbosity
            ),
            Err(error) => {
                println!("invalid log path: {error}");
                status = ExitCode::FAILURE;
            }
        }
    }
    for id in &cfg.sources {
        match cfg.source(id).and_then(|s| {
            s.check_inputs()?;
            Ok(s)
        }) {
            Ok(s) => {
                println!(
                    "ok      {id} ({}): {} -> {}",
                    s.owner, s.origin, s.destination
                );
                for exclude in &s.excludes {
                    println!("ok      {}", exclude.display());
                }
            }
            Err(error) => {
                println!("invalid {id}: {error}");
                status = ExitCode::FAILURE;
            }
        }
    }
    status
}

fn preview(cfg: &Config, selection: Option<&str>, verbosity: u8) -> ExitCode {
    let level = if verbosity == 0 {
        cfg.log_verbosity
    } else {
        verbosity
    };
    let names: Vec<_> = match selection {
        Some(id) => vec![id],
        None => cfg.sources.iter().map(String::as_str).collect(),
    };
    let mut failures = Vec::new();
    for id in names {
        match plan(cfg, id, level) {
            Ok(args) => println!(
                "{}",
                args.iter()
                    .map(|arg| quote(arg))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            Err(err) => {
                eprintln!("{id}: {err}");
                failures.push(id);
            }
        }
    }
    if failures.is_empty() {
        return ExitCode::SUCCESS;
    }
    eprintln!("failed sources: {}", failures.join(", "));
    ExitCode::from(2)
}

fn plan(cfg: &Config, id: &str, level: u8) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let source = cfg.source(id)?;
    let log = cfg.log_enabled.then(log_path).transpose()?;
    let stamp = version_stamp(Timestamp::now(), TimeZone::try_system()?);
    Ok(source.sync_plan(&stamp, level, log.as_deref())?)
}

fn version_stamp(now: Timestamp, zone: TimeZone) -> String {
    now.to_zoned(zone).strftime("%Y%m%d-%H%M%S").to_string()
}

// Display arguments like Python's shlex.join. No shell is invoked.
fn quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&b))
    {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', "'\"'\"'"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_stamp_uses_local_date_and_daylight_saving_time() {
        let zone = TimeZone::get("Europe/Amsterdam").unwrap();
        for (utc, expected) in [
            ("2025-12-31T23:04:05Z", "20260101-000405"),
            ("2026-03-29T00:59:59Z", "20260329-015959"),
            ("2026-03-29T01:00:00Z", "20260329-030000"),
        ] {
            assert_eq!(version_stamp(utc.parse().unwrap(), zone.clone()), expected);
        }
    }
}

use crate::args::Command;
use mynas_core::config::{Config, ConfigError, default_path};
use mynas_core::doctor::{self, Level};
use mynas_core::sources::Discovery;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

pub fn run(command: Command, path: Option<PathBuf>) -> ExitCode {
    let path = match path.map_or_else(default_path, Ok) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    match command {
        Command::Config => {
            return match mynas_core::config::Settings::read(&path).and_then(|s| s.report()) {
                Ok(text) => {
                    println!("{text}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("Cannot display configuration: {e}");
                    ExitCode::from(2)
                }
            };
        }
        Command::Check => return diagnostics(doctor::check(&path), false, false),
        Command::Doctor { json, manifest } => {
            return diagnostics(
                doctor::doctor(&path, env!("CARGO_PKG_VERSION"), manifest.as_deref()),
                true,
                json,
            );
        }
        _ => {}
    }
    let cfg = match Config::read(&path) {
        Ok(cfg) => cfg.with_notifier(crate::notify::send),
        Err(ConfigError::Io(_, ref e)) if e.kind() == io::ErrorKind::NotFound => {
            eprintln!("config not found: {}", path.display());
            return ExitCode::from(2);
        }
        Err(e) => {
            eprintln!("bad config: {e}");
            return ExitCode::from(2);
        }
    };
    let (sources, verbosity, action, json) = match command {
        Command::List => return list(&cfg),
        Command::Schedule(opts) => return crate::schedule::run(&cfg, &path, opts),
        Command::Preview { sources, verbosity } => (sources, verbosity, None, false),
        Command::Run {
            json,
            action,
            sources,
            verbosity,
        } => (sources, verbosity, Some(action), json),
        _ => unreachable!("help and version are handled before loading the config"),
    };
    let selected = if sources.is_empty() {
        Ok(cfg)
    } else {
        cfg.select(&sources)
    };
    let cfg = match selected.and_then(|cfg| {
        if verbosity > 0 {
            cfg.with_verbosity(verbosity)
        } else {
            Ok(cfg)
        }
    }) {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let Some(action) = action else {
        return preview(&cfg);
    };
    if cfg.verbosity() > 0 {
        let selection = if sources.is_empty() {
            "all configured sources".to_owned()
        } else {
            cfg.source_ids().join(", ")
        };
        eprintln!("{action} for {selection}");
    }
    #[cfg(feature = "librclone")]
    match crate::live::run(&cfg, action, json) {
        Ok(code) => code,
        Err(err) if err.is::<mynas_core::run::TransferBusy>() => {
            eprintln!("backup skipped: {err}");
            ExitCode::from(75)
        }
        Err(err) => {
            eprintln!("backup failed: {err}");
            ExitCode::from(2)
        }
    }
    #[cfg(not(feature = "librclone"))]
    {
        let _ = json;
        eprintln!(
            "This build has no librclone support. Use pixi run mynas or build with --features librclone."
        );
        ExitCode::from(2)
    }
}

fn diagnostics(report: doctor::Report, full: bool, json: bool) -> ExitCode {
    if json {
        println!("{}", report.json());
    } else {
        let mut separated = false;
        for f in &report.findings {
            let (subject, detail) = (&f.subject, &f.detail);
            if full {
                println!("{:7} {:13} {subject} {detail}", f.level.name(), f.component);
                continue;
            }
            if !separated && matches!(f.component, "inactive" | "incomplete") {
                println!();
                separated = true;
            }
            match (f.component, f.level) {
                ("config", Level::Error) if detail == "missing" => println!("missing {subject}"),
                (_, Level::Error) => println!("invalid {subject}: {detail}"),
                ("log", _) => println!("log     {subject} ({detail})"),
                ("inactive", _) => println!("warn    {subject} (inactive)"),
                (_, Level::Warning) => println!("warning {subject}: {detail}"),
                ("source", _) => println!("ok      {subject} {detail}"),
                _ => println!("ok      {subject}"),
            }
        }
    }
    if report.healthy() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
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
    for id in cfg.source_ids() {
        println!("  {id}");
    }
    print_unlisted(discovered, "  ");
    ExitCode::SUCCESS
}

fn print_unlisted(discovered: Discovery, inactive_prefix: &str) {
    for id in discovered.inactive {
        println!("{inactive_prefix}{id} (inactive)");
    }
    for (id, missing) in discovered.incomplete {
        println!("warning {id}: missing {}", missing.join(", "));
    }
}

pub fn preview(cfg: &Config) -> ExitCode {
    let mut failures = Vec::new();
    for id in cfg.source_ids() {
        match cfg.preview(id) {
            Ok(args) => println!(
                "{}",
                args.iter()
                    .map(|arg| quote(arg))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            Err(err) => {
                eprintln!("{id}: {err}");
                failures.push(id.as_str());
            }
        }
    }
    if failures.is_empty() {
        return ExitCode::SUCCESS;
    }
    eprintln!("failed sources: {}", failures.join(", "));
    ExitCode::from(2)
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

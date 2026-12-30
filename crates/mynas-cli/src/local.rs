use crate::args::Command;
use mynas_core::config::{Config, ConfigError, Settings, default_path};
use mynas_core::plan::log_path;
use mynas_core::sources::Discovery;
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
    let mut cfg = match settings.validate() {
        Ok(cfg) => cfg,
        Err(e) => return bad_config(Some(&path), e, checking),
    };
    let (sources, verbosity, action, json) = match command {
        Command::List => return list(&cfg),
        Command::Check => return check(&cfg, &path),
        Command::Preview { sources, verbosity } => (sources, verbosity, None, false),
        Command::Run {
            json,
            action,
            sources,
            verbosity,
        } => (sources, verbosity, Some(action), json),
        _ => unreachable!("help and version are handled before loading the config"),
    };
    // Validate the entire selection before opening a log or starting a transfer.
    for (index, id) in sources.iter().enumerate() {
        if !cfg.sources.contains(id) {
            eprintln!("'{id}' is not listed in SOURCES");
            return ExitCode::from(2);
        }
        if sources[..index].contains(id) {
            eprintln!("duplicate --source: {id}");
            return ExitCode::from(2);
        }
    }
    if !sources.is_empty() {
        cfg.sources.retain(|id| sources.contains(id));
    }
    if verbosity > 0 {
        cfg.log_verbosity = verbosity;
    }
    let Some(action) = action else {
        return preview(&cfg);
    };
    if cfg.log_verbosity > 0 {
        let selection = if sources.is_empty() {
            "all configured sources".to_owned()
        } else {
            cfg.sources.join(", ")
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
                let folder = cfg.directory.join(id);
                for exclude in &s.excludes {
                    if let Ok(file) = exclude.strip_prefix(&folder) {
                        println!("ok      .../{}", file.display());
                    } else {
                        let relative = exclude.strip_prefix(&cfg.directory).unwrap_or(exclude);
                        println!("ok      {}", relative.display());
                    }
                }
            }
            Err(error) => {
                println!("invalid {id}: {error}");
                status = ExitCode::FAILURE;
            }
        }
    }
    match cfg.discover() {
        Ok(found) => {
            if !found.inactive.is_empty() || !found.incomplete.is_empty() {
                println!();
                print_unlisted(found, "warn    ");
            }
        }
        Err(e) => {
            eprintln!("cannot list sources: {e}");
            status = ExitCode::FAILURE;
        }
    }
    status
}

fn preview(cfg: &Config) -> ExitCode {
    let mut failures = Vec::new();
    for id in &cfg.sources {
        match plan(cfg, id) {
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

fn plan(cfg: &Config, id: &str) -> Result<Vec<String>, ConfigError> {
    let source = cfg.source(id)?;
    let log = cfg.log_enabled.then(log_path).transpose()?;
    source.sync_plan(cfg.log_verbosity, log.as_deref())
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

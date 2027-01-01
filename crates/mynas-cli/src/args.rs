use mynas_core::summary::Selection;
use std::path::PathBuf;

pub const HELP: &str = "Usage: mynas [--config FILE] [-v|-vv] COMMAND

  manifest                           Print the embedded release manifest as JSON
  config                             Show main settings and active source profiles
  doctor [--json] [--manifest FILE]  Inspect this installation offline
  schedule [--dry-run | --run]       Check once. Only --run starts due backups
    [--stationary | --no-stationary] [--ssid NAME] [--nas-probe-path REMOTE:PATH]
    [--device-hours N] [--cloud-hours N]
  check                              Validate settings and excludes, and show inactive sources
  list                               Show configured and inactive sources
  events [--all]                     Show notifications for the latest backup or the entire log
  summary [--json] [--list | --all | --date YYYYMMDD | --session ID]
                                     Show the latest or selected backups from the log
  backup                             Same as list
  backup --dry-run (--all | --source ID) [-v|-vv]
                                     Print the sync plan without running it
  backup (--all | --source ID) [--json]  Sync and prune after successful transfer
  backup list [--source ID]          List version folders
  backup search PATH [--source ID]   Find a path in current and versions
  backup search [--source ID] -- PATH  Search for a name starting with a dash
  --source ID                        Repeat for multiple sources in SOURCES order
  -v, --verbose                      INFO, repeat for DEBUG (-vv or -v -v)
                                     Overrides LOG_VERBOSITY (0, 1 or 2)
  --version                          Show CLI and core versions and librclone pin
  -h, --help                         Show this help

Sync, version listing and search require a build with librclone.";

#[derive(Debug)]
pub enum Backup {
    Sync,
    Versions,
    Search(PathBuf),
}

impl std::fmt::Display for Backup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sync => write!(f, "sync"),
            Self::Versions => write!(f, "list versions"),
            Self::Search(path) => write!(f, "search {}", path.display()),
        }
    }
}

#[derive(Debug)]
pub enum Command {
    Help,
    Version,
    Check,
    Config,
    Manifest,
    Doctor {
        json: bool,
        manifest: Option<PathBuf>,
    },
    Schedule(crate::schedule::Options),
    Summary(Selection, bool),
    Events {
        all: bool,
    },
    List,
    Preview {
        sources: Vec<String>,
        verbosity: u8,
    },
    Run {
        json: bool,
        action: Backup,
        sources: Vec<String>,
        verbosity: u8,
    },
}

pub struct Args {
    pub config: Option<PathBuf>,
    pub command: Command,
}

fn verbose(flag: &str) -> Option<u8> {
    if flag == "--verbose" {
        return Some(1);
    }
    let suffix = flag.strip_prefix('-')?;
    if suffix.is_empty() || !suffix.bytes().all(|b| b == b'v') {
        return None;
    }
    Some(suffix.len().min(2) as u8)
}

pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut config = None;
    let mut verbosity = 0u8;
    let command = loop {
        let arg = args.next().ok_or("command required")?;
        match arg.as_str() {
            "-h" | "--help" => break Command::Help,
            "--version" => break Command::Version,
            "--config" => config = Some(args.next().ok_or("--config requires a path")?.into()),
            "list" => break Command::List,
            "check" => break Command::Check,
            "config" => break Command::Config,
            "manifest" => break Command::Manifest,
            "doctor" => {
                let mut json = false;
                let mut manifest = None;
                while let Some(arg) = args.next() {
                    match arg.as_str() {
                        "--json" if !json => json = true,
                        "--manifest" if manifest.is_none() => {
                            let file = args
                                .next()
                                .filter(|s| !s.is_empty() && !s.starts_with('-'))
                                .ok_or("--manifest requires a path")?;
                            manifest = Some(file.into());
                        }
                        "-h" | "--help" => {
                            return Ok(Args {
                                config,
                                command: Command::Help,
                            });
                        }
                        _ => return Err(format!("invalid doctor argument: {arg}")),
                    }
                }
                break Command::Doctor { json, manifest };
            }
            "schedule" => break crate::schedule::parse(&mut args)?,
            "events" => {
                break match args.next().as_deref() {
                    None => Command::Events { all: false },
                    Some("--all") => Command::Events { all: true },
                    Some("-h" | "--help") => Command::Help,
                    Some(arg) => return Err(format!("unsupported events argument: {arg}")),
                };
            }
            "summary" => break summary(&mut args)?,
            "backup" => break backup(&mut args, verbosity)?,
            _ => {
                if let Some(path) = arg.strip_prefix("--config=") {
                    config = Some(path.into());
                } else if let Some(level) = verbose(&arg) {
                    verbosity = (verbosity + level).min(2);
                } else {
                    return Err(format!("unknown argument: {arg}"));
                }
            }
        }
    };
    if let Some(extra) = args.next() {
        return Err(format!("unexpected argument: {extra}"));
    }
    Ok(Args { config, command })
}

fn summary(args: &mut impl Iterator<Item = String>) -> Result<Command, String> {
    let mut args = args.peekable();
    let mut json = args.next_if(|s| s == "--json").is_some();
    let mode = match args.next().as_deref() {
        None => Selection::Last,
        Some("--list") => Selection::List,
        Some("--all") => Selection::All,
        Some("--date") => Selection::Date(args.next().ok_or("use --date YYYYMMDD")?),
        Some("--session") => Selection::Session(args.next().ok_or("use --session ID")?),
        Some("--help" | "-h") => return Ok(Command::Help),
        Some(arg) if arg.starts_with("--date=") => Selection::Date(arg[7..].into()),
        Some(arg) if arg.starts_with("--session=") => Selection::Session(arg[10..].into()),
        Some(other) => return Err(format!("unsupported summary argument: {other}")),
    };
    if !json {
        json = args.next_if(|s| s == "--json").is_some();
    }
    if let Some(extra) = args.next() {
        return Err(format!("unexpected argument: {extra}"));
    }
    Ok(Command::Summary(mode, json))
}

fn backup(args: &mut impl Iterator<Item = String>, mut verbosity: u8) -> Result<Command, String> {
    let mut json = false;
    let mut dry = false;
    let mut all = false;
    let mut sources = Vec::new();
    let mut subcommand = None;
    let mut path = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--json" => json = true,
            "--dry-run" => dry = true,
            "--all" => all = true,
            "--source" => {
                sources.push(
                    args.next()
                        .filter(|s| !s.starts_with('-') && !s.is_empty())
                        .ok_or("--source requires a source ID")?,
                );
            }
            "list" | "search" if subcommand.is_none() => subcommand = Some(arg),
            "--" if subcommand.as_deref() == Some("search") && path.is_none() => {
                path = args.next().filter(|s| !s.is_empty()).map(PathBuf::from);
                break;
            }
            _ => {
                if let Some(id) = arg.strip_prefix("--source=") {
                    if id.is_empty() {
                        return Err("--source requires a source ID".into());
                    }
                    sources.push(id.to_owned());
                } else if let Some(level) = verbose(&arg) {
                    verbosity = (verbosity + level).min(2);
                } else if subcommand.as_deref() == Some("search")
                    && path.is_none()
                    && !arg.starts_with('-')
                    && !arg.is_empty()
                {
                    path = Some(PathBuf::from(arg));
                } else {
                    return Err(format!("unsupported backup argument: {arg}"));
                }
            }
        }
    }
    if all && !sources.is_empty() {
        return Err("--all and --source cannot be combined".into());
    }
    if json && (dry || subcommand.is_some() || (!all && sources.is_empty())) {
        return Err("--json requires a backup sync with --all or --source".into());
    }
    let action = match subcommand.as_deref() {
        Some(_) if dry => return Err("--dry-run applies only to backup syncs".into()),
        Some("search") => Backup::Search(path.ok_or("backup search requires a path")?),
        Some("list") => Backup::Versions,
        None if !all && sources.is_empty() => {
            if dry {
                return Err("Please specify --all or --source <ID>.\n\
                            Run 'mynas list' to see available sources."
                    .into());
            }
            return Ok(Command::List);
        }
        None if dry => return Ok(Command::Preview { sources, verbosity }),
        None => Backup::Sync,
        _ => unreachable!(),
    };
    Ok(Command::Run {
        json,
        action,
        sources,
        verbosity,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_short_version_flag() {
        assert!(parse(["-V".into()].into_iter()).is_err());
    }

    #[test]
    fn reject_ambiguous_or_incomplete_requests() {
        for args in [
            "doctor --manifest",
            "doctor --manifest --json",
            "doctor --manifest a --manifest b",
            "doctor --json --json",
            "backup --dry-run",
            "-v backup --dry-run -v",
            "summary --json --all --list",
            "backup --json",
            "backup list --json",
            "backup --all --dry-run --json",
            "backup --source cloud/a --all",
            "backup --source cloud/a --source",
            "backup --source --dry-run",
            "backup --source=",
            "backup --all --unknown",
            "backup list --dry-run",
            "backup --dry-run search x",
            "backup search --source cloud/a",
            "backup search x y",
            "backup search --",
            "backup search -- -dash.txt --all",
            "backup -- --all",
            "backup --dry-run --source",
        ] {
            assert!(
                parse(args.split_whitespace().map(str::to_owned)).is_err(),
                "{args}"
            );
        }
    }

    #[test]
    fn only_explicit_selection_can_start_a_sync() {
        let parse_command = |args: &str| {
            parse(args.split_whitespace().map(str::to_owned))
                .unwrap()
                .command
        };
        assert!(matches!(parse_command("backup -v"), Command::List));
        assert!(matches!(
            parse_command("backup --all --dry-run"),
            Command::Preview { .. }
        ));
        assert!(matches!(
            parse_command("backup --all"),
            Command::Run {
                action: Backup::Sync,
                sources,
                ..
            } if sources.is_empty()
        ));
        assert!(matches!(
            parse_command("backup --source=cloud/a --source cloud/b"),
            Command::Run {
                action: Backup::Sync,
                sources,
                ..
            } if sources == ["cloud/a", "cloud/b"]
        ));
        assert!(matches!(
            parse_command("backup --source cloud/a list"),
            Command::Run {
                action: Backup::Versions,
                ..
            }
        ));
        assert!(matches!(
            parse_command("backup search -v x"),
            Command::Run {
                action: Backup::Search(_),
                ..
            }
        ));
    }
}

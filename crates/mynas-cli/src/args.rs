use std::path::PathBuf;

pub const HELP: &str = "Usage: mynas [--config FILE] [-v|-vv] COMMAND

  check                              Validate local settings and excludes
  list                               Show configured and inactive sources
  backup                             Same as list
  backup --dry-run [--all | --source ID] [-v|-vv]
                                     Print the sync plan without running it
  backup (--all | --source ID)       Sync and prune after successful transfer
  backup list [--source ID]          List version folders
  backup search PATH [--source ID]   Find a path in current and versions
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
    List,
    Preview {
        source: Option<String>,
        verbosity: u8,
    },
    Run {
        action: Backup,
        source: Option<String>,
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

fn backup(args: &mut impl Iterator<Item = String>, mut verbosity: u8) -> Result<Command, String> {
    let mut dry = false;
    let mut all = false;
    let mut source = None;
    let mut subcommand = None;
    let mut path = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--dry-run" => dry = true,
            "--all" => all = true,
            "--source" if source.is_none() => {
                source = Some(
                    args.next()
                        .filter(|s| !s.starts_with('-') && !s.is_empty())
                        .ok_or("--source requires a source ID")?,
                );
            }
            "list" | "search" if subcommand.is_none() => subcommand = Some(arg),
            _ => {
                if let Some(id) = arg.strip_prefix("--source=") {
                    if source.is_some() || id.is_empty() {
                        return Err("give exactly one source ID".into());
                    }
                    source = Some(id.to_owned());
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
    if all && source.is_some() {
        return Err("--all and --source cannot be combined".into());
    }
    let action = match subcommand.as_deref() {
        Some(_) if dry => return Err("--dry-run applies only to backup syncs".into()),
        Some("search") => Backup::Search(path.ok_or("backup search requires a path")?),
        Some("list") => Backup::Versions,
        None if dry => return Ok(Command::Preview { source, verbosity }),
        None if !all && source.is_none() => return Ok(Command::List),
        None => Backup::Sync,
        _ => unreachable!(),
    };
    Ok(Command::Run {
        action,
        source,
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
            "backup --source cloud/a --all",
            "backup --source cloud/a --source cloud/b",
            "backup --source --dry-run",
            "backup --source=",
            "backup --all --unknown",
            "backup list --dry-run",
            "backup --dry-run search x",
            "backup search --source cloud/a",
            "backup search x y",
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
                source: None,
                ..
            }
        ));
        assert!(matches!(
            parse_command("backup --source=cloud/a"),
            Command::Run {
                action: Backup::Sync,
                source: Some(_),
                ..
            }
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

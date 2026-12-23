use std::path::PathBuf;

pub const HELP: &str = "Usage: mynas [--config FILE] [-v|-vv] COMMAND

  check                              Validate local settings and excludes
  list                               Show configured and inactive sources
  backup                             Same as list
  backup --dry-run [--all | --source ID] [-v|-vv]
                                     Print the sync plan without running it
  -V, --version                      Show CLI and core versions and librclone pin
  -h, --help                         Show this help

Rust supports local commands only. No backups are executed.";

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
            "-V" | "--version" => break Command::Version,
            "--config" => config = Some(args.next().ok_or("--config requires a path")?.into()),
            "list" => break Command::List,
            "check" => break Command::Check,
            "backup" => break backup(&mut args, verbosity)?,
            _ => {
                if let Some(path) = arg.strip_prefix("--config=") {
                    config = Some(path.into());
                } else if let Some(level) = verbose(&arg) {
                    verbosity = verbosity.saturating_add(level);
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
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--dry-run" => dry = true,
            "--all" => all = true,
            "--source" => source = Some(args.next().ok_or("--source requires a source ID")?),
            _ => {
                if let Some(id) = arg.strip_prefix("--source=") {
                    source = Some(id.to_owned());
                } else if let Some(level) = verbose(&arg) {
                    verbosity = verbosity.saturating_add(level);
                } else {
                    return Err(format!("unsupported backup argument: {arg}"));
                }
            }
        }
    }
    if all && source.is_some() {
        return Err("--all and --source cannot be combined".into());
    }
    if dry {
        Ok(Command::Preview { source, verbosity })
    } else if all || source.is_some() {
        Err("Rust backup execution is unavailable. Use backup --dry-run to preview.".into())
    } else {
        Ok(Command::List)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backup_cannot_execute() {
        for args in [
            "backup --source cloud/a",
            "backup --all",
            "backup list",
            "backup search x",
            "backup --dry-run --source",
        ] {
            assert!(
                parse(args.split_whitespace().map(str::to_owned)).is_err(),
                "{args}"
            );
        }
        assert!(matches!(
            parse(["backup".into()].into_iter()).unwrap().command,
            Command::List
        ));
    }
}

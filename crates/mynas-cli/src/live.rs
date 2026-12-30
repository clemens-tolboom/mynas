//! Render the core runner's per-source outcomes and combine exit codes.
use crate::args::Backup;
use mynas_core::config::Config;
use mynas_core::run::{Action, Outcome};
use mynas_core::{Error, Rclone};
use std::process::ExitCode;

pub fn run(
    cfg: &Config,
    command: Backup,
    json: bool,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let action = match &command {
        Backup::Sync => Action::Sync,
        Backup::Versions => Action::List,
        Backup::Search(path) => Action::Search(path),
    };
    let mut rc = Rclone::initialize()?;
    let (reports, session) = rc.run(cfg, action)?;
    render(cfg, command, json, reports, session)
}

pub fn render(
    cfg: &Config,
    command: Backup,
    json: bool,
    reports: Vec<mynas_core::run::Report>,
    session: Option<mynas_core::summary::Session>,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let multiple = reports.len() > 1;
    let mut failed = Vec::new();
    let mut code = 0;
    let mut found = false;
    for report in reports {
        let name = report.name;
        let label = if multiple {
            format!("{name} ")
        } else {
            String::new()
        };
        match report.result {
            Ok(_) if json => {}
            Ok(Outcome::Synced {
                origin,
                current,
                backup_dir,
                pruned,
            }) => {
                if cfg.verbosity() >= 2 {
                    println!("ok: {origin} -> {current}");
                    println!("version directory -> {backup_dir}");
                }
                for stamp in pruned {
                    println!("pruned: {name} {stamp}");
                }
            }
            Ok(Outcome::Versions(names)) => {
                if names.is_empty() {
                    println!("{label}no versions");
                }
                for stamp in names {
                    println!("{label}{stamp}");
                }
            }
            Ok(Outcome::Matches(hits)) => {
                for hit in hits {
                    found = true;
                    println!("{label}{hit}");
                }
            }
            Err(error) => {
                code = code.max(if error.is::<Error>() { 1 } else { 2 });
                eprintln!("{name}: {error}");
                failed.push(name);
                continue;
            }
        }
        if cfg.verbosity() >= 2 {
            eprintln!("{name}: {command} finished");
        }
    }
    if !failed.is_empty() {
        eprintln!("failed sources: {}", failed.join(", "));
    } else if let Backup::Search(path) = command
        && !found
    {
        println!("not found: {}", path.display());
        return Ok(ExitCode::FAILURE);
    }
    if let Some(session) = session {
        if json {
            println!("{}", session.json());
        } else {
            println!("{}", crate::summary::render(&session, false));
        }
    }
    Ok(ExitCode::from(code))
}

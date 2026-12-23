//! Test-only command adapter for the real core runner.
use super::Result;
use mynas_core::config::Settings;
use mynas_core::run::{Action, Outcome};
use mynas_core::{Error, Rclone};
use serde_json::json;
use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

pub fn run(root: &Path) -> Result<ExitCode> {
    let args: Vec<_> = env::args().skip(1).collect();
    let (action, selected) = match args.as_slice() {
        [cmd, flag] if cmd == "backup" && flag == "--all" => (Action::Sync, None),
        [cmd, flag, id] if cmd == "backup" && flag == "--source" => {
            (Action::Sync, Some(id.as_str()))
        }
        [cmd, sub, flag, id] if cmd == "backup" && sub == "list" && flag == "--source" => {
            (Action::List, Some(id.as_str()))
        }
        [cmd, sub, path, flag, id] if cmd == "backup" && sub == "search" && flag == "--source" => {
            (Action::Search(Path::new(path)), Some(id.as_str()))
        }
        _ => return Err("unexpected isolated test arguments".into()),
    };
    let config = root.join("rclone/rclone.conf");
    assert_eq!(fs::read_to_string(&config)?, super::aliases(root));
    let cfg = Settings::read(&root.join("mynas.conf"))?.validate()?;
    let mut rc = Rclone::initialize()?;
    let paths = rc.rpc("config/paths", &json!({}))?;
    assert_eq!(paths["config"], json!(config));
    let reports = rc.run(&cfg, action, selected)?;
    let mut failed = Vec::new();
    let mut code = 0;
    for report in reports {
        match report.result {
            Ok(Outcome::Synced {
                origin,
                current,
                backup_dir,
                pruned,
            }) => {
                println!("ok: {origin} -> {current}");
                println!("changed files -> {backup_dir}");
                for name in pruned {
                    println!("pruned: {} {name}", report.name);
                }
            }
            Ok(Outcome::Versions(names)) => {
                if names.is_empty() {
                    println!("no versions");
                }
                for name in names {
                    println!("{name}");
                }
            }
            Ok(Outcome::Matches(hits)) => {
                if hits.is_empty() {
                    println!("not found: {}", args[2]);
                    code = 1;
                }
                for hit in hits {
                    println!("{hit}");
                }
            }
            Err(error) => {
                code = code.max(if error.is::<Error>() { 1 } else { 2 });
                eprintln!("{}: {error}", report.name);
                failed.push(report.name);
            }
        }
    }
    if !failed.is_empty() {
        eprintln!("failed sources: {}", failed.join(", "));
    }
    Ok(ExitCode::from(code))
}

//! Single invocation. Platform observations in, printable results and alerts out.
use crate::args::Command;
use mynas_core::config::Config;
use mynas_core::schedule::{Overrides, Schedule};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::SystemTime;

#[derive(Debug, Default, PartialEq)]
enum Mode {
    #[default]
    Check,
    Preview,
    Run,
}

#[derive(Debug, Default)]
pub struct Options {
    mode: Mode,
    settings: Option<PathBuf>,
    overrides: Overrides,
}

pub fn parse(args: &mut impl Iterator<Item = String>) -> Result<Command, String> {
    let mut opts = Options::default();
    let overrides = &mut opts.overrides;
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .filter(|s| !s.is_empty() && !s.starts_with('-'))
                .ok_or_else(|| format!("{arg} requires a value"))
        };
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--dry-run" | "--run" if opts.mode == Mode::Check => {
                opts.mode = if arg == "--run" {
                    Mode::Run
                } else {
                    Mode::Preview
                }
            }
            "--config" if opts.settings.is_none() => opts.settings = Some(value()?.into()),
            "--stationary" | "--no-stationary" if overrides.stationary.is_none() => {
                overrides.stationary = Some(arg == "--stationary")
            }
            "--ssid" if overrides.ssid.is_none() => overrides.ssid = Some(value()?),
            "--nas-probe-path" if overrides.probe.is_none() => overrides.probe = Some(value()?),
            "--device-hours" if overrides.device_hours.is_none() => {
                overrides.device_hours =
                    Some(value()?.parse().map_err(|_| "invalid device interval")?)
            }
            "--cloud-hours" if overrides.cloud_hours.is_none() => {
                overrides.cloud_hours =
                    Some(value()?.parse().map_err(|_| "invalid cloud interval")?)
            }
            _ => return Err(format!("invalid or conflicting schedule argument: {arg}")),
        }
    }
    Ok(Command::Schedule(opts))
}

#[cfg(target_os = "macos")]
fn notify(event: &str) {
    if std::env::home_dir()
        .is_some_and(|p| p.join(".hammerspoon/Spoons/MyNas.spoon/init.lua").is_file())
    {
        let result = std::process::Command::new("/usr/bin/open")
            .args([
                "-g",
                "-b",
                "org.hammerspoon.Hammerspoon",
                &format!("hammerspoon://mynas?event={event}"),
            ])
            .status();
        if !result.is_ok_and(|s| s.success()) {
            eprintln!("Could not notify Hammerspoon");
        }
    }
}
#[cfg(not(target_os = "macos"))]
fn notify(_: &str) {}

pub fn run(cfg: &Config, config: &Path, opts: Options) -> ExitCode {
    match once(cfg, config, opts) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("schedule: {e}");
            #[cfg(feature = "librclone")]
            let nas_error = e.is::<mynas_core::schedule::ProbeError>();
            #[cfg(not(feature = "librclone"))]
            let nas_error = false;
            notify(if nas_error { "nas" } else { "error" });
            ExitCode::from(2)
        }
    }
}
type ResultCode = Result<ExitCode, Box<dyn std::error::Error>>;

fn once(cfg: &Config, config: &Path, opts: Options) -> ResultCode {
    let path = opts
        .settings
        .unwrap_or_else(|| config.with_file_name("schedules.env"));
    println!("[INFO] Mode: {:?}", opts.mode);
    println!("[INFO] Backup config: {}", config.display());
    println!("[INFO] Schedule config: {}", path.display());
    let schedule = Schedule::read(&path)?.with_overrides(opts.overrides)?;
    println!("[INFO] State: {}", mynas_core::plan::state_dir()?.display());
    let plan = schedule.plan(cfg, SystemTime::now())?;
    for d in &plan {
        if d.ready() {
            println!("[OK] {} due (interval {}h)", d.id, d.hours);
        } else {
            println!(
                "[SKIP] {} due in {} min",
                d.id,
                d.remaining.as_secs().div_ceil(60).max(1)
            );
        }
    }
    let due: Vec<_> = plan
        .into_iter()
        .filter(|d| d.ready())
        .map(|d| d.id)
        .collect();
    if opts.mode == Mode::Preview {
        let code = if due.is_empty() {
            ExitCode::SUCCESS
        } else {
            crate::local::preview(&cfg.select(&due)?)
        };
        if code == ExitCode::SUCCESS {
            notify(&format!("preview&count={}", due.len()));
        } else {
            notify("preview_failed");
        }
        return Ok(code);
    }
    #[cfg(feature = "librclone")]
    return live(cfg, &schedule, opts.mode, due.len());
    #[cfg(not(feature = "librclone"))]
    Err("schedule checks and runs require librclone".into())
}

#[cfg(feature = "librclone")]
#[path = "network.rs"]
mod network;

#[cfg(feature = "librclone")]
fn live(cfg: &Config, schedule: &Schedule, mode: Mode, count: usize) -> ResultCode {
    use mynas_core::schedule::{Network, Outcome};
    use std::time::Instant;
    let network = if schedule.stationary() {
        println!("[INFO] Stationary mode allows any network");
        Network::Unknown
    } else {
        let network = network::current()?;
        println!(
            "[INFO] {network:?} • require Ethernet or Wi-Fi {:?}",
            schedule.ssid()
        );
        network
    };
    println!("[INFO] NAS probe: {}", schedule.probe_path());
    let mut rc = mynas_core::Rclone::initialize()?;
    let mut started = Instant::now();
    let outcome = if mode == Mode::Check {
        schedule.check(&mut rc, &network)?
    } else {
        schedule.run(cfg, &mut rc, &network, |n| {
            started = Instant::now();
            println!("[OK] Starting backup for {n} source(s)");
            notify(&format!("running&count={n}"));
        })?
    };
    if let Outcome::Checked { busy, .. } = &outcome {
        println!("[OK] NAS read access • {count} due");
        if !busy {
            println!("[OK] No transfer running");
        }
    }
    let (event, reason) = match outcome {
        Outcome::NetworkBlocked | Outcome::Checked { allowed: false, .. } => {
            ("network", "network requirement not met")
        }
        Outcome::SchedulerBusy => ("locked", "another scheduler is running"),
        Outcome::TransferBusy | Outcome::Checked { busy: true, .. } => {
            ("busy", "another transfer is running")
        }
        Outcome::Idle => ("idle", "no sources due"),
        Outcome::Checked { .. } => {
            notify(&format!("check&count={count}"));
            return Ok(ExitCode::SUCCESS);
        }
        Outcome::Completed { reports, session } => {
            let ok = reports.iter().filter(|r| r.result.is_ok()).count();
            let event = if ok == reports.len() {
                "done"
            } else {
                "failed"
            };
            notify(&format!(
                "{event}&count={}&ok={ok}&seconds={}",
                reports.len(),
                started.elapsed().as_secs()
            ));
            return crate::live::render(
                cfg,
                crate::args::Backup::Sync,
                false,
                reports,
                Some(session),
            );
        }
    };
    println!("[SKIP] {reason}");
    notify(event);
    Ok(ExitCode::SUCCESS)
}

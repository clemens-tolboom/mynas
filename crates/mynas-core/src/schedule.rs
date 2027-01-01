//! One-shot scheduling. Platforms supply network observations and user notifications.
use crate::config::{Config, ConfigError, ConfigError::Invalid, Settings};
use crate::plan::state_dir;
use crate::sources::valid_remote_name;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{fs, io};

#[derive(Clone, Debug)]
pub struct Schedule {
    stationary: bool,
    ssid: String,
    probe: String,
    device_hours: u32,
    cloud_hours: u32,
}

#[derive(Debug, Default)]
pub struct Overrides {
    pub stationary: Option<bool>,
    pub ssid: Option<String>,
    pub probe: Option<String>,
    pub device_hours: Option<u32>,
    pub cloud_hours: Option<u32>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Network {
    Ethernet,
    Wifi(String),
    Unknown,
}

#[derive(Debug)]
pub struct Due {
    pub id: String,
    pub hours: u32,
    /// Absent until the first scheduled success. Manual runs never move this time.
    pub due_at: Option<SystemTime>,
    pub remaining: Duration,
    stamp: PathBuf,
}

impl Due {
    pub fn ready(&self) -> bool {
        self.remaining.is_zero()
    }
    pub fn stamp(&self) -> &Path {
        &self.stamp
    }
}

pub(crate) const KEYS: [&str; 5] = [
    "SCHEDULE_STATIONARY",
    "SCHEDULE_SSID",
    "SCHEDULE_NAS_PROBE_PATH",
    "SCHEDULE_DEVICE_HOURS",
    "SCHEDULE_CLOUD_HOURS",
];

impl Schedule {
    pub(crate) fn from_settings(settings: &Settings) -> Result<Option<Self>, ConfigError> {
        if !KEYS.iter().any(|key| settings.values.contains_key(*key)) {
            return Ok(None);
        }
        settings.require(&KEYS)?;
        let value = |key: &str| -> Result<String, ConfigError> {
            let v = &settings.values[key];
            let v = if v.starts_with(['"', '\'']) {
                let quote = v.as_bytes()[0] as char;
                v[1..]
                    .strip_suffix(quote)
                    .ok_or_else(|| Invalid(format!("unmatched quote in {key}")))?
            } else {
                v
            };
            Ok(v.to_owned())
        };
        let hours = |key: &str| {
            value(key)?
                .parse::<u32>()
                .map_err(|_| Invalid(format!("invalid {key}")))
        };
        let result = Self {
            stationary: value("SCHEDULE_STATIONARY")?
                .to_ascii_lowercase()
                .parse()
                .map_err(|_| Invalid("SCHEDULE_STATIONARY must be true or false".into()))?,
            ssid: value("SCHEDULE_SSID")?,
            probe: value("SCHEDULE_NAS_PROBE_PATH")?,
            device_hours: hours("SCHEDULE_DEVICE_HOURS")?,
            cloud_hours: hours("SCHEDULE_CLOUD_HOURS")?,
        };
        result.validate()?;
        Ok(Some(result))
    }

    fn validate(&self) -> Result<(), ConfigError> {
        if self.device_hours == 0 || self.cloud_hours == 0 {
            return Err(Invalid("intervals must be positive hours".into()));
        }
        if self.ssid.trim().is_empty() || self.ssid == "<redacted>" {
            return Err(Invalid("invalid SCHEDULE_SSID".into()));
        }
        if !self.probe.split_once(':').is_some_and(|(remote, path)| {
            valid_remote_name(remote)
                && !path.contains([':', '\\'])
                && !path.split('/').any(|p| p == "..")
        }) {
            return Err(Invalid(
                "SCHEDULE_NAS_PROBE_PATH must be a named remote and path".into(),
            ));
        }
        Ok(())
    }

    pub fn with_overrides(mut self, opts: Overrides) -> Result<Self, ConfigError> {
        self.stationary = opts.stationary.unwrap_or(self.stationary);
        self.ssid = opts.ssid.unwrap_or(self.ssid);
        self.probe = opts.probe.unwrap_or(self.probe);
        self.device_hours = opts.device_hours.unwrap_or(self.device_hours);
        self.cloud_hours = opts.cloud_hours.unwrap_or(self.cloud_hours);
        self.validate()?;
        Ok(self)
    }
    pub fn probe_path(&self) -> &str {
        &self.probe
    }
    pub(crate) fn probe_remote(&self) -> &str {
        self.probe.split_once(':').unwrap().0
    }
    pub fn stationary(&self) -> bool {
        self.stationary
    }
    pub fn ssid(&self) -> &str {
        &self.ssid
    }

    pub fn allows(&self, network: &Network) -> bool {
        self.stationary
            || matches!(network, Network::Ethernet)
            || matches!(network, Network::Wifi(name) if name == &self.ssid)
    }

    pub fn plan(&self, cfg: &Config, now: SystemTime) -> Result<Vec<Due>, ConfigError> {
        let state = state_dir()?;
        cfg.source_ids()
            .iter()
            .map(|id| {
                let hours = if id.starts_with("device/") {
                    self.device_hours
                } else {
                    self.cloud_hours
                };
                let stamp = state.join(format!("scheduled-success-{}", id.replace('/', "-")));
                let due_at = match fs::symlink_metadata(&stamp) {
                    Ok(m) if m.is_file() => {
                        let last = m
                            .modified()
                            .map_err(|e| ConfigError::Io(stamp.clone(), e))?;
                        let next = last
                            .checked_add(Duration::from_secs(u64::from(hours) * 3600))
                            .ok_or_else(|| Invalid("interval out of range".into()))?;
                        Some(next)
                    }
                    Ok(_) => {
                        return Err(Invalid(format!(
                            "invalid success stamp {}",
                            stamp.display()
                        )));
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                    Err(e) => return Err(ConfigError::Io(stamp, e)),
                };
                Ok(Due {
                    id: id.clone(),
                    hours,
                    due_at,
                    remaining: due_at
                        .and_then(|t| t.duration_since(now).ok())
                        .unwrap_or_default(),
                    stamp,
                })
            })
            .collect()
    }
}

#[cfg(feature = "librclone")]
mod execution {
    use super::*;
    use crate::{
        Rclone,
        logging::open_state_file,
        run::{Report, TransferBusy, transfer_lock},
        summary::Session,
    };
    use serde_json::json;
    use std::fs::TryLockError;

    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

    #[derive(Debug)]
    pub struct ProbeError(crate::Error);

    impl std::fmt::Display for ProbeError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "cannot read NAS folder ({})", self.0)
        }
    }

    impl std::error::Error for ProbeError {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            Some(&self.0)
        }
    }

    pub enum Outcome {
        NetworkBlocked,
        SchedulerBusy,
        TransferBusy,
        Idle,
        Checked {
            allowed: bool,
            busy: bool,
        },
        Completed {
            reports: Vec<Report>,
            session: Session,
        },
    }

    impl Schedule {
        fn probe(&self, rc: &mut Rclone) -> Result<()> {
            let (remote, path) = self.probe.split_once(':').unwrap();
            let response = rc
                .rpc(
                    "operations/list",
                    &json!({
                        "fs":format!("{remote}:"),"remote":path,
                        "opt":{"dirsOnly":true,"noModTime":true,"noMimeType":true},
                        "_config":{"LowLevelRetries":1,"ConnectTimeout":"10s","Timeout":"30s"}
                    }),
                )
                .map_err(ProbeError)?;
            if !response["list"].is_array() {
                return Err("invalid NAS listing".into());
            }
            Ok(())
        }

        /// Diagnostics probe even on a disallowed network, but never start a sync.
        pub fn check(&self, rc: &mut Rclone, network: &Network) -> Result<Outcome> {
            let busy = match transfer_lock() {
                Ok(_) => false,
                Err(e) if e.is::<TransferBusy>() => true,
                Err(e) => return Err(e),
            };
            self.probe(rc)?;
            Ok(Outcome::Checked {
                allowed: self.allows(network),
                busy,
            })
        }

        /// Recompute eligibility inside the scheduler lock. Never use an empty selection as all.
        pub fn run(
            &self,
            cfg: &Config,
            rc: &mut Rclone,
            network: &Network,
            started: impl FnOnce(usize),
        ) -> Result<Outcome> {
            if !self.allows(network) {
                return Ok(Outcome::NetworkBlocked);
            }
            let lock = open_state_file(&state_dir()?.join("schedule.lock"))?;
            match lock.try_lock() {
                Ok(()) => {}
                Err(TryLockError::WouldBlock) => return Ok(Outcome::SchedulerBusy),
                Err(TryLockError::Error(err)) => return Err(err.into()),
            }
            let plan = self.plan(cfg, SystemTime::now())?;
            let due: Vec<_> = plan
                .iter()
                .filter(|d| d.ready())
                .map(|d| d.id.clone())
                .collect();
            cfg.emit(crate::event::Event::Due(due.len()));
            if due.is_empty() {
                return Ok(Outcome::Idle);
            }
            let selected = cfg.select(&due)?;
            let guard = match transfer_lock() {
                Ok(guard) => guard,
                Err(e) if e.is::<TransferBusy>() => return Ok(Outcome::TransferBusy),
                Err(e) => return Err(e),
            };
            self.probe(rc)?;
            cfg.emit(crate::event::Event::NasAccessible);
            started(due.len());
            // A later source may hang or be interrupted. Persist each success before starting it.
            let (reports, session) = rc.scheduled_sync(&selected, &guard, |name, stop| {
                let source = plan
                    .iter()
                    .find(|d| d.id == name)
                    .ok_or("unexpected source in session")?;
                let file = open_state_file(source.stamp())?;
                file.set_modified(SystemTime::from(stop.timestamp()))?;
                Ok(())
            })?;
            Ok(Outcome::Completed { reports, session })
        }
    }
}

#[cfg(feature = "librclone")]
pub use execution::{Outcome, ProbeError};

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(text: &str) -> Result<Config, ConfigError> {
        let text = format!("NAS_HOME=home\nSOURCES=device/test\n{text}");
        Settings::parse(Path::new("mynas.conf"), &text)?.validate()
    }

    const BASE: &str = "SCHEDULE_STATIONARY=false\nSCHEDULE_SSID='Home WiFi'\nSCHEDULE_NAS_PROBE_PATH=nas:home\nSCHEDULE_DEVICE_HOURS=1\nSCHEDULE_CLOUD_HOURS=24";
    #[test]
    fn distributed_config_has_a_complete_schedule() {
        let cfg = Settings::parse(
            Path::new("mynas.conf"),
            include_str!("../../../config/dist.mynas.conf"),
        )
        .unwrap()
        .validate()
        .unwrap();
        let schedule = cfg.schedule().unwrap();
        assert!(!schedule.stationary());
        assert_eq!((schedule.device_hours, schedule.cloud_hours), (1, 24));
    }

    #[test]
    fn exact_wifi_or_ethernet() {
        let s = parse(BASE).unwrap().schedule().unwrap().clone();
        assert!(s.allows(&Network::Ethernet));
        assert!(s.allows(&Network::Wifi("Home WiFi".into())));
        assert!(!s.allows(&Network::Wifi("Home WiFi guest".into())));
        assert!(!s.allows(&Network::Unknown));
        assert!(
            s.with_overrides(Overrides {
                stationary: Some(true),
                ..Default::default()
            })
            .unwrap()
            .allows(&Network::Unknown)
        );
    }
    #[test]
    fn reject_invalid_settings() {
        for value in [
            "RUN=true",
            "SCHEDULE_DEVICE_HOURS=2",
            "SCHEDULE_SSID=unknown",
            "MYNAS=foo",
        ] {
            assert!(parse(&format!("{BASE}\n{value}")).is_err());
        }
        for text in [
            BASE.replace("=1", "=0"),
            BASE.replace("nas:home", "/tmp"),
            BASE.replace("false", "yes"),
        ] {
            assert!(parse(&text).is_err());
        }
    }
}

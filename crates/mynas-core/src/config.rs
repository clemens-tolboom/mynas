//! Parse the main file and the per-source settings without contacting rclone.
use crate::schedule::{KEYS as SCHEDULE_KEYS, Schedule};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::{env, fmt, fs, io};

const REQUIRED: [&str; 2] = ["NAS_HOME", "SOURCES"];
const TEMPLATE: &str = include_str!("../../../config/dist.mynas.conf");

#[derive(Debug)]
pub enum ConfigError {
    Invalid(String),
    Schedule(String),
    Io(PathBuf, io::Error),
    LocalTimeZone(jiff::Error),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) | Self::Schedule(message) => f.write_str(message),
            Self::LocalTimeZone(cause) => write!(f, "cannot determine local time zone: {cause}"),
            Self::Io(path, cause) => {
                if let Some(errno) = cause.raw_os_error() {
                    let msg = cause.to_string();
                    let reason = msg.split(" (os error ").next().unwrap_or(&msg);
                    let path = path.to_string_lossy();
                    let quote = if path.contains('\'') && !path.contains('"') {
                        '"'
                    } else {
                        '\''
                    };
                    write!(f, "[Errno {errno}] {reason}: {quote}{path}{quote}")
                } else {
                    write!(f, "{}: {cause}", path.display())
                }
            }
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(_, error) => Some(error),
            Self::LocalTimeZone(error) => Some(error),
            Self::Invalid(_) | Self::Schedule(_) => None,
        }
    }
}

pub(crate) type Result<T> = std::result::Result<T, ConfigError>;
use ConfigError::Invalid;

pub fn default_path() -> Result<PathBuf> {
    let dir = env::var_os("XDG_CONFIG_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|p| p.join(".config")))
        .ok_or_else(|| Invalid("cannot determine config directory".into()))?;
    Ok(dir.join("mynas/mynas.conf"))
}

#[derive(Debug, Clone)]
pub struct Config {
    schedule: Option<Schedule>,
    pub(crate) directory: PathBuf,
    pub(crate) sources: Vec<String>,
    pub(crate) nas_home: String,
    pub(crate) nas_prune_count: Option<u64>,
    pub(crate) nas_prune_age_days: Option<u64>,
    pub(crate) log_enabled: bool,
    pub(crate) notifier: Option<crate::event::Notifier>,
    pub(crate) log_verbosity: u8,
}

impl Config {
    pub fn read(path: &Path) -> Result<Self> {
        Settings::read(path)?.validate()
    }

    pub fn schedule(&self) -> Option<&Schedule> {
        self.schedule.as_ref()
    }

    pub fn source_ids(&self) -> &[String] {
        &self.sources
    }

    pub fn verbosity(&self) -> u8 {
        self.log_verbosity
    }

    pub fn with_verbosity(mut self, level: u8) -> Result<Self> {
        if level > 2 {
            return Err(Invalid("verbosity must be 0, 1 or 2".into()));
        }
        self.log_verbosity = level;
        Ok(self)
    }

    /// Reject the whole request before any I/O. Preserve configured order.
    pub fn select(&self, ids: &[String]) -> Result<Self> {
        if ids.is_empty() {
            return Err(Invalid("empty source selection".into()));
        }
        let mut requested = HashSet::new();
        for id in ids {
            if !self.sources.contains(id) {
                return Err(Invalid(format!("'{id}' is not listed in SOURCES")));
            }
            if !requested.insert(id) {
                return Err(Invalid(format!("duplicate source: {id}")));
            }
        }
        let mut selected = self.clone();
        selected.sources.retain(|id| requested.contains(id));
        Ok(selected)
    }

    pub fn preview(&self, id: &str) -> Result<Vec<String>> {
        let log = self.log_enabled.then(crate::plan::log_path).transpose()?;
        self.source(id)?
            .sync_plan(self.log_verbosity, log.as_deref())
    }
}

/// Separate syntax from validation so 'check' can warn about omitted settings first.
pub struct Settings {
    path: PathBuf,
    pub(crate) values: BTreeMap<String, String>,
}

impl Settings {
    /// Show only mynas settings, without comments or the separate rclone credentials.
    pub fn report(&self) -> Result<String> {
        let config = self.validate()?;
        let mut lines = vec![format!("# {}", self.path.display())];
        for (key, value) in &self.values {
            if key != "SOURCES" {
                lines.push(format!("{key}={value}"));
            }
        }
        lines.push("SOURCES=".into());
        lines.extend(config.source_ids().iter().map(|id| format!("    {id}")));
        for id in config.source_ids() {
            let path = config.directory.join(id).join("config.conf");
            lines.push(format!("\n# {id}/config.conf"));
            let source = Settings::read(&path)?;
            for key in [
                "OWNER",
                "SOURCE_PATH",
                "SOURCE_REMOTE",
                "NAS_REMOTE",
                "EXCLUDE_TEMPLATE",
            ] {
                if let Some(value) = source.values.get(key) {
                    lines.push(format!("{key}={value}"));
                }
            }
        }
        Ok(lines.join("\n"))
    }

    pub fn read(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path).map_err(|e| ConfigError::Io(path.into(), e))?;
        Self::parse(path, &text)
    }

    pub fn parse(path: &Path, text: &str) -> Result<Self> {
        let mut values = BTreeMap::new();
        let mut in_sources = false;
        let mut source_lines = Vec::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                if !in_sources {
                    return Err(Invalid(format!("not KEY=VALUE: '{raw}'")));
                }
                if !raw.starts_with([' ', '\t']) || line.contains(',') {
                    return Err(Invalid(
                        "SOURCES expects one indented ID per line without commas".into(),
                    ));
                }
                source_lines.push(line);
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            in_sources = key == "SOURCES" && value.is_empty();
            if key.is_empty() || key != key.to_uppercase() {
                return Err(Invalid(format!("key must be upper case: '{key}'")));
            }
            if values.insert(key.to_owned(), value.to_owned()).is_some() {
                return Err(Invalid(format!("duplicate key: {key}")));
            }
        }
        if !source_lines.is_empty() {
            values.insert("SOURCES".into(), source_lines.join(","));
        }
        Ok(Self {
            path: path.into(),
            values,
        })
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.values
            .get(key)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    pub(crate) fn require(&self, keys: &[&str]) -> Result<()> {
        let missing: Vec<_> = keys
            .iter()
            .copied()
            .filter(|k| self.get(k).is_none())
            .collect();
        if !missing.is_empty() {
            return Err(Invalid(format!(
                "missing keys in {}: {}",
                self.path.display(),
                missing.join(", ")
            )));
        }
        Ok(())
    }

    pub fn missing_optional(&self) -> Vec<&'static str> {
        TEMPLATE
            .lines()
            .map(str::trim)
            .filter(|s| !s.starts_with('#'))
            .filter_map(|s| s.split_once('=').map(|(key, _)| key.trim()))
            .filter(|key| {
                !REQUIRED.contains(key) && !SCHEDULE_KEYS.contains(key) && self.get(key).is_none()
            })
            .collect()
    }

    pub fn validate(&self) -> Result<Config> {
        self.require(&REQUIRED)?;
        for key in self.values.keys() {
            if !matches!(
                key.as_str(),
                "NAS_HOME"
                    | "SOURCES"
                    | "NAS_PRUNE_COUNT"
                    | "NAS_PRUNE_AGE"
                    | "LOG_ENABLED"
                    | "LOG_VERBOSITY"
            ) && !SCHEDULE_KEYS.contains(&key.as_str())
            {
                return Err(Invalid(format!("unknown setting: {key}")));
            }
        }
        let home = &self.values["NAS_HOME"];
        if home.contains([':', '\\']) || home.split('/').any(|s| s == "..") {
            return Err(Invalid("invalid NAS_HOME".into()));
        }
        let count = self
            .get("NAS_PRUNE_COUNT")
            .map(|v| {
                decimal(v)
                    .ok_or_else(|| Invalid("NAS_PRUNE_COUNT must be a non-negative integer".into()))
            })
            .transpose()?;
        let log_enabled = match self.get("LOG_ENABLED") {
            None => false,
            Some(s) if s.eq_ignore_ascii_case("false") => false,
            Some(s) if s.eq_ignore_ascii_case("true") => true,
            _ => return Err(Invalid("LOG_ENABLED must be true or false".into())),
        };
        let log_verbosity = match self.get("LOG_VERBOSITY") {
            Some("0") | None => 0,
            Some("1") => 1,
            Some("2") => 2,
            _ => return Err(Invalid("LOG_VERBOSITY must be 0, 1 or 2".into())),
        };
        let sources: Vec<_> = self.values["SOURCES"].split(',').map(str::trim).collect();
        for name in &sources {
            if !valid_id(name) {
                return Err(Invalid(format!(
                    "invalid SOURCES entry '{name}', expected device/name or cloud/name"
                )));
            }
        }
        if sources.iter().collect::<HashSet<_>>().len() != sources.len() {
            return Err(Invalid("duplicate entry in SOURCES".into()));
        }
        Ok(Config {
            schedule: Schedule::from_settings(self)
                .map_err(|e| ConfigError::Schedule(e.to_string()))?,
            directory: self.path.parent().unwrap_or(Path::new("")).into(),
            sources: sources.into_iter().map(str::to_owned).collect(),
            nas_home: home.clone(),
            nas_prune_count: count,
            nas_prune_age_days: self.get("NAS_PRUNE_AGE").map(age_days).transpose()?,
            log_enabled,
            notifier: None,
            log_verbosity,
        })
    }
}

pub(crate) fn valid_id(id: &str) -> bool {
    let Some(("device" | "cloud", name)) = id.split_once('/') else {
        return false;
    };
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

fn decimal(text: &str) -> Option<u64> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn age_days(text: &str) -> Result<u64> {
    for (unit, days) in [("d", 1), ("w", 7), ("mo", 30), ("yr", 365)] {
        if let Some(n) = text
            .strip_suffix(unit)
            .and_then(decimal)
            .and_then(|n| n.checked_mul(days))
        {
            return Ok(n);
        }
    }
    Err(Invalid(format!(
        "bad age: '{text}' (use e.g. 10d, 4w, 6mo, 3yr)"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: &str = "# demo\nNAS_HOME=home\nSOURCES=cloud/alice, device/mac-2\n";
    fn settings(extra: &str) -> Settings {
        Settings::parse(Path::new("config/mynas.conf"), &format!("{BASE}{extra}")).unwrap()
    }

    #[test]
    fn multiline_sources_keep_order_and_stop_at_the_next_setting() {
        let text = "SOURCES=\n    cloud/alice\n    # device/spare\n\n\tdevice/mac-2\nNAS_HOME=home";
        let raw = Settings::parse(Path::new("mynas.conf"), text).unwrap();
        let cfg = raw.validate().unwrap();
        assert_eq!(cfg.sources, ["cloud/alice", "device/mac-2"]);
        assert_eq!(cfg.nas_home, "home");
    }

    #[test]
    fn template_only_supplies_warning_order() {
        let raw = settings("LOG_VERBOSITY=\n");
        assert_eq!(
            raw.missing_optional(),
            [
                "NAS_PRUNE_COUNT",
                "NAS_PRUNE_AGE",
                "LOG_ENABLED",
                "LOG_VERBOSITY"
            ]
        );
        let cfg = raw.validate().unwrap();
        assert_eq!(cfg.sources, ["cloud/alice", "device/mac-2"]);
        assert_eq!((cfg.nas_prune_count, cfg.nas_prune_age_days), (None, None));
        assert!(!cfg.log_enabled);
        assert_eq!(cfg.log_verbosity, 0);
    }

    #[test]
    fn selection_is_atomic_and_ordered() {
        let cfg = settings("").validate().unwrap();
        let cloud = String::from("cloud/alice");
        let device = String::from("device/mac-2");
        assert!(cfg.select(&[]).is_err());
        assert!(
            cfg.select(&[cloud.clone(), "device/unknown".into()])
                .is_err()
        );
        assert!(cfg.select(&[device.clone(), device.clone()]).is_err());
        assert_eq!(
            cfg.select(&[device, cloud]).unwrap().source_ids(),
            cfg.source_ids()
        );
        assert!(settings("NAS_PRUNE_COUNTT=0").validate().is_err());
    }

    #[test]
    fn retention_is_checked() {
        for (age, days) in [("10d", 10), ("4w", 28), ("6mo", 180), ("3yr", 1095)] {
            let s = settings(&format!("NAS_PRUNE_COUNT=0\nNAS_PRUNE_AGE={age}"));
            let cfg = s.validate().unwrap();
            assert_eq!(cfg.nas_prune_count, Some(0));
            assert_eq!(cfg.nas_prune_age_days, Some(days));
        }
        for bad in [
            "NAS_PRUNE_COUNT=-1",
            "NAS_PRUNE_AGE=1y",
            "NAS_PRUNE_AGE=18446744073709551615yr",
            "LOG_ENABLED=yes",
            "LOG_VERBOSITY=01",
        ] {
            assert!(settings(bad).validate().is_err(), "{bad}");
        }
    }

    #[test]
    fn source_names_are_one_safe_component() {
        for id in [
            "device/",
            "cloud/../foo",
            "cloud/-bar",
            "cloud/name/sub",
            "device/ABC",
            "device/a_b",
            "other/name",
        ] {
            assert!(!valid_id(id), "{id}");
        }
    }
}

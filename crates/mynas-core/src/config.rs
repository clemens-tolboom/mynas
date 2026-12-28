//! Parse the main file and the per-source settings without contacting rclone.
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::{env, fmt, fs, io};

const REQUIRED: [&str; 2] = ["NAS_HOME_PREFIX", "SOURCES"];
const TEMPLATE: &str = include_str!("../../../config/dist.mynas.conf");

#[derive(Debug)]
pub enum ConfigError {
    Invalid(String),
    Io(PathBuf, io::Error),
    LocalTimeZone(jiff::Error),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => f.write_str(message),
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
            Self::Invalid(_) => None,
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

#[derive(Debug)]
pub struct Config {
    pub directory: PathBuf,
    pub sources: Vec<String>,
    pub nas_home_prefix: String,
    pub nas_prune_count: Option<u64>,
    pub nas_prune_age_days: Option<u64>,
    pub log_enabled: bool,
    pub log_verbosity: u8,
}

/// Separate syntax from validation so 'check' can warn about omitted settings first.
pub struct Settings {
    path: PathBuf,
    pub(crate) values: BTreeMap<String, String>,
}

impl Settings {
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
            .filter(|key| !REQUIRED.contains(key) && self.get(key).is_none())
            .collect()
    }

    pub fn validate(&self) -> Result<Config> {
        self.require(&REQUIRED)?;
        let prefix = &self.values["NAS_HOME_PREFIX"];
        if prefix.contains([':', '\\']) || prefix.split('/').any(|s| s == "..") {
            return Err(Invalid("invalid NAS_HOME_PREFIX".into()));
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
            directory: self.path.parent().unwrap_or(Path::new("")).into(),
            sources: sources.into_iter().map(str::to_owned).collect(),
            nas_home_prefix: prefix.clone(),
            nas_prune_count: count,
            nas_prune_age_days: self.get("NAS_PRUNE_AGE").map(age_days).transpose()?,
            log_enabled,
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
    const BASE: &str = "# demo\nNAS_HOME_PREFIX=homes\nSOURCES=cloud/alice, device/mac-2\n";
    fn settings(extra: &str) -> Settings {
        Settings::parse(Path::new("config/mynas.conf"), &format!("{BASE}{extra}")).unwrap()
    }

    #[test]
    fn multiline_sources_keep_order_and_stop_at_the_next_setting() {
        let text = "SOURCES=\n    cloud/alice\n    # device/spare\n\n\tdevice/mac-2\nNAS_HOME_PREFIX=homes";
        let raw = Settings::parse(Path::new("mynas.conf"), text).unwrap();
        let cfg = raw.validate().unwrap();
        assert_eq!(cfg.sources, ["cloud/alice", "device/mac-2"]);
        assert_eq!(cfg.nas_home_prefix, "homes");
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

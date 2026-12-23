//! Discover unlisted folders for display and validate explicitly selected sources.
use crate::config::{Config, ConfigError::*, Result, Settings, valid_id};
use std::path::{Path, PathBuf};
use std::{env, fs};

const FILES: [&str; 2] = ["config.conf", "excludes.txt"];

#[derive(Debug, Default)]
pub struct Discovery {
    pub inactive: Vec<String>,
    pub incomplete: Vec<(String, Vec<&'static str>)>,
}

fn entries(folder: &Path) -> Result<Vec<PathBuf>> {
    fs::read_dir(folder)
        .and_then(|entries| entries.map(|e| e.map(|e| e.path())).collect())
        .map_err(|e| Io(folder.into(), e))
}

impl Config {
    pub fn discover(&self) -> Result<Discovery> {
        let mut found = Discovery::default();
        for kind in ["device", "cloud"] {
            let root = self.directory.join(kind);
            if !root.is_dir() {
                continue;
            }
            let mut folders = entries(&root)?;
            folders.sort();
            for folder in folders {
                let Some(label) = folder.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                let id = format!("{kind}/{label}");
                if !valid_id(&id) || self.sources.contains(&id) || !folder.is_dir() {
                    continue;
                }
                let missing: Vec<_> = FILES
                    .into_iter()
                    .filter(|file| !folder.join(file).is_file())
                    .collect();
                if missing.is_empty() {
                    found.inactive.push(id);
                } else if entries(&folder)?.iter().any(|entry| {
                    entry
                        .file_name()
                        .is_some_and(|s| !s.to_string_lossy().starts_with('.'))
                }) {
                    found.incomplete.push((id, missing));
                }
            }
        }
        Ok(found)
    }

    /// Check membership before constructing a path from a CLI argument.
    pub fn source(&self, name: &str) -> Result<Source> {
        if !valid_id(name) || !self.sources.iter().any(|s| s == name) {
            return Err(Invalid(format!("'{name}' is not listed in SOURCES")));
        }
        let folder = self.directory.join(name);
        let path = folder.join(FILES[0]);
        let raw = Settings::read(&path)?;
        let local = name.starts_with("device/");
        let location = if local {
            "SOURCE_PATH"
        } else {
            "SOURCE_REMOTE"
        };
        let required = ["OWNER", "NAS_ACCOUNT", "NAS_REMOTE", location];
        raw.require(&required)?;
        let v = raw.values;
        let unknown: Vec<_> = v
            .keys()
            .map(String::as_str)
            .filter(|key| !(required.contains(key) || local && *key == "EXCLUDE_TEMPLATE"))
            .collect();
        if !unknown.is_empty() {
            return Err(Invalid(format!(
                "unexpected keys in {}: {}",
                path.display(),
                unknown.join(", ")
            )));
        }

        let mut excludes = Vec::new();
        if let Some(template) = v.get("EXCLUDE_TEMPLATE") {
            if !matches!(template.as_str(), "macos" | "linux" | "windows") {
                return Err(Invalid(
                    "EXCLUDE_TEMPLATE must be macos, linux or windows".into(),
                ));
            }
            excludes.push(
                self.directory
                    .join("templates")
                    .join(template)
                    .join(FILES[1]),
            );
        }
        excludes.push(folder.join(FILES[1]));

        let account = &v["NAS_ACCOUNT"];
        if !valid_account(account) {
            return Err(Invalid("NAS_ACCOUNT must be a single account name".into()));
        }
        let nas = &v["NAS_REMOTE"];
        check_remote("NAS_REMOTE", nas)?;
        let origin = if local {
            Origin::Device(device_path(&v[location])?)
        } else {
            let remote = &v[location];
            check_remote(location, remote)?;
            if remote == nas {
                return Err(Invalid(
                    "SOURCE_REMOTE and NAS_REMOTE must be different".into(),
                ));
            }
            Origin::Cloud(remote.clone())
        };
        let prefix = self.nas_home_prefix.trim_end_matches('/');
        Ok(Source {
            owner: v["OWNER"].clone(),
            origin,
            excludes,
            destination: format!("{nas}{prefix}/{account}/backups/{name}"),
        })
    }
}

fn valid_account(name: &str) -> bool {
    name.bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

fn check_remote(key: &str, remote: &str) -> Result<()> {
    if !remote.strip_suffix(':').is_some_and(valid_account) {
        return Err(Invalid(format!(
            "{key} must name an rclone remote ending in ':'"
        )));
    }
    Ok(())
}

fn device_path(value: &str) -> Result<PathBuf> {
    let path = Path::new(value);
    let path = if let Ok(relative) = path.strip_prefix("~") {
        env::home_dir()
            .ok_or_else(|| Invalid("invalid SOURCE_PATH: home directory unavailable".into()))?
            .join(relative)
    } else {
        path.to_owned()
    };
    if !path.is_absolute() {
        return Err(Invalid(
            "SOURCE_PATH must be absolute or start with ~".into(),
        ));
    }
    Ok(path.components().collect())
}

#[derive(Debug)]
pub enum Origin {
    Device(PathBuf),
    Cloud(String),
}

impl std::fmt::Display for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Device(path) => path.display().fmt(f),
            Self::Cloud(remote) => f.write_str(remote),
        }
    }
}

#[derive(Debug)]
pub struct Source {
    pub owner: String,
    pub origin: Origin,
    pub destination: String,
    pub excludes: Vec<PathBuf>,
}

impl Source {
    pub fn check_inputs(&self) -> Result<()> {
        if let Origin::Device(path) = &self.origin
            && !path.is_dir()
        {
            return Err(Invalid(format!("not a directory: {}", path.display())));
        }
        for file in &self.excludes {
            if !file.is_file() {
                return Err(Invalid(format!("exclude file missing: {}", file.display())));
            }
            fs::File::open(file).map_err(|e| Io(file.clone(), e))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_named_remotes() {
        for name in ["nas:", "_work:", "a-b.2:"] {
            check_remote("NAS_REMOTE", name).unwrap();
        }
        for name in ["x", ":", "a:b:", "-bad:", "nas:/other", "../dir:", "/abs"] {
            assert!(check_remote("NAS_REMOTE", name).is_err());
        }
    }

    #[test]
    fn device_paths() {
        assert!(device_path("relative").is_err());
        assert_eq!(
            device_path("~/dir/").unwrap(),
            env::home_dir().unwrap().join("dir")
        );
        assert_eq!(device_path("/tmp/./data/").unwrap(), Path::new("/tmp/data"));
    }
}

//! Build preview arguments. This module never executes them or opens a log.
use crate::config::{ConfigError::*, Result};
use crate::sources::{Origin, Source};
use std::path::{Path, PathBuf};
use std::{env, fs, io};

pub fn log_path() -> Result<PathBuf> {
    let home = || env::home_dir().ok_or_else(|| Invalid("cannot determine log directory".into()));
    let root = if cfg!(target_os = "macos") {
        home()?.join("Library/Logs")
    } else if let Some(state) = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        state
    } else {
        home()?.join(".local/state")
    };
    Ok(root.join("mynas/mynas.log"))
}

// Resolve symlinks in existing parents without creating the log or its directory.
fn resolve_log(path: &Path) -> Result<PathBuf> {
    for parent in path.ancestors() {
        match fs::canonicalize(parent) {
            Ok(base) => return Ok(base.join(path.strip_prefix(parent).expect("ancestor"))),
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(Io(parent.into(), err)),
        }
    }
    Err(Invalid(format!(
        "cannot resolve log path {}",
        path.display()
    )))
}

impl Source {
    pub fn sync_plan(&self, stamp: &str, verbosity: u8, log: Option<&Path>) -> Result<Vec<String>> {
        self.check_inputs()?;
        let mut args = vec![
            "rclone".into(),
            "sync".into(),
            self.origin.to_string(),
            format!("{}/current", self.destination),
            "--backup-dir".into(),
            format!("{}/versions/{stamp}", self.destination),
        ];
        for file in &self.excludes {
            args.extend(["--exclude-from".into(), file.display().to_string()]);
        }
        if let (Origin::Device(root), Some(log)) = (&self.origin, log) {
            let root = fs::canonicalize(root).map_err(|e| Io(root.clone(), e))?;
            if let Ok(rel) = resolve_log(log)?.strip_prefix(root) {
                args.extend(["--exclude".into(), format!("/{}", rel.display())]);
            }
        }
        args.push("--create-empty-src-dirs".into());
        if verbosity > 0 {
            args.push(if verbosity == 1 { "-v" } else { "-vv" }.into());
        }
        Ok(args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_clock_and_missing_log_directory() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let source = Source {
            owner: "alice".into(),
            origin: Origin::Device(root.into()),
            destination: "nas:homes/alice/backups/device/mac".into(),
            excludes: vec![root.join("Cargo.toml")],
        };
        let log = root.join("missing/logs/mynas.log");
        let args = source.sync_plan("20261223-123456", 3, Some(&log)).unwrap();
        assert_eq!(
            args[5],
            "nas:homes/alice/backups/device/mac/versions/20261223-123456"
        );
        assert_eq!(
            &args[8..],
            [
                "--exclude",
                "/missing/logs/mynas.log",
                "--create-empty-src-dirs",
                "-vv"
            ]
        );
        assert!(!log.exists());
    }
}

//! Synchronous librclone operations. Each request carries its own filters and backup directory.
use crate::Rclone;
use crate::plan::{SyncPlan, resolve_path};
use crate::sources::{Origin, Source};
use serde_json::json;
use std::path::{Component, Path};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

impl Rclone {
    /// Mirror one source, moving replaced and deleted files into this plan's version.
    /// No retention operations are performed.
    pub fn sync(&mut self, plan: &SyncPlan<'_>) -> Result<()> {
        plan.source.check_inputs()?;
        self.rpc(
            "sync/sync",
            &json!({
                "srcFs": plan.source.origin.to_string(),
                "dstFs": plan.current,
                "createEmptySrcDirs": true,
                "_config": {"BackupDir": plan.backup_dir},
                "_filter": {
                    "ExcludeFrom": plan.source.excludes,
                    "ExcludeRule": plan.log_exclude.as_slice(),
                },
            }),
        )?;
        Ok(())
    }

    fn exists(&mut self, root: &str, relative: &str) -> Result<bool> {
        let response = self.rpc(
            "operations/stat",
            &json!({
                "fs": root, "remote": relative, "opt":{"noModTime":true,"noMimeType":true}
            }),
        )?;
        match response.get("item") {
            Some(item) if item.is_null() => Ok(false),
            Some(item) if item.is_object() => Ok(true),
            _ => Err("operations/stat returned an invalid item".into()),
        }
    }

    pub fn list_versions(&mut self, source: &Source) -> Result<Vec<String>> {
        if !self.exists(&source.destination, "versions")? {
            return Ok(Vec::new());
        }
        let response = self.rpc(
            "operations/list",
            &json!({
                "fs":source.destination,"remote":"versions",
                "opt":{"dirsOnly":true,"noModTime":true,"noMimeType":true}
            }),
        )?;
        let entries = response["list"]
            .as_array()
            .ok_or("operations/list returned no list")?;
        let mut names = Vec::new();
        for entry in entries {
            let name = entry["Name"]
                .as_str()
                .ok_or("version directory has no name")?;
            if !matches!(name, "" | "." | "..") && !name.contains('/') {
                names.push(name.to_owned());
            }
        }
        names.sort();
        Ok(names)
    }

    /// Return the mirror first, then matching version directories oldest first.
    pub fn search(&mut self, source: &Source, path: &Path) -> Result<Vec<String>> {
        let relative = search_path(source, path)?;
        let mut hits = Vec::new();
        if self.exists(&source.destination, &format!("current/{relative}"))? {
            hits.push("current".into());
        }
        for stamp in self.list_versions(source)? {
            if self.exists(&source.destination, &format!("versions/{stamp}/{relative}"))? {
                hits.push(stamp);
            }
        }
        Ok(hits)
    }
}

fn search_path(source: &Source, path: &Path) -> Result<String> {
    if path.components().any(|part| part == Component::ParentDir) {
        return Err("give a path inside the source".into());
    }
    let relative = if path.is_absolute() {
        let Origin::Device(root) = &source.origin else {
            return Err("cloud searches require a source-relative path".into());
        };
        resolve_path(path)?
            .strip_prefix(root.canonicalize()?)
            .map_err(|_| format!("not inside {}: {}", root.display(), path.display()))?
            .to_owned()
    } else {
        path.to_owned()
    };
    let mut parts = Vec::new();
    for part in relative.components() {
        match part {
            Component::Normal(name) => {
                parts.push(name.to_str().ok_or("search path must be UTF-8")?)
            }
            Component::CurDir => continue,
            _ => return Err("give a path inside the source".into()),
        }
    }
    if parts.is_empty() {
        return Err("give a path inside the source".into());
    }
    Ok(parts.join("/"))
}

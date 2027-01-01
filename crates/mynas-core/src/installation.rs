//! Local installation identity. Never execute the other copy, even for --version.
use crate::release::version;
use std::cmp::Ordering;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub enum Installation {
    Installed,
    Other { order: Ordering, installed: String },
    Missing,
    Unknown,
}

impl Installation {
    pub fn current(running: &str) -> Self {
        let (Ok(exe), Some(home)) = (std::env::current_exe(), std::env::home_dir()) else {
            return Self::Unknown;
        };
        Self::inspect(&exe, &home.join(".local/bin/mynas"), running)
    }

    pub(crate) fn inspect(exe: &Path, installed: &Path, running: &str) -> Self {
        let path = match installed.canonicalize() {
            Ok(path) => path,
            Err(e) if e.kind() == io::ErrorKind::NotFound && !installed.is_symlink() => {
                return Self::Missing;
            }
            Err(_) => return Self::Unknown,
        };
        if exe.canonicalize().is_ok_and(|p| p == path) {
            return Self::Installed;
        }
        if !path.is_file() {
            return Self::Unknown;
        }
        let Some(installed) = installed_version(&path) else {
            return Self::Unknown;
        };
        match (version(running), version(&installed)) {
            (Some(a), Some(b)) => Self::Other {
                order: a.cmp(&b),
                installed,
            },
            _ => Self::Unknown,
        }
    }

    pub fn description(&self) -> String {
        match self {
            Self::Installed => "Installed".into(),
            Self::Missing => "No installation found".into(),
            Self::Unknown => "Cannot verify installation".into(),
            Self::Other { order, installed } => match order {
                Ordering::Equal => "Other copy, same version".into(),
                Ordering::Greater => format!("Newer than installed {installed}"),
                Ordering::Less => format!("Older than installed {installed}"),
            },
        }
    }
}

fn installed_version(path: &Path) -> Option<String> {
    // App Mode links to the bundled CLI. Prefer its small, packaged Info.plist.
    if path.ends_with("mynas.app/Contents/MacOS/mynas")
        && let Ok(info) = std::fs::read_to_string(path.parent()?.parent()?.join("Info.plist"))
        && let Some(v) = crate::release::app_version(&info)
        && version(v).is_some()
    {
        return Some(v.into());
    }
    // Standalone releases carry their literal first --version line. Bound the
    // search and retain enough overlap for a line crossing a chunk boundary.
    let mut file = File::open(path).ok()?.take(128 * 1024 * 1024);
    let mut buf = vec![0; 256 * 1024];
    let mut kept = 0;
    let marker = memchr::memmem::Finder::new(b"mynas-cli ");
    loop {
        let read = file.read(&mut buf[kept..]).ok()?;
        if read == 0 {
            return None;
        }
        let len = kept + read;
        for offset in marker.find_iter(&buf[..len]) {
            let tail = &buf[offset + marker.needle().len()..len.min(offset + 64)];
            if let Some(end) = memchr::memchr(b'\n', tail)
                && let Ok(v) = std::str::from_utf8(&tail[..end])
                && version(v).is_some()
            {
                return Some(v.to_owned());
            }
        }
        kept = len.min(64);
        buf.copy_within(len - kept..len, 0);
    }
}

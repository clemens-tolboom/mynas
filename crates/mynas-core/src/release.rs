//! Offline release expectations. A supplied manifest can select versions only,
//! never executable names, file paths or whether a component is required.
use crate::{LIBRCLONE_PIN, VERSION};
use serde_json::{Value, json};
use std::path::Path;
use std::{env, fs};

const REQUIRED: &[&str] = &["mynas-cli", "mynas-core", "librclone"];
const OPTIONAL: &[&str] = if cfg!(target_os = "macos") {
    &["mynas.app", "MyNas.spoon"]
} else {
    &[]
};

pub fn manifest() -> Value {
    let mut components = json!({});
    for &name in REQUIRED.iter().chain(OPTIONAL) {
        let version = match name {
            "librclone" => LIBRCLONE_PIN,
            "MyNas.spoon" => "1.0.2",
            _ => VERSION,
        };
        components[name] = json!({"required": REQUIRED.contains(&name), "version": version});
    }
    json!({"schema": 1, "os": env::consts::OS, "arch": env::consts::ARCH, "components": components})
}

fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
    let mut result = [0; 3];
    for part in &mut result {
        let digits = parts.next()?;
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *part = digits.parse().ok()?;
    }
    parts.next().is_none().then_some(result)
}

fn validate(doc: &Value) -> Result<(), &'static str> {
    if doc["schema"] != 1 {
        return Err("unsupported manifest schema");
    }
    if doc["os"] != env::consts::OS || doc["arch"] != env::consts::ARCH {
        return Err("incompatible platform");
    }
    let entries = doc["components"].as_object().ok_or("missing components")?;
    if entries.len() != REQUIRED.len() + OPTIONAL.len() {
        return Err("unexpected component list");
    }
    for &name in REQUIRED.iter().chain(OPTIONAL) {
        let entry = &doc["components"][name];
        if entry["required"] != REQUIRED.contains(&name)
            || entry["version"].as_str().and_then(version).is_none()
        {
            return Err("invalid component requirement");
        }
    }
    if entries["mynas-cli"]["version"] != entries["mynas-core"]["version"] {
        return Err("CLI and core release versions must match");
    }
    Ok(())
}

pub(crate) fn load(path: Option<&Path>) -> Result<Value, &'static str> {
    let Some(path) = path else {
        return Ok(manifest());
    };
    if !path.is_file() {
        return Err("missing manifest file");
    }
    let data = fs::read(path).map_err(|_| "unreadable manifest")?;
    let doc = serde_json::from_slice(&data).map_err(|_| "invalid manifest JSON")?;
    validate(&doc)?;
    Ok(doc)
}

#[derive(Debug)]
pub struct Comparison {
    pub required: bool,
    pub status: &'static str,
    pub expected: String,
    pub actual: Option<String>,
}

fn compare(name: &str, expected: &str, actual: Option<&str>) -> &'static str {
    let Some(actual) = actual else {
        return "missing";
    };
    let (Some(a), Some(e)) = (version(actual), version(expected)) else {
        return "incompatible";
    };
    if a == e {
        return "current";
    }
    if name == "librclone" || a[..2] != e[..2] {
        return "incompatible";
    }
    if a < e { "outdated" } else { "newer" }
}

fn spoon_version(text: &str) -> Option<&str> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if key.trim() != "version" {
            return None;
        }
        value
            .trim()
            .trim_end_matches(',')
            .trim()
            .strip_prefix('"')?
            .strip_suffix('"')
    })
}

fn app_version(text: &str) -> Option<&str> {
    let (_, value) = text.split_once("<key>CFBundleShortVersionString</key>")?;
    Some(
        value
            .trim_start()
            .strip_prefix("<string>")?
            .split_once("</string>")?
            .0,
    )
}

// Read only metadata in the locations supported by our macOS packages.
fn optional_version(name: &str) -> Option<String> {
    let home = env::home_dir()?;
    let (path, parse): (_, fn(&str) -> Option<&str>) = match name {
        "MyNas.spoon" => (
            home.join(".hammerspoon/Spoons/MyNas.spoon/init.lua"),
            spoon_version,
        ),
        "mynas.app" => {
            let local = home.join("Applications/mynas.app");
            let app = if local.exists() {
                local
            } else {
                "/Applications/mynas.app".into()
            };
            (app.join("Contents/Info.plist"), app_version)
        }
        _ => return None,
    };
    if !path.exists() {
        return None;
    }
    if !path.is_file() {
        return Some("unknown".into());
    }
    let data = fs::read_to_string(path).ok();
    Some(
        data.as_deref()
            .and_then(parse)
            .filter(|s| version(s).is_some())
            .unwrap_or("unknown")
            .into(),
    )
}

pub(crate) fn comparisons<'a>(
    doc: &'a Value,
    cli: &'a str,
) -> impl Iterator<Item = (&'static str, Comparison)> + 'a {
    REQUIRED.iter().chain(OPTIONAL).map(move |&name| {
        let expected = doc["components"][name]["version"]
            .as_str()
            .expect("validated version");
        let actual = match name {
            "mynas-cli" => Some(cli.to_owned()),
            "mynas-core" => Some(VERSION.to_owned()),
            "librclone" => cfg!(feature = "librclone").then(|| LIBRCLONE_PIN.to_owned()),
            _ => optional_version(name),
        };
        let status = compare(name, expected, actual.as_deref());
        (
            name,
            Comparison {
                required: REQUIRED.contains(&name),
                status,
                expected: expected.to_owned(),
                actual,
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_rules() {
        assert_eq!(compare("mynas-cli", "0.1.10", Some("0.1.9")), "outdated");
        assert_eq!(compare("mynas-core", "0.1.9", Some("0.1.10")), "newer");
        assert_eq!(compare("mynas-cli", "0.2.0", Some("0.1.9")), "incompatible");
        assert_eq!(
            compare("librclone", "v1.76.1", Some("v1.76.0")),
            "incompatible"
        );
        assert_eq!(compare("mynas.app", "0.1.9", None), "missing");
        assert_eq!(
            compare("MyNas.spoon", "1.0.2", Some("unknown")),
            "incompatible"
        );
        let mut doc = manifest();
        validate(&doc).unwrap();
        doc["components"]["librclone"]["required"] = json!(false);
        assert!(validate(&doc).is_err());
    }

    #[test]
    fn packaged_metadata() {
        let spoon = include_str!("../../../macos/hammerspoon/MyNas.spoon/init.lua");
        assert_eq!(spoon_version(spoon), Some("1.0.2"));
        if cfg!(target_os = "macos") {
            assert_eq!(
                manifest()["components"]["MyNas.spoon"]["version"],
                spoon_version(spoon).unwrap()
            );
        }
        assert_eq!(
            app_version("<key>CFBundleShortVersionString</key>\n\t<string>0.1.9</string>"),
            Some("0.1.9")
        );
    }
}

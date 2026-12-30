//! Observe only the default route. The core decides whether it is allowed.
use mynas_core::schedule::Network;
use std::process::Command;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn output(program: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()?;
    if !out.status.success() {
        return Err(format!("{program}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8(out.stdout)?)
}

#[cfg(target_os = "macos")]
pub fn current() -> Result<Network> {
    let route = output("/sbin/route", &["-n", "get", "default"])?;
    let Some(dev) = route
        .lines()
        .find_map(|s| s.trim().strip_prefix("interface: "))
    else {
        return Ok(Network::Unknown);
    };
    let ports = output("/usr/sbin/networksetup", &["-listallhardwareports"])?;
    let mut kind = "";
    for line in ports.lines() {
        if let Some(port) = line.strip_prefix("Hardware Port: ") {
            kind = port;
        }
        if line.strip_prefix("Device: ") != Some(dev) {
            continue;
        }
        if kind.contains("Ethernet") {
            return Ok(Network::Ethernet);
        }
        if kind == "Wi-Fi" {
            let info = output("/usr/sbin/ipconfig", &["getsummary", dev])?;
            if let Some(ssid) = info
                .lines()
                .find_map(|s| s.trim_start().strip_prefix("SSID : "))
                && ssid != "<redacted>"
                && !ssid.is_empty()
            {
                return Ok(Network::Wifi(ssid.to_owned()));
            }
        }
        break;
    }
    Ok(Network::Unknown)
}

#[cfg(target_os = "linux")]
pub fn current() -> Result<Network> {
    let routes = output("ip", &["-4", "route", "show", "default"])?;
    let mut words = routes.split_whitespace();
    let Some(dev) = words.find(|s| *s == "dev").and_then(|_| words.next()) else {
        return Ok(Network::Unknown);
    };
    let kind = output("nmcli", &["-g", "GENERAL.TYPE", "device", "show", dev])?;
    match kind.trim() {
        "ethernet" => Ok(Network::Ethernet),
        "wifi" => {
            let list = output(
                "nmcli",
                &[
                    "-t",
                    "-e",
                    "no",
                    "-f",
                    "IN-USE,SSID",
                    "device",
                    "wifi",
                    "list",
                    "ifname",
                    dev,
                    "--rescan",
                    "no",
                ],
            )?;
            Ok(list
                .lines()
                .find_map(|s| s.strip_prefix("*:"))
                .map_or(Network::Unknown, |s| Network::Wifi(s.into())))
        }
        _ => Ok(Network::Unknown),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn current() -> Result<Network> {
    Ok(Network::Unknown)
}

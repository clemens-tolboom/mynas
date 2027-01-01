//! Notification delivery is independent of the event log.
use mynas_core::event::Event;
use std::io;
use std::process::{Command, Stdio};

#[cfg(any(target_os = "macos", test))]
fn query(event: Event<'_>) -> String {
    use Event::*;
    match event {
        ScheduleStarted => "schedule".into(),
        NetworkAccepted => "connected".into(),
        NetworkBlocked => "network".into(),
        NasAccessible => "accessible".into(),
        NasFailed => "nas".into(),
        ScheduleFailed => "error".into(),
        Busy => "busy".into(),
        Locked => "locked".into(),
        Idle => "idle".into(),
        Preview(n) => format!("preview&count={n}"),
        PreviewFailed => "preview_failed".into(),
        Checked(n) => format!("check&count={n}"),
        Due(n) => format!("due&count={n}"),
        BackupStarted(n) => format!("running&count={n}"),
        // Source IDs are validated ASCII device/name or cloud/name values.
        SourceStarted(name) => format!("source_start&source={name}"),
        SourceFinished { name, ok, seconds } => {
            let status = if ok { "source_done" } else { "source_failed" };
            format!("{status}&source={name}&seconds={seconds}")
        }
        BackupFinished { count, ok, seconds } => {
            let status = if count == ok { "done" } else { "failed" };
            format!("{status}&count={count}&ok={ok}&seconds={seconds}")
        }
    }
}

#[cfg(target_os = "macos")]
fn provider(event: Event<'_>) -> Option<Command> {
    let spoon = std::env::home_dir()?.join(".hammerspoon/Spoons/MyNas.spoon/init.lua");
    if !spoon.is_file() {
        return None;
    }
    let mut cmd = Command::new("/usr/bin/open");
    cmd.args(["--background", "-b", "org.hammerspoon.Hammerspoon"])
        .arg(format!("hammerspoon://mynas?event={}", query(event)));
    Some(cmd)
}

#[cfg(target_os = "linux")]
fn provider(event: Event<'_>) -> Option<Command> {
    std::env::var_os("DBUS_SESSION_BUS_ADDRESS")
        .or_else(|| std::env::var_os("DISPLAY"))
        .or_else(|| std::env::var_os("WAYLAND_DISPLAY"))?;
    let mut cmd = Command::new("notify-send");
    cmd.args(["--app-name=MyNas", "MyNas"])
        .arg(event.to_string());
    Some(cmd)
}

#[cfg(target_os = "android")]
fn provider(event: Event<'_>) -> Option<Command> {
    std::env::var_os("TERMUX_VERSION")?;
    let mut cmd = Command::new("termux-notification");
    cmd.args(["--title", "MyNas", "--content"])
        .arg(event.to_string());
    Some(cmd)
}

#[cfg(target_os = "windows")]
fn provider(event: Event<'_>) -> Option<Command> {
    // The Windows installer must register the MyNas AppUserModelID.
    // Keep event text out of both the PowerShell source and the XML template.
    let mut cmd = Command::new("powershell.exe");
    cmd.env("MYNAS_EVENT", event.to_string())
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(r#"
            $ErrorActionPreference = 'Stop'
            $manager = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType=WindowsRuntime]
            $xml = $manager::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02)
            $lines = $xml.GetElementsByTagName('text')
            $lines.Item(0).InnerText = 'MyNas'
            $lines.Item(1).InnerText = $env:MYNAS_EVENT
            $toast = [Windows.UI.Notifications.ToastNotification, Windows.UI.Notifications, ContentType=WindowsRuntime]::new($xml)
            $manager::CreateToastNotifier('MyNas').Show($toast)
        "#);
    Some(cmd)
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "linux",
    target_os = "android",
    target_os = "windows"
)))]
fn provider(_: Event<'_>) -> Option<Command> {
    None
}

pub fn send(event: Event<'_>) -> io::Result<()> {
    let Some(mut cmd) = provider(event) else {
        return Ok(());
    };
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).spawn()?;
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() >= std::time::Duration::from_secs(5) {
            child.kill()?;
            child.wait()?;
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "notification timed out",
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{:?}: {status}",
            cmd.get_program()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_and_session_urls() {
        assert_eq!(
            query(Event::SourceStarted("device/mac")),
            "source_start&source=device/mac"
        );
        assert_eq!(
            query(Event::SourceFinished {
                name: "cloud/drive",
                ok: false,
                seconds: 70
            }),
            "source_failed&source=cloud/drive&seconds=70"
        );
        assert_eq!(
            query(Event::BackupFinished {
                count: 2,
                ok: 1,
                seconds: 75
            }),
            "failed&count=2&ok=1&seconds=75"
        );
    }
}

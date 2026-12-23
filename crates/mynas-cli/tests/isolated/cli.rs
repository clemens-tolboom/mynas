//! Run the production CLI with a private home, local aliases and an empty PATH.
use super::{Fixture, Result, aliases};
use std::fs;
use std::path::Path;
use std::process::Command;

impl Fixture {
    pub(super) fn isolated(&self, program: &Path) -> Command {
        let root = &self.0;
        let mut command = Command::new(program);
        command
            .current_dir(root)
            .env_clear()
            .env("HOME", root)
            .env("XDG_CONFIG_HOME", root)
            .env("XDG_STATE_HOME", root.join("state"))
            .env("RCLONE_CONFIG", root.join("selected.conf"));
        command
    }

    pub(super) fn command(&self, args: &[&str], expected: i32) -> Result<String> {
        assert_eq!(
            fs::read_to_string(self.0.join("selected.conf"))?,
            aliases(&self.0)
        );
        let output = self
            .isolated(Path::new(env!("CARGO_BIN_EXE_mynas")))
            .args(["--config", "mynas.conf"])
            .args(args)
            .env("PATH", self.0.join("bin"))
            .output()?;
        assert_eq!(output.status.code(), Some(expected), "{args:?}: {output:?}");
        if args == ["backup", "--all"] && expected == 1 {
            let err = String::from_utf8_lossy(&output.stderr);
            assert!(err.contains("device/test: sync/sync failed"), "{err}");
            assert!(err.ends_with("failed sources: device/test\n"), "{err}");
        }
        if args.contains(&"-vv") {
            let err = String::from_utf8_lossy(&output.stderr);
            assert!(err.contains("device/test: list versions finished"), "{err}");
        }
        Ok(String::from_utf8(output.stdout)?)
    }
}

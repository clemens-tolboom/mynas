import importlib.util
import json
import os
import subprocess
import tempfile
import time
import unittest
from argparse import Namespace
from contextlib import redirect_stderr, redirect_stdout
from datetime import datetime
from io import StringIO
from pathlib import Path
from unittest.mock import call, patch

SCRIPT = Path(__file__).with_name("mynas-schedule.py")
TEMPLATE = SCRIPT.parent.parent / "config/dist.schedules.env"
spec = importlib.util.spec_from_file_location("mynas_schedule", SCRIPT)
schedule = importlib.util.module_from_spec(spec)
spec.loader.exec_module(schedule)
TEST_CONFIG = SCRIPT.parent.parent / "test.schedules.env"


def parse_defaults(argv):
    return schedule.parse_args(["--config", str(TEMPLATE), *argv])


def backup_result(*rows, code=0):
    sources = [
        {
            "source": name,
            "status": status,
            "stop": datetime.fromtimestamp(stop).astimezone().isoformat(),
        }
        for name, status, stop in rows
    ]
    return Namespace(returncode=code, stdout=json.dumps({"id": "test", "sources": sources}))


class SettingsTests(unittest.TestCase):
    def test_checkout_and_standalone(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            home = root / "settings"
            runtime = home / "mynas/schedules.env"
            runtime.parent.mkdir(parents=True)
            runtime.write_text(TEMPLATE.read_text().replace("DEVICE_HOURS=1", "DEVICE_HOURS=3"))
            (root / "config").mkdir()
            (root / "config/dist.schedules.env").write_text("invalid")
            (root / ".schedule.env").write_text("invalid")
            local = root / "dev.schedules.env"
            local.write_text(TEST_CONFIG.read_text().replace("STATIONARY=false", "STATIONARY=true"))
            with patch.dict(os.environ, XDG_CONFIG_HOME=str(home)):
                for script in (root / "bin/schedule.py", root / "standalone/schedule.py"):
                    with patch.object(schedule, "__file__", str(script)):
                        args = schedule.parse_args([])
                        self.assertEqual(args.config, runtime)
                        self.assertEqual(args.device_hours, 3)
                args = schedule.parse_args(["--no-stationary", "--config", str(local)])
                self.assertFalse(args.stationary)
                self.assertEqual(args.device_hours, 1)
                self.assertEqual(args.mynas, str(root / "fixtures/schedule-mynas.py"))
                local.write_text("DEVICE_HOURS=2")
                with self.assertRaisesRegex(ValueError, "missing"):
                    schedule.parse_args(["--config", str(local)])

    def test_missing_config(self):
        with (
            tempfile.TemporaryDirectory() as folder,
            patch.dict(os.environ, XDG_CONFIG_HOME=folder),
        ):
            with redirect_stderr(StringIO()) as log, self.assertRaises(SystemExit):
                schedule.parse_args([])
            self.assertIn("config/dist.schedules.env", log.getvalue())
            self.assertIn("--config", log.getvalue())

    def test_offline_fixture(self):
        with tempfile.TemporaryDirectory() as folder:
            result = subprocess.run(
                [str(SCRIPT.resolve()), "--config", str(TEST_CONFIG.resolve()), "--dry-run"],
                cwd=folder,
                env={
                    **os.environ,
                    "HOME": folder,
                    "XDG_STATE_HOME": folder,
                    "XDG_CONFIG_HOME": folder,
                },
                capture_output=True,
                text=True,
                check=True,
            )
            self.assertIn("Preview only: device/test-device", result.stdout)
            self.assertIn("Preview only: cloud/test-cloud", result.stdout)
            self.assertFalse((Path(folder) / "mynas").exists())

    def test_no_automatic_run_or_invalid_boolean(self):
        with tempfile.TemporaryDirectory() as folder:
            local = Path(folder) / "dev.schedules.env"
            for value in ("RUN=true", "STATIONARY=maybe", "SSID=", 'NAS_PROBE_PATH="oops'):
                local.write_text(TEMPLATE.read_text() + "\n" + value)
                with self.assertRaises(ValueError):
                    schedule.parse_args(["--config", str(local)])


class NotificationTests(unittest.TestCase):
    @patch("sys.platform", "darwin")
    @patch("subprocess.run")
    def test_only_installed_spoon_enables_notifications(self, run):
        with (
            tempfile.TemporaryDirectory() as folder,
            patch.object(Path, "home", return_value=Path(folder)),
        ):
            config = Path(folder) / ".hammerspoon"
            config.mkdir()
            (config / "mynas_notify.lua").touch()
            schedule.notify("idle")
            run.assert_not_called()
            spoon = config / "Spoons/MyNas.spoon/init.lua"
            spoon.parent.mkdir(parents=True)
            spoon.touch()
            schedule.notify("idle")
            run.assert_called_once()
            self.assertEqual(run.call_args.args[0][-1], "hammerspoon://mynas?event=idle")

    @patch("sys.platform", "darwin")
    @patch.object(Path, "is_file", return_value=True)
    @patch("subprocess.run")
    def test_url_and_unavailable_handler(self, run, installed):
        schedule.notify("done", count=2, ok=2, seconds=17)
        self.assertEqual(
            run.call_args.args[0],
            [
                "/usr/bin/open",
                "-g",
                "-b",
                "org.hammerspoon.Hammerspoon",
                "hammerspoon://mynas?event=done&count=2&ok=2&seconds=17",
            ],
        )
        run.side_effect = subprocess.TimeoutExpired("open", 3)
        with redirect_stderr(StringIO()) as log:
            schedule.notify("idle")
        self.assertIn("[WARN]", log.getvalue())
        run.reset_mock()
        installed.return_value = False
        schedule.notify("idle")
        installed.return_value = True
        with patch("sys.platform", "linux"):
            schedule.notify("idle")
        run.assert_not_called()


class ScheduleTests(unittest.TestCase):
    def setUp(self):
        notifier = patch.object(schedule, "notify")
        self.notify = notifier.start()
        self.addCleanup(notifier.stop)

    @patch("sys.platform", "darwin")
    @patch.object(schedule, "mac_network", return_value=(False, "macOS hid the Wi-Fi name"))
    @patch("subprocess.run")
    def test_blocked_run_reports_effective_settings(self, run, network):
        with tempfile.TemporaryDirectory() as folder:
            args = schedule.parse_args(
                ["--run", "--cloud-hours", "8", "--config", str(TEST_CONFIG)]
            )
            with redirect_stdout(StringIO()) as log:
                self.assertEqual(schedule.check_once(args, Path(folder)), 0)
            lines = log.getvalue()
            self.assertIn(f"Scheduler config: {TEST_CONFIG.absolute()}", lines)
            self.assertIn("device 1h, cloud 8h", lines)
            self.assertIn("STATIONARY=false allows Ethernet or Wi-Fi 'Test Wi-Fi'", lines)
            self.assertIn("No NAS probe or backups started", lines)
            self.notify.assert_called_once_with("network")
            network.assert_called_once_with("Test Wi-Fi")
            run.assert_not_called()

    @patch.object(schedule, "output")
    def test_linux_network(self, output):
        for kind, active, expected in [
            ("ethernet", "", True),
            ("wifi", "*:Daemos", True),
            ("wifi", "*:Guest\n:Daemos", False),
            ("wifi", "*:Daemos-Guest", False),
            ("tun", "", False),
        ]:
            with self.subTest(active=active, kind=kind):
                output.side_effect = ["default via 10.0.0.1 dev net0", kind, active]
                self.assertEqual(schedule.linux_network("Daemos")[0], expected)

    @patch.object(schedule, "output")
    def test_mac_network(self, output):
        for kind, name, expected in [
            ("Ethernet", "", True),
            ("Wi-Fi", "<redacted>", False),
            ("Wi-Fi", "Daemos", True),
            ("Wi-Fi", "Other", False),
        ]:
            output.side_effect = [
                "  interface: en1",
                f"Hardware Port: {kind}\nDevice: en1",
                f"  SSID : {name}",
            ]
            self.assertEqual(schedule.mac_network("Daemos")[0], expected)

    def test_scheduler_and_transfer_locks(self):
        with tempfile.TemporaryDirectory() as folder:
            state = Path(folder)
            path = state / "schedule.lock"
            with path.open("a") as first, path.open("a") as second:
                self.assertTrue(schedule.try_lock(first))
                self.assertFalse(schedule.try_lock(second))
                self.assertTrue(schedule.backup_available(state))
            with path.open("a") as next_run:
                self.assertTrue(schedule.try_lock(next_run))
            with (state / "transfer.lock").open("a") as transfer:
                self.assertTrue(schedule.try_lock(transfer))
                self.assertFalse(schedule.backup_available(state))
            self.assertTrue(schedule.backup_available(state))

    @patch("subprocess.run", return_value=Namespace(returncode=75, stdout=""))
    def test_manual_transfer_wins_race(self, run):
        with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryFile() as lock:
            stamp = Path(folder) / "stamp"
            args = parse_defaults(["--run"])
            with redirect_stdout(StringIO()) as log:
                self.assertEqual(schedule.run_sources(args, [("device/test", stamp)], lock), 0)
            self.notify.assert_called_with("busy")
            self.assertIn("[SKIP]", log.getvalue())
            self.assertFalse(stamp.exists())

    @patch.object(schedule, "active_sources", return_value=["device/test"])
    @patch("sys.platform", "darwin")
    @patch.object(schedule, "mac_network")
    @patch.object(schedule, "backup_available")
    @patch.object(schedule, "nas_readable")
    @patch("subprocess.run")
    def test_stationary(self, run, probe, available, network, sources):
        args = parse_defaults(["--stationary", "--nas-probe-path", "test:home", "--mynas", "mynas"])
        with tempfile.TemporaryDirectory() as folder:
            state = Path(folder)
            available.return_value = True
            probe.return_value = True
            schedule.check_once(args, state)
            self.notify.assert_called_once_with("check", count=1)
            probe.assert_called_once_with("test:home")
            run.assert_not_called()

            args.run = True
            probe.return_value = False
            self.assertEqual(schedule.check_once(args, state), 1)
            probe.return_value = True
            available.return_value = False
            schedule.check_once(args, state)
            run.assert_not_called()

            available.return_value = True
            run.return_value = backup_result(("device/test", "OK", time.time()))
            schedule.check_once(args, state)
            schedule.check_once(args, state)
            run.assert_called_once()
            self.assertEqual(
                run.call_args.args[0], ["mynas", "backup", "--source", "device/test", "--json"]
            )
            self.notify.assert_called_with("idle")
            self.assertIn(call("done", count=1, ok=1, seconds=0), self.notify.call_args_list)
            network.assert_not_called()

    @patch.object(schedule, "active_sources", return_value=["device/test"])
    @patch("sys.platform", "linux")
    @patch.object(schedule, "linux_network")
    @patch.object(schedule, "output", return_value="")
    @patch("subprocess.run")
    def test_only_success_resets_timer(self, run, output, network, sources):
        args = parse_defaults(["--mynas", "mynas"])
        with tempfile.TemporaryDirectory() as folder:
            state = Path(folder)
            stamp = state / "scheduled-success-device-test"
            network.return_value = False, "Guest"
            run.return_value.returncode = 0
            schedule.check_once(args, state)
            self.assertEqual(run.call_args.args[0][:2], ["rclone", "lsd"])
            run.reset_mock()
            args.run = True
            schedule.check_once(args, state)
            run.assert_not_called()

            args.run = False
            network.return_value = True, "Daemos"
            run.return_value.returncode = 0
            schedule.check_once(args, state)
            self.assertEqual(run.call_count, 1)
            self.assertEqual(run.call_args.args[0][:2], ["rclone", "lsd"])
            self.assertFalse(stamp.exists())

            args.run = True
            run.side_effect = [
                Namespace(returncode=1),
                Namespace(returncode=0),
                backup_result(("device/test", "FAILED", time.time()), code=7),
                Namespace(returncode=0),
                backup_result(("device/test", "OK", time.time())),
            ]
            self.assertEqual(schedule.check_once(args, state), 1)
            self.assertEqual(schedule.check_once(args, state), 7)
            self.assertFalse(stamp.exists())
            self.assertEqual(schedule.check_once(args, state), 0)
            self.assertEqual(
                run.call_args.args[0], ["mynas", "backup", "--source", "device/test", "--json"]
            )
            self.assertTrue(stamp.exists())
            run.reset_mock()
            schedule.check_once(args, state)
            run.assert_not_called()

    @patch.object(
        schedule,
        "output",
        return_value=(
            "Backups\n  device/mac\n  cloud/docs\n  device/old (inactive)\n"
            "warning cloud/bad: missing config"
        ),
    )
    @patch("subprocess.run")
    def test_offline_preview(self, run, output):
        args = parse_defaults(["--dry-run", "--mynas", "mynas"])
        run.return_value.returncode = 0
        with tempfile.TemporaryDirectory() as folder:
            state = Path(folder) / "absent"
            self.assertEqual(schedule.check_once(args, state), 0)
            self.assertFalse(state.exists())
            self.notify.assert_called_once_with("preview", count=2)
            output.assert_called_once_with("mynas", "list")
            run.assert_called_once_with(
                ["mynas", "backup", "--source", "device/mac", "--source", "cloud/docs", "--dry-run"]
            )

    @patch("subprocess.run")
    def test_bad_session_leaves_timers_unchanged(self, run):
        args = parse_defaults(["--run"])
        with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryFile() as lock:
            stamp = Path(folder) / "stamp"
            ok = ("device/test", "OK", time.time())
            for response in (
                Namespace(returncode=0, stdout="bad json"),
                backup_result(ok, ok),
                backup_result(ok, ("cloud/unexpected", "OK", time.time())),
                backup_result(),
            ):
                run.return_value = response
                self.assertEqual(schedule.run_sources(args, [("device/test", stamp)], lock), 1)
                self.assertFalse(stamp.exists())

    @patch.object(
        schedule, "active_sources", return_value=["device/mac", "cloud/docs", "cloud/mail"]
    )
    @patch.object(schedule, "nas_readable", return_value=True)
    @patch.object(schedule, "backup_available", return_value=True)
    @patch("subprocess.run")
    def test_independent_intervals_and_retry(self, run, available, probe, sources):
        args = parse_defaults(["--stationary", "--run"])
        with tempfile.TemporaryDirectory() as folder:
            state = Path(folder)
            now = int(time.time())
            run.return_value = backup_result(
                ("device/mac", "OK", now - 60),
                ("cloud/docs", "FAILED", now - 30),
                ("cloud/mail", "OK", now),
                code=7,
            )
            with patch.object(schedule.time, "monotonic", side_effect=[100, 172]):
                self.assertEqual(schedule.check_once(args, state), 7)
            self.assertEqual(
                self.notify.call_args_list,
                [call("running", count=3), call("failed", count=3, ok=2, seconds=72)],
            )
            run.assert_called_once()
            self.assertEqual(
                run.call_args.args[0],
                [
                    args.mynas,
                    "backup",
                    "--source",
                    "device/mac",
                    "--source",
                    "cloud/docs",
                    "--source",
                    "cloud/mail",
                    "--json",
                ],
            )
            self.assertEqual((state / "scheduled-success-device-mac").stat().st_mtime, now - 60)

            def due():
                return [source for source, stamp in schedule.due_sources(args, state)]

            self.assertEqual(due(), ["cloud/docs"])
            with patch.object(schedule.time, "time", return_value=time.time() + 3601):
                self.assertEqual(due(), ["device/mac", "cloud/docs"])
                args.device_hours, args.cloud_hours = 2, 1
                self.assertEqual(due(), ["cloud/docs", "cloud/mail"])

    @patch.object(schedule, "active_sources", return_value=["device/mac", "cloud/docs"])
    def test_previous_all_success(self, sources):
        with tempfile.TemporaryDirectory() as folder:
            state = Path(folder)
            previous = state / "scheduled-success"
            previous.touch()
            earlier = time.time() - 3601
            os.utime(previous, (earlier, earlier))
            due = schedule.due_sources(parse_defaults([]), state)
            self.assertEqual([source for source, stamp in due], ["device/mac"])


if __name__ == "__main__":
    unittest.main()

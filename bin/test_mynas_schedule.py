import importlib.util
import os
import tempfile
import time
import unittest
from argparse import Namespace
from pathlib import Path
from unittest.mock import patch

SCRIPT = Path(__file__).with_name("mynas-schedule.py")
TEMPLATE = SCRIPT.parent.parent / "config/dist.schedules.env"
spec = importlib.util.spec_from_file_location("mynas_schedule", SCRIPT)
schedule = importlib.util.module_from_spec(spec)
spec.loader.exec_module(schedule)


def parse_defaults(argv):
    return schedule.parse_args(argv, paths=[TEMPLATE])


class SettingsTests(unittest.TestCase):
    def test_checkout_and_standalone(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            template = root / "config/dist.schedules.env"
            template.parent.mkdir()
            template.write_text(TEMPLATE.read_text())
            home = root / "settings"
            runtime = home / "mynas/schedules.env"
            runtime.parent.mkdir(parents=True)
            runtime.write_text(template.read_text().replace("DEVICE_HOURS=1", "DEVICE_HOURS=3"))
            script = root / "bin/mynas-schedule.py"
            local = root / ".schedule.env"
            self.assertEqual(schedule.settings_files(script, home), [template, runtime])
            local.write_text(
                'SSID="Test Wi-Fi"\nSTATIONARY=true\nMYNAS=./bin/test\nCLOUD_HOURS=6\n'
            )
            paths = schedule.settings_files(script, home)
            self.assertEqual(paths, [template, local])
            args = schedule.parse_args([], paths)
            self.assertEqual((args.device_hours, args.cloud_hours), (1, 6))
            self.assertTrue(args.stationary)
            self.assertEqual(args.ssid, "Test Wi-Fi")
            self.assertEqual(args.mynas, str(root / "bin/test"))
            args = schedule.parse_args(["--no-stationary", "--cloud-hours", "8"], paths)
            self.assertFalse(args.stationary)
            self.assertEqual(args.cloud_hours, 8)
            paths = schedule.settings_files(root / "standalone/mynas-schedule.py", home)
            self.assertEqual(paths, [runtime])
            self.assertEqual(schedule.parse_args([], paths).device_hours, 3)

    def test_no_automatic_run_or_invalid_boolean(self):
        with tempfile.TemporaryDirectory() as folder:
            local = Path(folder) / ".schedule.env"
            for value in ("RUN=true", "STATIONARY=maybe", "SSID=", 'NAS_PROBE_PATH="oops'):
                local.write_text(value)
                with self.assertRaises(ValueError):
                    schedule.parse_args([], [TEMPLATE, local])


class ScheduleTests(unittest.TestCase):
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

    @patch.object(schedule, "output", return_value="")
    def test_lock_and_manual_backup(self, output):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "lock"
            with path.open("a") as first, path.open("a") as second:
                self.assertTrue(schedule.backup_available(first))
                self.assertFalse(schedule.backup_available(second))
            output.return_value = "/opt/bin/mynas backup --all"
            with path.open("a") as lock:
                self.assertFalse(schedule.backup_available(lock))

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
            run.return_value.returncode = 0
            schedule.check_once(args, state)
            schedule.check_once(args, state)
            run.assert_called_once()
            self.assertEqual(run.call_args.args[0], ["mynas", "backup", "--source", "device/test"])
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
            run.side_effect = [Namespace(returncode=n) for n in (1, 0, 7, 0, 0)]
            self.assertEqual(schedule.check_once(args, state), 1)
            self.assertEqual(schedule.check_once(args, state), 7)
            self.assertFalse(stamp.exists())
            self.assertEqual(schedule.check_once(args, state), 0)
            self.assertEqual(run.call_args.args[0], ["mynas", "backup", "--source", "device/test"])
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
            output.assert_called_once_with("mynas", "list")
            self.assertEqual(
                [call.args[0] for call in run.call_args_list],
                [
                    ["mynas", "backup", "--source", source, "--dry-run"]
                    for source in ("device/mac", "cloud/docs")
                ],
            )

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
            run.side_effect = [Namespace(returncode=n) for n in (0, 7, 0)]
            self.assertEqual(schedule.check_once(args, state), 7)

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

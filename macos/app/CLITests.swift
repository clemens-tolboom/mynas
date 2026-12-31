import Foundation

@main
struct CLITests {
    static func main() throws {
        let files = FileManager.default
        let home = files.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try files.createDirectory(at: home, withIntermediateDirectories: false)
        defer { try? files.removeItem(at: home) }
        let source = home.appendingPathComponent("source files")
        let config = home.appendingPathComponent("my 'settings' $(exit 1) & $HOME.conf")
        let binary = URL(fileURLWithPath: CommandLine.arguments[1])
        let example = binary.deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Resources/Example/mynas.conf")
        let destination = home.appendingPathComponent("nas/home/backups/cloud/test/current/note")
        let remotes = home.appendingPathComponent("rclone.conf")
        let profile = home.appendingPathComponent("cloud/test")
        for dir in [source, profile, home.appendingPathComponent("nas/home")] {
            try files.createDirectory(at: dir, withIntermediateDirectories: true)
        }
        let note = Data("temporary backup".utf8)
        try note.write(to: source.appendingPathComponent("note"))
        let settings = """
        NAS_HOME=home
        SOURCES=cloud/test
        LOG_ENABLED=true
        SCHEDULE_STATIONARY=true
        SCHEDULE_SSID=Test
        SCHEDULE_NAS_PROBE_PATH=nas:home
        SCHEDULE_DEVICE_HOURS=1
        SCHEDULE_CLOUD_HOURS=24
        """
        try Data(settings.utf8).write(to: config)
        let pointer = ConfigPointer(file: home.appendingPathComponent("Library/Application Support/mynas/preview.json"),
                                    home: home)
        try Data("OWNER=Test\nNAS_REMOTE=nas:\nSOURCE_REMOTE=photos:\n".utf8)
            .write(to: profile.appendingPathComponent("config.conf"))
        try Data().write(to: profile.appendingPathComponent("excludes.txt"))
        try Data("[nas]\ntype=alias\nremote=\(home.path)/nas\n[photos]\ntype=alias\nremote=\(source.path)\n".utf8)
            .write(to: remotes)
        let cli = CLI(executable: binary, example: example,
                      environment: ["HOME": home.path, "RCLONE_CONFIG": remotes.path,
                                    "XDG_STATE_HOME": home.path + "/state", "PATH": ""])
        for report in Report.allCases {
            let result = try cli.report(report, config: config)
            precondition(result.success, result.text)
            if report == .plan { precondition(result.text.contains("rclone sync"), result.text) }
            if report == .check { precondition(result.text.contains("ok      cloud/test"), result.text) }
        }
        do {
            _ = try cli.backupCommand(.scheduled, config: example)
            preconditionFailure("Allowed a live example backup")
        } catch CocoaError.fileReadNoPermission {}
        precondition(!files.fileExists(atPath: destination.path))
        func launch(_ backup: CLI.Backup, expected: Int32 = 0) throws {
            let command = try cli.backupCommand(backup, config: config)
            precondition(CLI.terminalArguments(command) == ["--background", "--hide", "-a", "Terminal", command.path])
            let process = Process()
            process.executableURL = command
            process.environment = cli.environment
            try process.run()
            process.waitUntilExit()
            precondition(process.terminationStatus == expected)
            precondition(files.isExecutableFile(atPath: command.path))
        }
        try pointer.save(example)
        try launch(.force, expected: 2)
        try files.createDirectory(at: pointer.defaultURL.deletingLastPathComponent(), withIntermediateDirectories: true)
        try files.copyItem(at: config, to: pointer.defaultURL)
        try files.createSymbolicLink(at: pointer.defaultURL.deletingLastPathComponent().appendingPathComponent("cloud"),
                                     withDestinationURL: home.appendingPathComponent("cloud"))
        try pointer.save(pointer.defaultURL)
        try launch(.scheduled)
        let first = try Data(contentsOf: destination)
        precondition(first == note)
        try pointer.save(config)
        let changed = Data("updated local backup".utf8)
        try changed.write(to: source.appendingPathComponent("note"))
        try launch(.scheduled)
        let skipped = try Data(contentsOf: destination)
        precondition(skipped == note)
        try launch(.force)
        let forced = try Data(contentsOf: destination)
        precondition(forced == changed)
        for report in [Report.latest, .history] {
            let result = try cli.report(report, config: config)
            precondition(result.success && result.text.contains("1 succeeded"), result.text)
            if report == .history { precondition(result.text.hasPrefix("Session"), result.text) }
        }
        print("App reports and isolated backup passed")
    }
}

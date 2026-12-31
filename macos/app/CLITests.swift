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
        let example = home.appendingPathComponent("example.conf")
        let destination = home.appendingPathComponent("nas/home/backups/cloud/test/current/note")
        let remotes = home.appendingPathComponent("rclone.conf")
        let profile = home.appendingPathComponent("cloud/test")
        for dir in [source, profile, home.appendingPathComponent("nas")] {
            try files.createDirectory(at: dir, withIntermediateDirectories: true)
        }
        let note = Data("temporary backup".utf8)
        try note.write(to: source.appendingPathComponent("note"))
        try Data("NAS_HOME=home\nSOURCES=cloud/test\nLOG_ENABLED=true\n".utf8).write(to: config)
        try files.copyItem(at: config, to: example)
        try Data("OWNER=Test\nNAS_REMOTE=nas:\nSOURCE_REMOTE=photos:\n".utf8)
            .write(to: profile.appendingPathComponent("config.conf"))
        try Data().write(to: profile.appendingPathComponent("excludes.txt"))
        try Data("[nas]\ntype=alias\nremote=\(home.path)/nas\n[photos]\ntype=alias\nremote=\(source.path)\n".utf8)
            .write(to: remotes)
        let cli = CLI(executable: URL(fileURLWithPath: CommandLine.arguments[1]), example: example,
                      environment: ["HOME": home.path, "RCLONE_CONFIG": remotes.path,
                                    "XDG_STATE_HOME": home.path + "/state", "PATH": ""])
        for report in Report.allCases {
            let result = try cli.report(report, config: config)
            precondition(result.success, result.text)
        }
        do {
            _ = try cli.backupCommand(config: example)
            preconditionFailure("Allowed a live example backup")
        } catch CocoaError.fileReadNoPermission {}
        precondition(!files.fileExists(atPath: destination.path))
        let command = try cli.backupCommand(config: config)
        precondition(CLI.terminalArguments(command) == ["--background", "--hide", "-a", "Terminal", command.path])
        let process = Process()
        process.executableURL = command
        process.environment = cli.environment
        try process.run()
        process.waitUntilExit()
        precondition(process.terminationStatus == 0)
        precondition(!files.fileExists(atPath: command.deletingLastPathComponent().path))
        let copy = try Data(contentsOf: destination)
        precondition(copy == note)
        for report in [Report.latest, .history] {
            let result = try cli.report(report, config: config)
            precondition(result.success && result.text.contains("1 succeeded"), result.text)
        }
        print("App reports and isolated backup passed")
    }
}

import Foundation

enum Report: String, CaseIterable {
    case latest = "Latest backup"
    case history = "History"
    case config = "Configuration"
    case doctor = "Diagnostics"
    case check = "Check settings"
    case plan = "Backup plan"

    var usesLog: Bool { self == .latest || self == .history }

    var commandName: String {
        switch self {
        case .latest: "Backup Report"
        case .history: "History"
        case .config: "Configuration"
        case .doctor: "Diagnostics"
        case .check: "Check Settings"
        case .plan: "Backup Plan"
        }
    }
}

struct CLI {
    let executable: URL
    let example: URL
    var environment: [String: String]? = nil

    struct Result {
        let success: Bool
        let text: String
    }

    enum Backup: String {
        case scheduled = "Backup"
        case force = "Force Backup"
    }

    private func command(_ name: String) -> URL {
        executable.deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Resources/Commands/\(name).command")
    }

    func report(_ report: Report, config: URL) throws -> Result {
        let result = try run(command(report.commandName), [config.path])
        // The window already shows its own installation status.
        let lines = result.text.split(separator: "\n", maxSplits: 1, omittingEmptySubsequences: false)
        guard let first = lines.first, first.hasPrefix("MyNas "), first.contains(" · ") else { return result }
        return Result(success: result.success, text: lines.count == 2 ? String(lines[1]) : "")
    }

    func backupCommand(_ backup: Backup, config: URL) throws -> URL {
        guard config.resolvingSymlinksInPath().path != example.resolvingSymlinksInPath().path else {
            throw CocoaError(.fileReadNoPermission)
        }
        let script = command(backup.rawValue)
        guard FileManager.default.isExecutableFile(atPath: script.path) else {
            throw CocoaError(.fileReadNoSuchFile, userInfo: [NSFilePathErrorKey: script.path])
        }
        return script
    }

    func openBackup(_ backup: Backup, config: URL) throws {
        guard try ConfigPointer.standard.read().path == config.path else {
            throw NSError(domain: "MyNas.Config", code: 1, userInfo: [
                NSLocalizedDescriptionKey: "The saved configuration changed. Refresh before backing up."
            ])
        }
        let script = try backupCommand(backup, config: config)
        let result = try run(URL(fileURLWithPath: "/usr/bin/open"), Self.terminalArguments(script))
        if !result.success {
            throw NSError(domain: "MyNas.Terminal", code: 1, userInfo: [
                NSLocalizedDescriptionKey: result.text.isEmpty ? "Could not open Apple Terminal." : result.text
            ])
        }
    }

    static func terminalArguments(_ command: URL) -> [String] {
        ["--background", "--hide", "-a", "Terminal", command.path]
    }

    private func run(_ program: URL, _ arguments: [String]) throws -> Result {
        let process = Process()
        process.executableURL = program
        if let environment { process.environment = environment }
        process.arguments = arguments
        process.standardInput = FileHandle.nullDevice
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = pipe
        try process.run()
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        return Result(success: process.terminationStatus == 0,
                      text: String(decoding: data, as: UTF8.self).trimmingCharacters(in: .newlines))
    }
}

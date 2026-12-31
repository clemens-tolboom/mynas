import AppKit

enum Report: String, CaseIterable {
    case latest = "Latest backup"
    case history = "History"
    case config = "Configuration"
    case doctor = "Diagnostics"
    case check = "Check settings"
    case plan = "Backup plan"

    var arguments: [String] {
        switch self {
        case .latest: ["summary"]
        case .history: ["summary", "--list"]
        case .config: ["config"]
        case .doctor: ["doctor"]
        case .check: ["check"]
        case .plan: ["backup", "--dry-run", "--all"]
        }
    }

    var usesLog: Bool { self == .latest || self == .history }
}

struct CLI {
    let executable: URL
    let example: URL
    var environment: [String: String]? = nil

    struct Result {
        let success: Bool
        let text: String
    }

    func report(_ report: Report, config: URL) throws -> Result {
        try run(report.arguments, config: config)
    }

    func backupCommand(config: URL) throws -> URL {
        guard config.resolvingSymlinksInPath().path != example.resolvingSymlinksInPath().path else {
            throw CocoaError(.fileReadNoPermission)
        }
        func quote(_ path: String) -> String {
            "'" + path.replacingOccurrences(of: "'", with: "'\\''") + "'"
        }
        let files = FileManager.default
        let directory = files.temporaryDirectory.appendingPathComponent("MyNas-\(UUID().uuidString)")
        try files.createDirectory(at: directory, withIntermediateDirectories: false,
                                  attributes: [.posixPermissions: 0o700])
        let command = directory.appendingPathComponent("MyNas Backup.command")
        let script = """
        #!/bin/sh
        /bin/rm -f "$0" || exit 1
        /bin/rmdir \(quote(directory.path))
        exec \(quote(executable.path)) --config \(quote(config.path)) backup --all

        """
        do {
            try Data(script.utf8).write(to: command, options: .withoutOverwriting)
            try files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: command.path)
            return command
        } catch {
            try? files.removeItem(at: directory)
            throw error
        }
    }

    @MainActor
    func openBackup(config: URL) async throws {
        let command = try backupCommand(config: config)
        let terminal = URL(fileURLWithPath: "/System/Applications/Utilities/Terminal.app")
        do {
            // Wait only for Launch Services to accept the document.
            _ = try await NSWorkspace.shared.open([command], withApplicationAt: terminal,
                                                  configuration: NSWorkspace.OpenConfiguration())
        } catch {
            try? FileManager.default.removeItem(at: command.deletingLastPathComponent())
            throw error
        }
    }

    private func run(_ arguments: [String], config: URL) throws -> Result {
        let process = Process()
        process.executableURL = executable
        if let environment { process.environment = environment }
        process.arguments = ["--config", config.path] + arguments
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

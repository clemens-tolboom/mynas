import Foundation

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

    func backup(config: URL) throws -> Result {
        guard config.resolvingSymlinksInPath().path != example.resolvingSymlinksInPath().path else {
            throw CocoaError(.fileReadNoPermission)
        }
        return try run(["backup", "--all"], config: config)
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

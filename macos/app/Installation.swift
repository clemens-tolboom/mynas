import Foundation

struct Installation {
    enum Startup: Equatable {
        case installed
        case other(String)
        case different(String)
        case blocked

        var message: String {
            switch self {
            case .installed: "Installed"
            case .other(let text), .different(let text): text
            case .blocked: "Move mynas.app to ~/Applications/mynas.app and reopen it."
            }
        }
    }

    /// Check location before opening settings or invoking the bundled CLI.
    func startup(version: String) -> Startup {
        let installed = home.resolvingSymlinksInPath().appendingPathComponent("Applications/mynas.app")
        let current = bundle.resolvingSymlinksInPath()
        if current.path == installed.path { return .installed }

        var parent = current.deletingLastPathComponent()
        while parent.path != "/" {
            if parent.lastPathComponent == "dist" {
                let root = parent.deletingLastPathComponent()
                let markers = ["pixi.toml", "Cargo.toml", "crates/mynas-cli/Cargo.toml", "macos/app/Mynas.swift"]
                if markers.allSatisfy({ (try? fileType(root.appendingPathComponent($0))) == .typeRegular }) {
                    return compare(version, with: installed)
                }
            }
            parent.deleteLastPathComponent()
        }
        return .blocked
    }

    private func compare(_ version: String, with installed: URL) -> Startup {
        guard files.fileExists(atPath: installed.path) else { return .other("No installation found") }
        guard installed.resolvingSymlinksInPath().path == installed.path,
              let info = try? Data(contentsOf: installed.appendingPathComponent("Contents/Info.plist")),
              let plist = try? PropertyListSerialization.propertyList(from: info, format: nil) as? [String: Any],
              let other = plist["CFBundleShortVersionString"] as? String,
              [version, other].allSatisfy({ $0.wholeMatch(of: #/[0-9]+\.[0-9]+\.[0-9]+/#) != nil }) else {
            return .other("Cannot verify installation")
        }
        switch version.compare(other, options: .numeric) {
        case .orderedSame: return .other("Other copy, same version")
        case .orderedAscending: return .different("Older than installed \(other)")
        case .orderedDescending: return .different("Newer than installed \(other)")
        }
    }

    enum Component: CaseIterable {
        case cli, spoon
        var destination: String {
            self == .cli ? ".local/bin/mynas" : ".hammerspoon/Spoons/MyNas.spoon"
        }
        var source: String {
            self == .cli ? "Contents/MacOS/mynas" : "Contents/Resources/MyNas.spoon"
        }
    }

    enum Mode: String { case app = "App", standalone = "CLI", missing = "Missing", stale = "Needs repair" }
    enum Action: String {
        case app = "Use App mode", standalone = "Use CLI mode", update = "Update CLI installation"
    }

    struct Problem: LocalizedError {
        let message: String
        init(_ message: String) { self.message = message }
        var errorDescription: String? { message }
    }

    let home: URL
    let bundle: URL
    private var files: FileManager { .default }

    private func destination(_ part: Component) -> URL {
        home.appendingPathComponent(part.destination, isDirectory: false)
    }

    private func source(_ part: Component) -> URL {
        bundle.appendingPathComponent(part.source, isDirectory: false)
    }

    // Reject redirected parents, including dangling links that could escape the user's home.
    private func checkParents(_ path: URL) throws {
        var parent = path.deletingLastPathComponent()
        while parent.path != home.path {
            guard parent.path.hasPrefix(home.path + "/") else { throw Problem("Outside your home folder.") }
            if let type = try fileType(parent), type != .typeDirectory {
                throw Problem("Expected a local folder at \(parent.path).")
            }
            parent.deleteLastPathComponent()
        }
    }

    private func fileType(_ path: URL) throws -> FileAttributeType? {
        do {
            return try files.attributesOfItem(atPath: path.path)[.type] as? FileAttributeType
        } catch CocoaError.fileReadNoSuchFile { return nil }
    }

    func mode(_ part: Component) throws -> Mode {
        let path = destination(part)
        try checkParents(path)
        guard let type = try fileType(path) else { return .missing }
        if type == .typeSymbolicLink {
            let link = try files.destinationOfSymbolicLink(atPath: path.path)
            let target = URL(fileURLWithPath: link, relativeTo: path.deletingLastPathComponent()).standardizedFileURL
            if target.path == source(part).path && files.fileExists(atPath: target.path) { return .app }
            if target.path.hasSuffix("/mynas.app/" + part.source) { return .stale }
        } else if part == .cli && type == .typeRegular && files.isExecutableFile(atPath: path.path) {
            return .standalone
        } else if part == .spoon, type == .typeDirectory,
                    (try fileType(path.appendingPathComponent("init.lua"))) == .typeRegular {
            return .standalone
        }
        throw Problem("Unrecognized installation at \(path.path). Move it aside first.")
    }

    private func version(_ part: Component, at path: URL) throws -> String {
        let value: String
        if part == .cli {
            let process = Process()
            process.executableURL = path
            process.arguments = ["--version"]
            let pipe = Pipe()
            process.standardOutput = pipe
            try process.run()
            let output = pipe.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
            guard process.terminationStatus == 0,
                  let line = String(decoding: output, as: UTF8.self).split(separator: "\n").first,
                  line.hasPrefix("mynas-cli ") else { throw Problem("Cannot identify \(path.path).") }
            value = String(line.dropFirst("mynas-cli ".count))
        } else {
            let lua = try String(contentsOf: path.appendingPathComponent("init.lua"), encoding: .utf8)
            guard let match = lua.firstMatch(of: #/(?m)^\s*version\s*=\s*"([^"]+)"/#) else {
                throw Problem("Cannot identify \(path.path).")
            }
            value = String(match.1)
        }
        let numbers = value.split(separator: ".", omittingEmptySubsequences: false)
        guard numbers.count == 3, numbers.allSatisfy({ UInt32($0) != nil }) else {
            throw Problem("Unknown version at \(path.path).")
        }
        return value
    }

    /// Missing Spoons are opt-in. Existing Spoons follow conversions, including broken app links.
    func apply(_ action: Action, installSpoon: Bool = false) throws -> URL? {
        if action == .app {
            guard bundle.path == home.appendingPathComponent("Applications/mynas.app").path,
                  try fileType(bundle) == .typeDirectory else {
                throw Problem("Move mynas.app to ~/Applications and reopen it to use App mode.")
            }
            try checkParents(bundle)
        }
        if action == .update, (try mode(.cli)) != .standalone {
            throw Problem("Update requires a standalone CLI installation.")
        }

        var changes: [(Component, Mode)] = []
        for part in Component.allCases {
            let current = try mode(part)
            if part == .spoon && current == .missing && !installSpoon { continue }
            if action == .update && current != .standalone { continue }
            if action == .app && current == .app { continue }
            if action == .standalone && current == .standalone { continue }
            let available = try version(part, at: source(part))
            if current == .standalone {
                let installed = try version(part, at: destination(part))
                let order = installed.compare(available, options: .numeric)
                if action == .update && order != .orderedAscending { continue }
                if order == .orderedDescending {
                    throw Problem("Installed \(part.destination) \(installed) is newer than \(available).")
                }
            }
            changes.append((part, current))
        }
        guard !changes.isEmpty else { return nil }

        let backup = home.appendingPathComponent("Library/Application Support/mynas/Backups/\(UUID().uuidString)")
        try checkParents(backup)
        var originals: [(URL, URL)] = []
        var installed: [URL] = []
        do {
            for (part, current) in changes {
                let path = destination(part)
                let parent = path.deletingLastPathComponent()
                try files.createDirectory(at: parent, withIntermediateDirectories: true)
                let stage = parent.appendingPathComponent(".mynas-\(UUID().uuidString)")
                defer { try? files.removeItem(at: stage) }
                if action == .app {
                    try files.createSymbolicLink(atPath: stage.path, withDestinationPath: source(part).path)
                } else {
                    try files.copyItem(at: source(part), to: stage)
                }
                guard try mode(part) == current else { throw Problem("Installation changed. Try again.") }
                if current != .missing {
                    try files.createDirectory(at: backup, withIntermediateDirectories: true)
                    let saved = backup.appendingPathComponent(path.lastPathComponent)
                    try files.moveItem(at: path, to: saved)
                    originals.append((saved, path))
                }
                try files.moveItem(at: stage, to: path)
                installed.append(path)
            }
        } catch {
            let failure = error
            do {
                for path in installed.reversed() { try files.removeItem(at: path) }
                for (saved, path) in originals.reversed() { try files.moveItem(at: saved, to: path) }
            } catch {
                throw Problem("\(failure.localizedDescription) Restore failed. Check \(backup.path). \(error.localizedDescription)")
            }
            throw failure
        }
        return originals.isEmpty ? nil : backup
    }
}

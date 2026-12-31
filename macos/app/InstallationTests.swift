import Foundation

@main
struct InstallationTests {
    static func main() throws {
        let files = FileManager.default
        let home = files.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let app = home.appendingPathComponent("Applications/mynas.app")
        let manager = Installation(home: home, bundle: app)
        let cli = home.appendingPathComponent(".local/bin/mynas")
        let spoon = home.appendingPathComponent(".hammerspoon/Spoons/MyNas.spoon")
        let binary = app.appendingPathComponent("Contents/MacOS/mynas")
        let lua = app.appendingPathComponent("Contents/Resources/MyNas.spoon/init.lua")
        func write(_ path: URL, _ text: String) throws {
            try files.createDirectory(at: path.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data(text.utf8).write(to: path, options: .atomic)
        }
        func release(_ version: String) throws {
            try write(binary, "#!/bin/sh\necho mynas-cli \(version)\n")
            try files.setAttributes([.posixPermissions: 0o755], ofItemAtPath: binary.path)
            try write(lua, "  version = \"\(version)\",")
        }
        func check(_ condition: @autoclosure () throws -> Bool, line: UInt = #line) throws {
            let passed = try condition()
            precondition(passed, "Failed at line \(line)")
        }
        func reject(_ action: () throws -> URL?) throws {
            do {
                _ = try action()
                preconditionFailure("Expected refusal")
            } catch is Installation.Problem {}
        }
        try release("0.1.9")
        defer { try? files.removeItem(at: home) }
        let config = home.appendingPathComponent(".config/mynas/mynas.conf")
        try write(config, "preserve")
        try reject { try Installation(home: home, bundle: home).apply(.app) }
        try check(try manager.apply(.app) == nil)
        try check(try manager.mode(.cli) == .app)
        try check(try manager.mode(.spoon) == .missing)
        _ = try manager.apply(.app, installSpoon: true)
        try check(try manager.mode(.spoon) == .app)
        try reject { try manager.apply(.update) }
        _ = try manager.apply(.standalone)
        try files.removeItem(at: app)
        try check(try manager.mode(.cli) == .standalone)
        try check(try manager.mode(.spoon) == .standalone)
        try release("0.1.10")
        let backup = try manager.apply(.update)!
        try check(files.contentsEqual(atPath: cli.path, andPath: binary.path))
        try check(files.contentsEqual(atPath: spoon.appendingPathComponent("init.lua").path, andPath: lua.path))
        try check(try String(contentsOf: backup.appendingPathComponent("mynas"), encoding: .utf8).contains("0.1.9"))
        try check(try manager.apply(.update) == nil)
        try release("0.1.8")
        try check(try manager.apply(.update) == nil)
        try reject { try manager.apply(.app) }
        try release("0.1.10")
        _ = try manager.apply(.app)
        try check(try manager.mode(.cli) == .app)
        try check(try manager.mode(.spoon) == .app)
        try files.removeItem(at: spoon)
        try files.createSymbolicLink(atPath: spoon.path, withDestinationPath: "/old/mynas.app/Contents/Resources/MyNas.spoon")
        try check(try manager.mode(.spoon) == .stale)
        _ = try manager.apply(.app)
        try check(try manager.mode(.spoon) == .app)
        try files.removeItem(at: spoon)
        try files.createSymbolicLink(at: spoon, withDestinationURL: config)
        try reject { try manager.apply(.standalone) }
        try check(try manager.mode(.cli) == .app)
        try check(try String(contentsOf: config, encoding: .utf8) == "preserve")
        try files.removeItem(at: spoon.deletingLastPathComponent())
        try files.createSymbolicLink(at: spoon.deletingLastPathComponent(), withDestinationURL: home)
        try reject { try manager.apply(.app, installSpoon: true) }
        print("Installation checks passed")
    }
}

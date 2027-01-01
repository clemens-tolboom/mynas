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
        try check(manager.startup(version: "0.1.9") == .installed)
        let project = home.appendingPathComponent("source tree")
        let development = project.appendingPathComponent("dist/nested/mynas.app")
        let dev = Installation(home: home, bundle: development)
        try files.createDirectory(at: development, withIntermediateDirectories: true)
        try check(dev.startup(version: "0.1.9") == .blocked)
        for marker in ["pixi.toml", "Cargo.toml", "crates/mynas-cli/Cargo.toml", "macos/app/Mynas.swift"] {
            try write(project.appendingPathComponent(marker), "")
        }
        try check(dev.startup(version: "0.1.9") == .other("Cannot verify installation"))
        let plist = app.appendingPathComponent("Contents/Info.plist")
        try PropertyListSerialization.data(fromPropertyList: ["CFBundleShortVersionString": "0.1.9"],
                                           format: .xml, options: 0).write(to: plist)
        try check(dev.startup(version: "0.1.9") == .other("Other copy, same version"))
        try check(dev.startup(version: "0.1.10") == .different("Newer than installed 0.1.9"))
        try check(dev.startup(version: "0.1.8") == .different("Older than installed 0.1.9"))
        for path in ["Downloads/mynas.app", "Applications/renamed.app", "dist/mynas.app"] {
            let other = home.appendingPathComponent(path)
            try files.createDirectory(at: other, withIntermediateDirectories: true)
            try check(Installation(home: home, bundle: other).startup(version: "0.1.9") == .blocked)
        }
        let link = project.appendingPathComponent("dist/redirect.app")
        try files.createSymbolicLink(at: link, withDestinationURL: home.appendingPathComponent("Downloads/mynas.app"))
        try check(Installation(home: home, bundle: link).startup(version: "0.1.9") == .blocked)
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
        try check(dev.startup(version: "0.1.9") == .other("No installation found"))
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

import Foundation

/// The app and its bundled commands share this selection. The CLI owns its own default lookup.
struct ConfigPointer {
    let file: URL
    let home: URL

    static let standard = ConfigPointer(
        file: URL.applicationSupportDirectory.appendingPathComponent("mynas/preview.json"),
        home: FileManager.default.homeDirectoryForCurrentUser
    )
    static let defaultPath = "~/.config/mynas/mynas.conf"

    private struct Settings: Codable {
        let configPath: String
    }

    var defaultURL: URL {
        home.appendingPathComponent(String(Self.defaultPath.dropFirst(2)))
    }

    func read() throws -> URL {
        let data: Data
        do {
            data = try Data(contentsOf: file)
        } catch CocoaError.fileReadNoSuchFile {
            try save(defaultURL)
            return defaultURL
        }
        let path = try JSONDecoder().decode(Settings.self, from: data).configPath
        if path.hasPrefix("~/") {
            return home.appendingPathComponent(String(path.dropFirst(2)))
        }
        guard path.hasPrefix("/") else { throw CocoaError(.fileReadInvalidFileName) }
        return URL(fileURLWithPath: path)
    }

    func save(_ config: URL) throws {
        let path = config == defaultURL ? Self.defaultPath : config.path
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .withoutEscapingSlashes]
        let data = try encoder.encode(Settings(configPath: path))
        try FileManager.default.createDirectory(
            at: file.deletingLastPathComponent(), withIntermediateDirectories: true
        )
        try data.write(to: file, options: .atomic)
    }
}

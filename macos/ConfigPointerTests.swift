import Foundation

@main
struct ConfigPointerTests {
    static func main() throws {
        let manager = FileManager.default
        let home = manager.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let file = home.appendingPathComponent("Library/Application Support/mynas/preview.json")
        let pointer = ConfigPointer(file: file, home: home)
        let shared = home.appendingPathComponent(".config/mynas/mynas.conf")
        try manager.createDirectory(at: home, withIntermediateDirectories: false)
        defer { try? manager.removeItem(at: home) }

        let first = try pointer.read()
        precondition(first == shared)
        precondition(!manager.fileExists(atPath: shared.path))
        try manager.createDirectory(at: shared.deletingLastPathComponent(), withIntermediateDirectories: true)
        let original = Data("SOURCES=device/test\n".utf8)
        try original.write(to: shared)

        let custom = home.appendingPathComponent("Other folder/mynas.conf")
        try pointer.save(custom)
        let restored = try ConfigPointer(file: file, home: home).read()
        precondition(restored == custom, "A missing custom file must not switch configurations")
        try manager.removeItem(at: file.deletingLastPathComponent())
        let preserved = try Data(contentsOf: shared)
        precondition(preserved == original)
        let reset = try pointer.read()
        precondition(reset == shared)

        let invalid = Data(#"{"configPath":"relative.conf"}"#.utf8)
        try invalid.write(to: file)
        do {
            _ = try pointer.read()
            preconditionFailure("Accepted a relative config path")
        } catch CocoaError.fileReadInvalidFileName {}
        let unchanged = try Data(contentsOf: file)
        precondition(unchanged == invalid)
        try pointer.save(pointer.defaultURL)
        let recovered = try pointer.read()
        precondition(recovered == shared)
        print("Preview configuration pointer checks passed")
    }
}

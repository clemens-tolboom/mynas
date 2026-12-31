#if GUI_TEST
import SwiftUI

/// The test window has no connection to real settings, CLI commands or Terminal.
struct GUIFixture {
    let file = URL(fileURLWithPath: "/test/mynas.conf")
    let example = URL(fileURLWithPath: "/test/example.conf")

    func read() throws -> URL { file }

    func report(_ report: Report, config: URL) throws -> CLI.Result {
        Thread.sleep(forTimeInterval: 0.05)
        return CLI.Result(success: true, text: "\(report.rawValue) / \(UUID().uuidString)")
    }

    func openBackup(_ backup: CLI.Backup, config: URL) throws {
        GUITests.fail("Unexpected backup request")
    }
}

/// Locate the actual controls even when font sizes or window dimensions change.
struct ReportTarget: NSViewRepresentable {
    let report: Report
    @MainActor static var views: [Report: NSView] = [:]

    func makeNSView(context: Context) -> NSView { NSView() }
    func updateNSView(_ view: NSView, context: Context) { Self.views[report] = view }
}

@MainActor
enum GUITests {
    typealias Snapshot = (selected: Report, focused: Report?, loading: Bool, output: String)

    nonisolated static func fail(_ message: String) -> Never {
        FileHandle.standardError.write(Data("GUI test failed: \(message)\n".utf8))
        exit(1)
    }

    static func wait(_ message: String, until ready: () -> Bool) async {
        for _ in 0..<150 {
            if ready() { return }
            try? await Task.sleep(nanoseconds: 20_000_000)
        }
        fail(message)
    }

    static func click(_ report: Report) {
        guard let view = ReportTarget.views[report], let window = view.window,
              window.isKeyWindow, !view.bounds.isEmpty else {
            fail("Missing button for \(report.rawValue)")
        }
        let center = NSPoint(x: view.bounds.midX, y: view.bounds.midY)
        let point = view.convert(center, to: nil)
        for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            guard let event = NSEvent.mouseEvent(
                with: type, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1
            ) else { fail("Could not create click") }
            NSApp.postEvent(event, atStart: false)
        }
    }

    static func run(snapshot: () -> Snapshot) async {
        NSApp.setActivationPolicy(.regular)
        NSApp.activate(ignoringOtherApps: true)
        await wait("Window did not appear") { ReportTarget.views[.latest]?.window != nil }
        ReportTarget.views[.latest]?.window?.makeKeyAndOrderFront(nil)
        await wait("Latest backup was not selected and focused on launch") {
            let state = snapshot()
            return NSApp.keyWindow != nil && !state.loading && state.selected == .latest
                && state.focused == .latest && state.output.hasPrefix("Latest backup / ")
        }
        for item in Report.allCases + [.latest] {
            for _ in 0..<2 {
                let previous = snapshot().output
                click(item)
                await wait("Click did not reload \(item.rawValue) with focus") {
                    let state = snapshot()
                    return !state.loading && state.selected == item && state.focused == item
                        && state.output != previous && state.output.hasPrefix(item.rawValue + " / ")
                }
            }
            print("Passed: \(item.rawValue) selection, focus and refresh")
        }
        exit(0)
    }
}
#endif

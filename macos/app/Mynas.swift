import SwiftUI

@main
struct Mynas: App {
    private let startup: Installation.Startup

    init() {
        #if GUI_TEST
        startup = .other("Other copy, same version")
        #else
        let manager = Installation(home: FileManager.default.homeDirectoryForCurrentUser,
                                   bundle: Bundle.main.bundleURL)
        startup = manager.startup(version: Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "")
        if startup == .blocked {
            NSApplication.shared.activate(ignoringOtherApps: true)
            let alert = NSAlert()
            alert.messageText = "Install MyNas in your Applications folder"
            alert.informativeText = startup.message
            alert.addButton(withTitle: "Quit")
            alert.runModal()
            exit(1)
        }
        #endif
    }

    var body: some Scene {
        Window("mynas", id: "main") {
            BackupPreview(startup: startup)
        }
        .defaultSize(width: 860, height: 560)
        .windowStyle(.hiddenTitleBar)
        #if !GUI_TEST
        .commands {
            CommandMenu("Installation") {
                Button("Use App Mode…") { install(.app) }
                Button("Use CLI Mode…") { install(.standalone) }
                Button("Update CLI Installation…") { install(.update) }
                if let agent = Bundle.main.url(forResource: "local.mynas.schedule", withExtension: "plist") {
                    Divider()
                    Button("Show LaunchAgent in Finder") {
                        NSWorkspace.shared.activateFileViewerSelecting([agent])
                    }
                }
            }
        }
        #endif
    }

    @MainActor
    private func install(_ action: Installation.Action) {
        let manager = Installation(home: FileManager.default.homeDirectoryForCurrentUser,
                                   bundle: Bundle.main.bundleURL)
        do {
            let cli = try manager.mode(.cli)
            let spoon = try manager.mode(.spoon)
            let prompt = NSAlert()
            prompt.messageText = action.rawValue
            let detail: String
            switch action {
            case .app: detail = "Link installed components to ~/Applications/mynas.app."
            case .standalone: detail = "Copy linked components so they work without this app."
            case .update: detail = "Update only older standalone copies."
            }
            prompt.informativeText = """
            ~/.local/bin/mynas — \(cli.rawValue)
            ~/.hammerspoon/Spoons/MyNas.spoon — \(spoon.rawValue)

            \(detail) Replaced items will be backed up. Version checks run mynas --version.
            """
            if spoon == .missing && action != .update {
                prompt.showsSuppressionButton = true
                prompt.suppressionButton?.title = "Also install the Hammerspoon Spoon"
            }
            prompt.addButton(withTitle: "Continue")
            prompt.addButton(withTitle: "Cancel")
            guard prompt.runModal() == .alertFirstButtonReturn else { return }
            let backup = try manager.apply(action, installSpoon: prompt.suppressionButton?.state == .on)
            let result = NSAlert()
            result.messageText = "Installation checked"
            result.informativeText = """
            mynas — \(try manager.mode(.cli).rawValue)
            MyNas.spoon — \(try manager.mode(.spoon).rawValue)
            """ + (backup.map { "\n\nPrevious files saved in \($0.path)" } ?? "")
            result.runModal()
        } catch {
            NSAlert(error: error).runModal()
        }
    }
}

private struct BackupPreview: View {
    let startup: Installation.Startup

    private var installationColor: Color {
        switch startup {
        case .installed: .green
        case .other: .orange
        case .different, .blocked: .red
        }
    }

    #if GUI_TEST
    private let pointer = GUIFixture()
    private let cli = GUIFixture()
    #else
    private let pointer = ConfigPointer.standard
    private let cli = CLI(
        executable: Bundle.main.bundleURL.appendingPathComponent("Contents/MacOS/mynas"),
        example: Bundle.main.bundleURL.appendingPathComponent("Contents/Resources/Example/mynas.conf")
    )
    #endif
    @State private var config: URL?
    @State private var report = Report.latest
    @FocusState private var focusedReport: Report?
    @State private var output = ""
    @State private var success = false
    @State private var running = false
    @State private var backupResult = false
    @State private var confirmScheduled = false
    @State private var confirmForce = false
    private let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""

    private var isExample: Bool {
        config?.resolvingSymlinksInPath().path == cli.example.resolvingSymlinksInPath().path
    }

    private func showError(_ error: Error) {
        config = nil
        success = false
        backupResult = false
        output = "Cannot read \(pointer.file.path)\n\(error.localizedDescription)"
    }

    private func refresh() {
        guard !running else { return }
        do {
            let path = try pointer.read()
            config = path
            readReport(path)
        } catch { showError(error) }
    }

    private func readReport(_ path: URL) {
        guard !running else { return }
        running = true
        backupResult = false
        Task {
            do {
                let result = try await Task.detached { [cli, report] in
                    try cli.report(report, config: path)
                }.value
                success = result.success
                output = result.text
            } catch {
                success = false
                output = error.localizedDescription
            }
            running = false
        }
    }

    private func startBackup(_ backup: CLI.Backup) {
        guard !running, !isExample, let config else { return }
        running = true
        backupResult = true
        Task {
            do {
                try await Task.detached { [cli] in try cli.openBackup(backup, config: config) }.value
                success = true
                output = """
                Open Apple Terminal to check progress and the final result.
                You can quit MyNas. Keep the Terminal window open until the backup finishes.

                If logging is enabled, select Latest backup to see the result.
                """
            } catch {
                success = false
                output = error.localizedDescription
            }
            running = false
        }
    }

    private var status: String {
        if backupResult { return success ? "Sent to Apple Terminal" : "Could not open backup in Terminal" }
        return success ? report.rawValue : "\(report.rawValue) • Check output"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 12) {
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 52, height: 52)
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 8) {
                        Circle().fill(installationColor).frame(width: 12, height: 12)
                            .accessibilityLabel(startup.message)
                            .help(startup.message)
                        Text("MyNas").font(.title.bold())
                    }
                    if startup != .installed {
                        Text(startup.message).font(.callout).accessibilityHidden(true)
                    }
                    Text(isExample ? "Example • Preview only" : config?.path ?? "Scheduled and manual backups")
                        .lineLimit(1).truncationMode(.middle).help(config?.path ?? pointer.file.path)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Button("Force backup of all sources") { confirmForce = true }
                    .controlSize(.large)
                    .disabled(running || isExample || config == nil)
                    .alert("Force backup of all active sources?", isPresented: $confirmForce) {
                        Button("Cancel", role: .cancel) {}
                        Button("Force backup", role: .destructive) { startBackup(.force) }
                    } message: {
                        Text("Using \(config?.path ?? ""). This ignores intervals and network rules and leaves schedule timers unchanged. It can replace destination files and prune old versions.")
                    }
                Button { confirmScheduled = true } label: {
                    Label("Back up due sources", systemImage: "externaldrive.badge.plus")
                }
                .buttonStyle(.borderedProminent).controlSize(.large)
                .disabled(running || isExample || config == nil)
                .alert("Back up due sources?", isPresented: $confirmScheduled) {
                    Button("Cancel", role: .cancel) {}
                    Button("Back up due sources") { startBackup(.scheduled) }
                } message: {
                    Text("Using \(config?.path ?? ""). Only due sources run, subject to network rules. This can replace destination files and prune old versions.")
                }
            }
            HStack {
                ForEach(Report.allCases, id: \.self) { item in
                    Button(item.rawValue) {
                        guard !running else { return }
                        focusedReport = item
                        report = item
                        refresh()
                    }
                    .focused($focusedReport, equals: item)
                    #if GUI_TEST
                    .background(ReportTarget(report: item))
                    #endif
                    .disabled(isExample && item.usesLog)
                    .accessibilityAddTraits(!backupResult && item == report ? .isSelected : [])
                    .overlay {
                        if !backupResult && item == report {
                            RoundedRectangle(cornerRadius: 5)
                                .strokeBorder(Color.accentColor, lineWidth: 2)
                                .allowsHitTesting(false)
                        }
                    }
                }
                Spacer()
            }
            HStack {
                if running {
                    ProgressView().controlSize(.small)
                    Text(backupResult ? "Opening Apple Terminal…" : "Reading \(report.rawValue)…")
                } else {
                    Label(status, systemImage: success ? "doc.text" : "exclamationmark.triangle")
                }
                Spacer()
                Text("mynas \(version)").foregroundStyle(.secondary)
            }
            ScrollView([.horizontal, .vertical]) {
                Text(running ? "" : output)
                    .font(.system(.body, design: .monospaced))
                    .lineSpacing(5).textSelection(.enabled).padding(14)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .background(Color(nsColor: .textBackgroundColor), in: RoundedRectangle(cornerRadius: 10))
            if !backupResult && report.usesLog {
                Text("History comes from the shared backup log for this user, across configurations.")
                    .font(.callout).foregroundStyle(.secondary)
            } else if !backupResult && (report == .config || report == .doctor) {
                Text("Review names, paths and network details before sharing.")
                    .font(.callout).foregroundStyle(.secondary)
            }
        }
        .allowsHitTesting(!running)
        .padding(22)
        .frame(minWidth: 760, minHeight: 450)
        .onAppear {
            focusedReport = report
            refresh()
        }
        #if GUI_TEST
        .task {
            await GUITests.run { (report, focusedReport, running, output) }
        }
        #endif
    }
}

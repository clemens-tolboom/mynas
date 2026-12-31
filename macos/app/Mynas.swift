import SwiftUI

@main
struct Mynas: App {
    var body: some Scene {
        Window("mynas", id: "main") {
            BackupPreview()
        }
        .defaultSize(width: 860, height: 560)
        .windowStyle(.hiddenTitleBar)
        .commands {
            CommandMenu("Installation") {
                Button("Use App Mode…") { install(.app) }
                Button("Use CLI Mode…") { install(.standalone) }
                Button("Update CLI Installation…") { install(.update) }
            }
        }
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
    private let pointer = ConfigPointer.standard
    private let cli = CLI(
        executable: Bundle.main.bundleURL.appendingPathComponent("Contents/MacOS/mynas"),
        example: Bundle.main.bundleURL.appendingPathComponent("Contents/Resources/Example/mynas.conf")
    )
    @State private var example = false
    @State private var config: URL?
    @State private var report = Report.latest
    @State private var output = ""
    @State private var success = false
    @State private var running = false
    @State private var backupResult = false
    @State private var confirmScheduled = false
    @State private var confirmForce = false
    private let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""

    private var isExample: Bool {
        example || config?.resolvingSymlinksInPath().path == cli.example.resolvingSymlinksInPath().path
    }

    private func showError(_ error: Error) {
        config = nil
        success = false
        backupResult = false
        output = "\(error.localizedDescription)\nChoose a config file or use the default."
    }

    private func refresh() {
        guard !running else { return }
        do {
            let path = try example ? cli.example : pointer.read()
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

    private func select(_ url: URL) {
        example = false
        do {
            try pointer.save(url)
            refresh()
        } catch { showError(error) }
    }

    private func chooseConfig() {
        let panel = NSOpenPanel()
        panel.message = "Choose your main mynas.conf file"
        panel.allowsMultipleSelection = false
        if panel.runModal() == .OK, let url = panel.url { select(url) }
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
                    Text("MyNas").font(.title.bold())
                    Text(isExample ? "Example • Preview only" : "Scheduled and manual backups")
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Button("Force backup of all sources") { confirmForce = true }
                    .controlSize(.large)
                    .disabled(isExample || config == nil)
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
                .disabled(isExample || config == nil)
                .alert("Back up due sources?", isPresented: $confirmScheduled) {
                    Button("Cancel", role: .cancel) {}
                    Button("Back up due sources") { startBackup(.scheduled) }
                } message: {
                    Text("Using \(config?.path ?? ""). Only due sources run, subject to network rules. This can replace destination files and prune old versions.")
                }
            }
            HStack {
                Label(config?.path ?? "App settings", systemImage: "doc.text")
                    .lineLimit(1).truncationMode(.middle).help(config?.path ?? pointer.file.path)
                Spacer()
                if !example && config != pointer.defaultURL {
                    Button("Use default") { select(pointer.defaultURL) }
                }
                Button(example ? "Use saved config" : "Use example") {
                    example.toggle()
                    if example && report.usesLog { report = .plan }
                    refresh()
                }
                Button("Choose config…", action: chooseConfig)
            }
            .padding(10)
            .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 10))
            HStack {
                ForEach(Report.allCases, id: \.self) { item in
                    Button(item.rawValue) {
                        report = item
                        refresh()
                    }
                    .disabled(isExample && item.usesLog)
                    .foregroundStyle(!backupResult && item == report ? Color.accentColor : Color.primary)
                }
                Spacer()
                Button(action: refresh) { Image(systemName: "arrow.clockwise") }
                    .help("Refresh report").keyboardShortcut("r")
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
        .disabled(running)
        .padding(22)
        .frame(minWidth: 760, minHeight: 450)
        .onAppear(perform: refresh)
    }
}

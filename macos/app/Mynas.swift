import SwiftUI

@main
struct Mynas: App {
    var body: some Scene {
        Window("mynas", id: "main") {
            BackupPreview()
        }
        .defaultSize(width: 720, height: 465)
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

private enum Action: String, CaseIterable {
    case check = "Check settings"
    case plan = "Backup plan"

    var arguments: [String] {
        switch self {
        case .check: ["check"]
        case .plan: ["backup", "--dry-run", "--all"]
        }
    }

    func run(config: URL?) throws -> (success: Bool, text: String) {
        let process = Process()
        process.executableURL = Bundle.main.url(forAuxiliaryExecutable: "mynas")
        if config == nil {
            process.currentDirectoryURL = Bundle.main.resourceURL!.appendingPathComponent("Example")
        }
        process.arguments = ["--config", config?.path ?? "mynas.conf"] + arguments
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = pipe
        try process.run()
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        let text = String(decoding: data, as: UTF8.self)
        return (process.terminationStatus == 0, text.trimmingCharacters(in: .newlines))
    }
}

private struct BackupPreview: View {
    private let pointer = ConfigPointer.standard
    @State private var example = false
    @State private var config: URL?
    @State private var action = Action.check
    @State private var output = ""
    @State private var success = false
    @State private var running = false
    private let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""

    private func pointerError(_ error: Error) {
        config = nil
        success = false
        output = "Cannot use \(pointer.file.path)\n\(error.localizedDescription)\n"
            + "Choose a config file or use the default to reset the app setting."
    }

    private func refresh() {
        do {
            config = example ? nil : try pointer.read()
        } catch {
            pointerError(error)
            return
        }
        running = true
        Task {
            do {
                let result = try await Task.detached { [action, config] in
                    try action.run(config: config)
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

    private func select(_ url: URL) {
        example = false
        do {
            try pointer.save(url)
            refresh()
        } catch {
            pointerError(error)
        }
    }

    private func chooseConfig() {
        let panel = NSOpenPanel()
        panel.message = "Choose your main mynas.conf file"
        panel.allowsMultipleSelection = false
        if panel.runModal() == .OK, let url = panel.url {
            select(url)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            HStack(spacing: 12) {
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 58, height: 58)
                VStack(alignment: .leading, spacing: 3) {
                    Text("Backup preview").font(.title.bold())
                    Text("Check your setup without copying or deleting files.")
                        .foregroundStyle(.secondary)
                }
                Spacer()
            }
            HStack {
                Label(example ? "Example configuration" : config?.path ?? "App settings",
                      systemImage: "doc.text")
                    .lineLimit(1).truncationMode(.middle)
                    .help(example ? "Bundled example" : config?.path ?? pointer.file.path)
                Spacer()
                if !example && config != pointer.defaultURL {
                    Button("Use default") { select(pointer.defaultURL) }
                }
                Button(example ? "Use saved config" : "Use example") {
                    example.toggle()
                    refresh()
                }
                Button("Choose config…", action: chooseConfig)
            }
            .padding(12)
            .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 10))
            HStack {
                Picker("View", selection: $action) {
                    ForEach(Action.allCases, id: \.self) { Text($0.rawValue) }
                }
                .labelsHidden().pickerStyle(.segmented).fixedSize()
                .onChange(of: action) { _ in
                    if !running { refresh() }
                }
                Spacer()
                if running {
                    ProgressView().controlSize(.small)
                } else {
                    Label(success ? (action == .check ? "Checks passed" : "Plan ready") : "Check failed",
                          systemImage: success ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                        .foregroundStyle(success ? Color.green : Color.red)
                }
                Button(action: refresh) { Image(systemName: "arrow.clockwise") }
                    .help("Refresh").keyboardShortcut("r")
            }
            ScrollView {
                Text(running ? "Reading settings…" : output)
                    .font(.system(.body, design: .monospaced))
                    .lineSpacing(5).textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading).padding(14)
            }
            .background(Color(nsColor: .textBackgroundColor), in: RoundedRectangle(cornerRadius: 10))
            HStack {
                Label("Local preview only", systemImage: "lock")
                Spacer()
                Text("mynas \(version)  ·  Apple silicon")
            }
            .font(.callout).foregroundStyle(.secondary)
        }
        .disabled(running)
        .padding(24)
        .frame(minWidth: 610, minHeight: 395)
        .onAppear(perform: refresh)
    }
}

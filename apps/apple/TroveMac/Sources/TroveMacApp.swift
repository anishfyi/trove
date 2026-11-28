import SwiftUI
import TroveKit

@main
struct TroveMacApp: App {
    @State private var store = TroveStoreModel()

    var body: some Scene {
        WindowGroup("Trove HQ Studio") {
            MacWorkspaceView(store: store)
                .frame(minWidth: 1080, minHeight: 700)
                .preferredColorScheme(store.appearanceMode == .obsidianNight ? .dark : .light)
        }
        .windowStyle(.hiddenTitleBar)
        .commands {
            CommandGroup(after: .newItem) {
                Button("Quick Capture Memory…") {
                    store.isQuickCapturePresented = true
                }
                .keyboardShortcut("n", modifiers: [.command])

                Button("Spotlight Memory Recall…") {
                    store.isSpotlightPresented = true
                }
                .keyboardShortcut("k", modifiers: [.command])

                Divider()

                Button("Run Dreaming Consolidation") {
                    Task { await store.runDream(dryRun: false) }
                }
                .keyboardShortcut("d", modifiers: [.command, .shift])

                Button("Toggle Paper-Light / Obsidian-Night") {
                    store.toggleAppearance()
                }
                .keyboardShortcut("t", modifiers: [.command, .shift])
            }
        }

        MenuBarExtra("Trove", systemImage: "hexagon.fill") {
            MenuBarPopoverView(store: store)
                .frame(width: 380)
        }
        .menuBarExtraStyle(.window)
    }
}

/// Instant MenuBar quick-capture & live recall popover for macOS.
struct MenuBarPopoverView: View {
    @Bindable var store: TroveStoreModel
    @State private var captureTitle: String = ""
    @State private var captureContent: String = ""
    @State private var captureClass: MemoryClass = .fact
    @State private var recallQuery: String = ""
    @State private var activeTab: Int = 0

    var body: some View {
        let theme = store.theme
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                HStack(spacing: 6) {
                    Image(systemName: "hexagon.fill")
                        .foregroundStyle(theme.cobalt)
                    Text("Trove")
                        .font(theme.serifDisplay(18))
                        .foregroundStyle(theme.ink)
                }
                Spacer()
                EditorialPill(
                    text: store.daemon.state.rawValue,
                    tint: store.daemon.state == .running || store.daemon.state == .external ? theme.emerald : theme.inkSecondary,
                    background: theme.surfaceMuted
                )
            }

            Picker("Mode", selection: $activeTab) {
                Text("Quick Capture").tag(0)
                Text("Instant Recall").tag(1)
            }
            .pickerStyle(.segmented)

            if activeTab == 0 {
                VStack(alignment: .leading, spacing: 8) {
                    TextField("Memory headline…", text: $captureTitle)
                        .textFieldStyle(.roundedBorder)

                    TextEditor(text: $captureContent)
                        .font(theme.sansBody(13))
                        .frame(height: 86)
                        .padding(4)
                        .background(theme.canvas)
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                        .overlay(RoundedRectangle(cornerRadius: 6).stroke(theme.hairline, lineWidth: 1))

                    HStack {
                        Picker("Class", selection: $captureClass) {
                            ForEach(MemoryClass.allCases, id: \.self) { cls in
                                Text(cls.displayName).tag(cls)
                            }
                        }
                        .labelsHidden()
                        .frame(width: 130)

                        Spacer()

                        Button("Remember") {
                            let title = captureTitle.trimmingCharacters(in: .whitespacesAndNewlines)
                            let body = captureContent.trimmingCharacters(in: .whitespacesAndNewlines)
                            guard !body.isEmpty else { return }
                            Task {
                                await store.remember(
                                    title: title.isEmpty ? String(body.prefix(48)) : title,
                                    content: body,
                                    memoryClass: captureClass
                                )
                                captureTitle = ""
                                captureContent = ""
                            }
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(theme.cobalt)
                        .disabled(captureContent.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    }
                }
            } else {
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        TextField("Ask your memory graph…", text: $recallQuery)
                            .textFieldStyle(.roundedBorder)
                            .onSubmit {
                                Task { await store.runSearch(query: recallQuery) }
                            }
                        Button("Search") {
                            Task { await store.runSearch(query: recallQuery) }
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(theme.cobalt)
                    }

                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 6) {
                            ForEach(store.searchResults.prefix(5)) { hit in
                                VStack(alignment: .leading, spacing: 3) {
                                    HStack {
                                        Text(hit.node.title)
                                            .font(theme.sansHeading(12.5))
                                            .foregroundStyle(theme.ink)
                                            .lineLimit(1)
                                        Spacer()
                                        Text(String(format: "RRF %.3f", hit.rrfScore))
                                            .font(theme.monoMeta(10.5))
                                            .foregroundStyle(theme.cobalt)
                                    }
                                    Text(hit.snippet)
                                        .font(theme.sansBody(11.5))
                                        .foregroundStyle(theme.inkSecondary)
                                        .lineLimit(2)
                                }
                                .padding(8)
                                .background(theme.canvas)
                                .clipShape(RoundedRectangle(cornerRadius: 6))
                                .overlay(RoundedRectangle(cornerRadius: 6).stroke(theme.hairline, lineWidth: 1))
                            }
                        }
                    }
                    .frame(maxHeight: 190)
                }
            }

            Divider()

            HStack {
                Text("\(store.graph.nodes.count) nodes · \(store.graph.edges.count) edges")
                    .font(theme.monoMeta(11))
                    .foregroundStyle(theme.inkTertiary)
                Spacer()
                Button("Sync") {
                    Task { await store.syncWithServer() }
                }
                .buttonStyle(.borderless)
                .font(theme.monoMeta(11))
            }
        }
        .padding(14)
        .background(theme.surface)
    }
}

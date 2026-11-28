import AppIntents
import Observation
import SwiftUI
import TroveKit

// MARK: - Editorial iOS Theme Bridge

extension Color {
    init(troveHex: TroveColorHex) {
        self.init(
            .sRGB,
            red: troveHex.red,
            green: troveHex.green,
            blue: troveHex.blue,
            opacity: troveHex.alpha
        )
    }
}

struct TroveIOSTheme: Sendable {
    let palette: TroveColorPalette

    init(mode: TroveAppearanceMode) {
        self.palette = TroveColorPalette.palette(for: mode)
    }

    var canvas: Color { Color(troveHex: palette.canvas) }
    var surface: Color { Color(troveHex: palette.surface) }
    var surfaceMuted: Color { Color(troveHex: palette.surfaceMuted) }
    var hairline: Color { Color(troveHex: palette.hairlineBorder) }
    var strongBorder: Color { Color(troveHex: palette.strongBorder) }
    var dotGrid: Color { Color(troveHex: palette.dotGrid) }
    var ink: Color { Color(troveHex: palette.ink) }
    var inkSecondary: Color { Color(troveHex: palette.inkSecondary) }
    var inkTertiary: Color { Color(troveHex: palette.inkTertiary) }
    var cobalt: Color { Color(troveHex: palette.cobalt) }
    var cobaltSoft: Color { Color(troveHex: palette.cobaltSoft) }
    var violet: Color { Color(troveHex: palette.dreamingViolet) }
    var violetSoft: Color { Color(troveHex: palette.dreamingVioletSoft) }
    var emerald: Color { Color(troveHex: palette.emerald) }
    var amber: Color { Color(troveHex: palette.amber) }
    var crimson: Color { Color(troveHex: palette.crimson) }

    func color(for memoryClass: MemoryClass) -> Color {
        Color(troveHex: palette.color(for: memoryClass))
    }

    func color(for edgeKind: EdgeKind) -> Color {
        Color(troveHex: palette.color(for: edgeKind))
    }

    func serifTitle(_ size: CGFloat = 24) -> Font {
        .system(size: size, weight: .medium, design: .serif)
    }

    func monoMeta(_ size: CGFloat = 11.5) -> Font {
        .system(size: size, weight: .medium, design: .monospaced)
    }
}

// MARK: - iOS / iPadOS Store Model

enum IOSTab: String, CaseIterable, Identifiable {
    case feed = "Memories"
    case graph = "Graph"
    case profile = "Profile"
    case recall = "Recall"
    case sync = "Sync"

    var id: String { rawValue }

    var systemImage: String {
        switch self {
        case .feed: return "text.book.closed"
        case .graph: return "point.3.connected.trianglepath.dotted"
        case .profile: return "brain.head.profile"
        case .recall: return "sparkle.magnifyingglass"
        case .sync: return "arrow.triangle.2.circlepath"
        }
    }
}

@MainActor
@Observable
final class IOSStoreModel {
    var selectedTab: IOSTab = .feed
    var appearanceMode: TroveAppearanceMode = .paperLight
    var isCapturePresented: Bool = false

    // Offline + remote server configuration
    var offlineOnlyMode: Bool = false
    var serverURLString: String = "http://127.0.0.1:7370"
    var bearerToken: String = ""
    var lastSyncCursor: UInt64 = 0
    var statusBanner: String = "Local-first memory store active"
    var isSyncing: Bool = false

    // Domain snapshots
    var graph: GraphView = GraphView()
    var profile: UserProfile = UserProfile()
    var lastRecall: RecallPack?
    var lastDreamReport: DreamReport?
    var importedShareCount: Int = 0

    let engine: LocalHybridEngine
    let client: TroveClient
    let layoutEngine = MemoryGraphLayoutEngine()

    var theme: TroveIOSTheme { TroveIOSTheme(mode: appearanceMode) }

    init() {
        self.engine = LocalHybridEngine(deviceId: "trove-ios", seedIfEmpty: true)
        self.client = TroveClient(configuration: TroveClientConfiguration(deviceId: "trove-ios"))
        Task {
            await bootstrap()
        }
    }

    func bootstrap() async {
        let fileURL = TroveAppGroupStore.storeFileURL()
        if FileManager.default.fileExists(atPath: fileURL.path) {
            try? await engine.load(from: fileURL)
        }
        await drainSharedCaptures()
        await reloadLocalSnapshots()
    }

    func toggleAppearance() {
        appearanceMode = appearanceMode == .paperLight ? .obsidianNight : .paperLight
    }

    func drainSharedCaptures() async {
        let queued = TroveAppGroupStore.drainQueue()
        guard !queued.isEmpty else { return }
        for item in queued {
            var metadata: [String: String] = ["source": "ios_share_extension"]
            if let url = item.urlString {
                metadata["url"] = url
            }
            let req = RememberRequest(
                namespace: "default",
                kind: item.urlString == nil ? .memory : .document,
                memoryClass: item.memoryClass,
                title: item.title,
                content: item.content,
                tags: item.tags,
                metadata: metadata
            )
            _ = await engine.remember(req)
            if !offlineOnlyMode {
                _ = try? await client.remember(req)
            }
        }
        importedShareCount += queued.count
        lastDreamReport = await engine.dream(namespace: "default", dryRun: false)
        try? await engine.save(to: TroveAppGroupStore.storeFileURL())
        statusBanner = "Ingested \(queued.count) shared capture(s) & ran dream sweep"
        await reloadLocalSnapshots()
    }

    func reloadLocalSnapshots() async {
        graph = await engine.graph(namespace: nil, includeSuperseded: true)
        profile = await engine.profile(namespace: "all")
    }

    func remember(title: String, content: String, urlString: String? = nil, memoryClass: MemoryClass, tags: [String]) async {
        var meta: [String: String] = [:]
        if let urlString, !urlString.isEmpty { meta["url"] = urlString }
        let req = RememberRequest(
            namespace: "default",
            kind: (urlString?.isEmpty == false) ? .document : .memory,
            memoryClass: memoryClass,
            title: title,
            content: content,
            tags: tags,
            metadata: meta
        )
        _ = await engine.remember(req)
        try? await engine.save(to: TroveAppGroupStore.storeFileURL())
        if !offlineOnlyMode {
            _ = try? await client.remember(req)
        }
        statusBanner = "Saved \"\(title)\""
        await reloadLocalSnapshots()
    }

    func supersede(nodeId: String, newContent: String, reason: String?) async {
        let req = SupersedeRequest(content: newContent, reason: reason)
        _ = await engine.supersede(targetId: nodeId, request: req)
        try? await engine.save(to: TroveAppGroupStore.storeFileURL())
        if !offlineOnlyMode {
            _ = try? await client.supersede(id: nodeId, request: req)
        }
        statusBanner = "Committed new revision"
        await reloadLocalSnapshots()
    }

    func forget(nodeId: String) async {
        _ = await engine.forget(id: nodeId)
        try? await engine.save(to: TroveAppGroupStore.storeFileURL())
        if !offlineOnlyMode {
            _ = try? await client.forget(id: nodeId, hard: false)
        }
        statusBanner = "Memory forgotten"
        await reloadLocalSnapshots()
    }

    func runRecall(query: String, tokenBudget: Int) async {
        let req = RecallRequest(query: query, namespace: "all", tokenBudget: tokenBudget, limit: 10)
        if !offlineOnlyMode, let remote = try? await client.recall(req) {
            lastRecall = remote
        } else {
            lastRecall = await engine.recall(query: query, namespace: "all", tokenBudget: tokenBudget, limit: 10)
        }
    }

    func runDreamSweep() async {
        lastDreamReport = await engine.dream(namespace: "all", dryRun: false)
        try? await engine.save(to: TroveAppGroupStore.storeFileURL())
        statusBanner = "Dream pass complete (\(lastDreamReport?.derivations.count ?? 0) derivations)"
        await reloadLocalSnapshots()
    }

    func syncNow() async {
        await drainSharedCaptures()
        guard !offlineOnlyMode else {
            statusBanner = "Offline-only mode (\(graph.nodes.count) local nodes)"
            return
        }
        guard let url = URL(string: serverURLString.trimmingCharacters(in: .whitespacesAndNewlines)) else {
            statusBanner = "Invalid server URL"
            return
        }

        isSyncing = true
        defer { isSyncing = false }

        let token = bearerToken.trimmingCharacters(in: .whitespacesAndNewlines)
        await client.updateConfiguration(
            TroveClientConfiguration(
                baseURL: url,
                bearerToken: token.isEmpty ? nil : token,
                deviceId: "trove-ios"
            )
        )

        do {
            let localDelta = await engine.exportSyncDelta(since: lastSyncCursor)
            if !localDelta.entries.isEmpty {
                let push = try await client.syncImport(localDelta)
                lastSyncCursor = max(lastSyncCursor, push.newCursor)
            }
            let remoteDelta = try await client.syncExport(since: lastSyncCursor)
            let pull = await engine.applySyncDelta(remoteDelta)
            lastSyncCursor = max(lastSyncCursor, pull.newCursor)
            try? await engine.save(to: TroveAppGroupStore.storeFileURL())
            statusBanner = "Synced with server (pulled \(pull.applied), cursor #\(lastSyncCursor))"
            await reloadLocalSnapshots()
        } catch {
            statusBanner = "Offline fallback active: \(error.localizedDescription)"
        }
    }
}

// MARK: - Siri & Shortcuts AppIntents

struct RememberIntent: AppIntent {
    static let title: LocalizedStringResource = "Remember in Trove"
    static let description = IntentDescription("Save a fact, preference, decision, or note directly to your local-first Trove memory graph.")
    static let openAppWhenRun: Bool = false

    @Parameter(title: "Title")
    var memoryTitle: String

    @Parameter(title: "Content")
    var content: String

    func perform() async throws -> some IntentResult & ProvidesDialog {
        let engine = LocalHybridEngine(deviceId: "trove-ios-intent")
        let url = TroveAppGroupStore.storeFileURL()
        if FileManager.default.fileExists(atPath: url.path) {
            try? await engine.load(from: url)
        }
        let saved = await engine.remember(
            RememberRequest(
                namespace: "default",
                memoryClass: .fact,
                title: memoryTitle.isEmpty ? String(content.prefix(40)) : memoryTitle,
                content: content,
                tags: ["siri"]
            )
        )
        try await engine.save(to: url)
        return .result(dialog: "Remembered \"\(saved.title)\" in Trove.")
    }
}

struct RecallMemoryIntent: AppIntent {
    static let title: LocalizedStringResource = "Recall from Trove"
    static let description = IntentDescription("Search your Trove memory graph and return a concise budgeted recall summary.")
    static let openAppWhenRun: Bool = false

    @Parameter(title: "Query")
    var query: String

    func perform() async throws -> some IntentResult & ReturnsValue<String> & ProvidesDialog {
        let engine = LocalHybridEngine(deviceId: "trove-ios-intent", seedIfEmpty: true)
        let url = TroveAppGroupStore.storeFileURL()
        if FileManager.default.fileExists(atPath: url.path) {
            try? await engine.load(from: url)
        }
        let pack = await engine.recall(query: query, namespace: "all", tokenBudget: 800, limit: 4)
        let summary = pack.hits.first.map { "\($0.node.title): \($0.snippet)" } ?? "No matching memories found for \(query)."
        return .result(value: pack.contextMarkdown, dialog: "\(summary)")
    }
}

struct TroveAppShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: RememberIntent(),
            phrases: ["Remember something in \(.applicationName)", "Save a memory to \(.applicationName)"],
            shortTitle: "Remember in Trove",
            systemImageName: "hexagon.fill"
        )
        AppShortcut(
            intent: RecallMemoryIntent(),
            phrases: ["Recall from \(.applicationName)", "Ask \(.applicationName) memory"],
            shortTitle: "Recall Memory",
            systemImageName: "sparkle.magnifyingglass"
        )
    }
}

// MARK: - App Entry Point (Adaptive iPhone TabView / iPadOS NavigationSplitView)

@main
struct TroveiOSApp: App {
    @State private var store = IOSStoreModel()
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        WindowGroup {
            AdaptiveRootView(store: store)
                .preferredColorScheme(store.appearanceMode == .obsidianNight ? .dark : .light)
                .onChange(of: scenePhase) { _, phase in
                    if phase == .active {
                        Task { await store.drainSharedCaptures() }
                    }
                }
        }
    }
}

struct AdaptiveRootView: View {
    @Bindable var store: IOSStoreModel
    @Environment(\.horizontalSizeClass) private var sizeClass

    var body: some View {
        let theme = store.theme
        Group {
            if sizeClass == .regular {
                // iPadOS Editorial Split View
                NavigationSplitView {
                    List(IOSTab.allCases, selection: $store.selectedTab) { tab in
                        Label(tab.rawValue, systemImage: tab.systemImage)
                            .tag(tab)
                    }
                    .navigationTitle("Trove")
                    .toolbar {
                        ToolbarItemGroup(placement: .topBarTrailing) {
                            themeToggleButton(theme: theme)
                            captureButton(theme: theme)
                        }
                    }
                } detail: {
                    destinationView(for: store.selectedTab)
                }
            } else {
                // iPhone Native TabView
                TabView(selection: $store.selectedTab) {
                    ForEach(IOSTab.allCases) { tab in
                        NavigationStack {
                            destinationView(for: tab)
                                .toolbar {
                                    ToolbarItem(placement: .topBarLeading) {
                                        themeToggleButton(theme: theme)
                                    }
                                    ToolbarItem(placement: .topBarTrailing) {
                                        captureButton(theme: theme)
                                    }
                                }
                        }
                        .tabItem {
                            Label(tab.rawValue, systemImage: tab.systemImage)
                        }
                        .tag(tab)
                    }
                }
                .tint(theme.cobalt)
            }
        }
        .sheet(isPresented: $store.isCapturePresented) {
            QuickCaptureSheet(store: store)
        }
    }

    @ViewBuilder
    private func destinationView(for tab: IOSTab) -> some View {
        switch tab {
        case .feed: MemoryFeedView(store: store)
        case .graph: IOSGraphView(store: store)
        case .profile: IOSProfileView(store: store)
        case .recall: IOSRecallView(store: store)
        case .sync: SyncSettingsView(store: store)
        }
    }

    private func themeToggleButton(theme: TroveIOSTheme) -> some View {
        Button {
            store.toggleAppearance()
        } label: {
            Image(systemName: store.appearanceMode == .paperLight ? "moon.fill" : "sun.max.fill")
                .foregroundStyle(theme.inkSecondary)
        }
    }

    private func captureButton(theme: TroveIOSTheme) -> some View {
        Button {
            store.isCapturePresented = true
        } label: {
            Image(systemName: "plus.circle.fill")
                .foregroundStyle(theme.cobalt)
        }
    }
}

import Foundation
import Observation
import TroveKit

/// Controls the local `trove serve` daemon on `127.0.0.1:7370` (or attaches to an already-running instance).
@MainActor
@Observable
final class DaemonController {
    enum DaemonState: String {
        case stopped = "Offline"
        case starting = "Starting…"
        case running = "Live :7370"
        case external = "Connected"
        case error = "Error"
    }

    var state: DaemonState = .stopped
    var lastLog: String = "Local-first cache active"
    private var process: Process?

    func locateBundledBinary() -> URL? {
        if let resourceURL = Bundle.main.resourceURL?.appendingPathComponent("bin/trove"),
           FileManager.default.isExecutableFile(atPath: resourceURL.path) {
            return resourceURL
        }
        let searchPaths = [
            "/usr/local/bin/trove",
            "/opt/homebrew/bin/trove",
            NSHomeDirectory() + "/.cargo/bin/trove",
        ]
        for path in searchPaths where FileManager.default.isExecutableFile(atPath: path) {
            return URL(fileURLWithPath: path)
        }
        return nil
    }

    func startIfNeeded(port: Int = 7370, client: TroveClient) async {
        // First check if a daemon is already serving on loopback or configured endpoint.
        if let health = try? await client.health(), health.isHealthy {
            state = process?.isRunning == true ? .running : .external
            lastLog = "Connected to trove-server v\(health.version) (\(health.memoryCount) memories)"
            return
        }

        guard let binary = locateBundledBinary() else {
            state = .stopped
            lastLog = "Running in offline TroveKit hybrid engine mode (install `trove` CLI to enable daemon)"
            return
        }

        state = .starting
        let proc = Process()
        proc.executableURL = binary
        proc.arguments = ["serve", "--host", "127.0.0.1", "--port", String(port)]

        let pipe = Pipe()
        proc.standardOutput = pipe
        proc.standardError = pipe
        proc.terminationHandler = { [weak self] terminated in
            Task { @MainActor in
                self?.state = .stopped
                self?.lastLog = "trove serve exited (code \(terminated.terminationStatus))"
            }
        }

        do {
            try proc.run()
            self.process = proc
            try? await Task.sleep(for: .milliseconds(450))
            if let health = try? await client.health(), health.isHealthy {
                state = .running
                lastLog = "Managed daemon live on 127.0.0.1:\(port) (v\(health.version))"
            } else {
                state = .running
                lastLog = "Spawned trove serve (PID \(proc.processIdentifier))"
            }
        } catch {
            state = .error
            lastLog = "Failed to launch trove serve: \(error.localizedDescription)"
        }
    }

    func stop() {
        if let proc = process, proc.isRunning {
            proc.terminate()
        }
        process = nil
        state = .stopped
        lastLog = "Managed daemon stopped"
    }
}

/// Primary `@Observable` application state driving all macOS Studio views and the MenuBarExtra popover.
@MainActor
@Observable
final class TroveStoreModel {
    enum SidebarDestination: String, CaseIterable, Identifiable {
        case stream = "Memory Stream"
        case graph = "Graph Canvas"
        case profile = "Profile Brain"
        case recall = "Hybrid Recall"
        case dream = "Dreaming Studio"
        case sync = "Sync & Daemon"

        var id: String { rawValue }

        var icon: String {
            switch self {
            case .stream: return "list.bullet.rectangle.portrait"
            case .graph: return "point.3.connected.trianglepath.dotted"
            case .profile: return "brain.head.profile"
            case .recall: return "sparkle.magnifyingglass"
            case .dream: return "moon.stars"
            case .sync: return "arrow.triangle.2.circlepath.circle"
            }
        }
    }

    // Navigation & UI state
    var selection: SidebarDestination = .graph
    var appearanceMode: TroveAppearanceMode = .paperLight
    var isSpotlightPresented: Bool = false
    var isQuickCapturePresented: Bool = false
    var selectedNamespace: String = "all"

    // Domain state
    var graph: GraphView = GraphView()
    var profile: UserProfile = UserProfile()
    var lastRecall: RecallPack?
    var lastDreamReport: DreamReport?
    var health: HealthStatus = HealthStatus()
    var searchResults: [HybridSearchHit] = []
    var statusMessage: String = "Ready"
    var isBusy: Bool = false

    // Server connection config
    var serverURLString: String = "http://127.0.0.1:7370"
    var bearerToken: String = ""
    var lastSyncCursor: UInt64 = 0

    let localEngine: LocalHybridEngine
    let client: TroveClient
    let daemon: DaemonController
    let layoutEngine = MemoryGraphLayoutEngine()

    private let storeFileURL: URL

    var theme: TroveMacTheme { TroveMacTheme(mode: appearanceMode) }

    init() {
        let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
        self.storeFileURL = appSupport.appendingPathComponent("Trove/mac-store.json")
        self.localEngine = LocalHybridEngine(deviceId: "trove-mac", seedIfEmpty: true)
        self.client = TroveClient(configuration: TroveClientConfiguration(deviceId: "trove-mac"))
        self.daemon = DaemonController()

        Task {
            await bootstrap()
        }
    }

    func bootstrap() async {
        if FileManager.default.fileExists(atPath: storeFileURL.path) {
            try? await localEngine.load(from: storeFileURL)
        }
        await daemon.startIfNeeded(client: client)
        await refreshAll()
    }

    func toggleAppearance() {
        appearanceMode = appearanceMode == .paperLight ? .obsidianNight : .paperLight
    }

    func applyServerConfiguration() async {
        guard let url = URL(string: serverURLString.trimmingCharacters(in: .whitespacesAndNewlines)) else {
            statusMessage = "Invalid server URL"
            return
        }
        let token = bearerToken.trimmingCharacters(in: .whitespacesAndNewlines)
        await client.updateConfiguration(
            TroveClientConfiguration(
                baseURL: url,
                bearerToken: token.isEmpty ? nil : token,
                deviceId: "trove-mac"
            )
        )
        await syncWithServer()
    }

    func refreshAll() async {
        isBusy = true
        defer { isBusy = false }

        if let remoteHealth = try? await client.health(), remoteHealth.isHealthy {
            health = remoteHealth
            if let remoteGraph = try? await client.graph(namespace: selectedNamespace, includeSuperseded: true) {
                graph = remoteGraph
            } else {
                graph = await localEngine.graph(namespace: selectedNamespace == "all" ? nil : selectedNamespace)
            }
            if let remoteProfile = try? await client.profile(namespace: selectedNamespace) {
                profile = remoteProfile
            } else {
                profile = await localEngine.profile(namespace: selectedNamespace)
            }
            statusMessage = "Synced with \(serverURLString)"
        } else {
            health = await localEngine.health()
            graph = await localEngine.graph(namespace: selectedNamespace == "all" ? nil : selectedNamespace)
            profile = await localEngine.profile(namespace: selectedNamespace)
            statusMessage = "Offline local-first mode (\(graph.nodes.count) nodes)"
        }
    }

    func remember(
        title: String,
        content: String,
        memoryClass: MemoryClass = .fact,
        kind: NodeKind = .memory,
        namespace: String = "default",
        tags: [String] = []
    ) async {
        let req = RememberRequest(
            namespace: namespace,
            kind: kind,
            memoryClass: memoryClass,
            title: title,
            content: content,
            tags: tags
        )
        let localNode = await localEngine.remember(req)
        persistLocal()
        if let remote = try? await client.remember(req) {
            _ = await localEngine.upsertNode(remote, recordLog: false)
            statusMessage = "Captured to server: \(remote.title)"
        } else {
            statusMessage = "Captured locally: \(localNode.title)"
        }
        await refreshAll()
    }

    func supersede(nodeId: String, title: String?, newContent: String, reason: String?) async {
        let req = SupersedeRequest(title: title, content: newContent, reason: reason)
        _ = await localEngine.supersede(targetId: nodeId, request: req)
        persistLocal()
        _ = try? await client.supersede(id: nodeId, request: req)
        statusMessage = "Superseded memory revision"
        await refreshAll()
    }

    func forget(nodeId: String) async {
        _ = await localEngine.forget(id: nodeId)
        persistLocal()
        _ = try? await client.forget(id: nodeId, hard: false)
        statusMessage = "Forgotten memory"
        await refreshAll()
    }

    func runSearch(query: String) async {
        let req = SearchRequest(
            query: query,
            namespace: selectedNamespace == "all" ? nil : selectedNamespace,
            limit: 16
        )
        if let remoteHits = try? await client.search(req) {
            searchResults = remoteHits
        } else {
            searchResults = await localEngine.search(
                query: query,
                namespace: selectedNamespace == "all" ? nil : selectedNamespace,
                limit: 16
            )
        }
    }

    func runRecall(query: String, tokenBudget: Int) async {
        let req = RecallRequest(query: query, namespace: selectedNamespace, tokenBudget: tokenBudget, limit: 12)
        if let remotePack = try? await client.recall(req) {
            lastRecall = remotePack
        } else {
            lastRecall = await localEngine.recall(
                query: query,
                namespace: selectedNamespace,
                tokenBudget: tokenBudget,
                limit: 12
            )
        }
    }

    func runDream(dryRun: Bool) async {
        let req = DreamRequest(namespace: selectedNamespace, dryRun: dryRun)
        if let remoteReport = try? await client.dream(req) {
            lastDreamReport = remoteReport
        } else {
            lastDreamReport = await localEngine.dream(namespace: selectedNamespace, dryRun: dryRun)
            persistLocal()
        }
        await refreshAll()
    }

    func resolveDerivation(id: String, approve: Bool) async {
        _ = await localEngine.resolveDerivation(id: id, approve: approve)
        persistLocal()
        if var report = lastDreamReport,
           let idx = report.derivations.firstIndex(where: { $0.id == id }) {
            report.derivations[idx].decision = approve ? .approved : .declined
            lastDreamReport = report
        }
        await refreshAll()
    }

    func syncWithServer() async {
        isBusy = true
        defer { isBusy = false }
        do {
            let localDelta = await localEngine.exportSyncDelta(since: lastSyncCursor)
            if !localDelta.entries.isEmpty {
                let pushResult = try await client.syncImport(localDelta)
                lastSyncCursor = max(lastSyncCursor, pushResult.newCursor)
            }
            let remoteDelta = try await client.syncExport(since: lastSyncCursor)
            let pullResult = await localEngine.applySyncDelta(remoteDelta)
            lastSyncCursor = max(lastSyncCursor, pullResult.newCursor)
            persistLocal()
            statusMessage = "Sync complete (pulled \(pullResult.applied), cursor #\(lastSyncCursor))"
            await refreshAll()
        } catch {
            statusMessage = "Sync deferred (offline): \(error.localizedDescription)"
        }
    }

    private func persistLocal() {
        Task {
            try? await localEngine.save(to: storeFileURL)
        }
    }
}

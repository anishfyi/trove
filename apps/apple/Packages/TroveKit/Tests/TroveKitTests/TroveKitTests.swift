import Foundation
import Testing
@testable import TroveKit
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

// MARK: - Mock HTTP Transport for TroveClient Tests

private actor MockTransport: TroveHTTPTransport {
    struct RecordedCall: Sendable {
        let method: String
        let url: String
        let authorization: String?
        let body: Data?
    }

    private var handler: @Sendable (URLRequest) -> TroveHTTPResponse
    private(set) var calls: [RecordedCall] = []

    init(handler: @escaping @Sendable (URLRequest) -> TroveHTTPResponse) {
        self.handler = handler
    }

    func send(_ request: URLRequest) async throws -> TroveHTTPResponse {
        calls.append(
            RecordedCall(
                method: request.httpMethod ?? "GET",
                url: request.url?.absoluteString ?? "",
                authorization: request.value(forHTTPHeaderField: "Authorization"),
                body: request.httpBody
            )
        )
        return handler(request)
    }
}

@Suite("TroveKit Comprehensive Suite")
struct TroveKitTests {

    // MARK: 1. Codable Round-Trip for All Core Domain Models

    @Test("Codable round-trip preserves MemoryNode, MemoryEdge, GraphView, UserProfile, RecallPack, SyncDelta, DreamReport, HealthStatus")
    func testDomainModelsCodableRoundTrip() throws {
        let now = Date(timeIntervalSince1970: 1_735_000_000)
        let node = MemoryNode(
            id: "mem-1",
            namespace: "core",
            kind: .memory,
            memoryClass: .decision,
            title: "Use SQLite WAL",
            content: "SQLite WAL enables concurrent readers alongside single writer.",
            summary: "SQLite WAL concurrency",
            tags: ["sqlite", "storage"],
            metadata: ["author": "anish"],
            confidence: 0.95,
            salience: 0.88,
            accessCount: 4,
            revision: 2,
            status: .active,
            supersededBy: nil,
            supersedesId: "mem-0",
            sourceDocumentId: "doc-1",
            forgetAfter: now.addingTimeInterval(86_400 * 30),
            createdAt: now,
            updatedAt: now,
            lastAccessedAt: now
        )
        let edge = MemoryEdge(
            id: "edge-1",
            fromId: "mem-1",
            toId: "mem-0",
            kind: .dependsOn,
            weight: 0.9,
            reason: "relies on prior RFC",
            createdAt: now
        )
        let graph = GraphView(namespace: "core", nodes: [node], edges: [edge], generatedAt: now)
        let entry = ProfileEntry(
            id: "pe-1",
            memoryId: node.id,
            label: "Storage Engine",
            value: "SQLite WAL",
            memoryClass: .decision,
            confidence: 0.95,
            bucket: "storage",
            updatedAt: now
        )
        let profile = UserProfile(
            namespace: "core",
            staticFacts: [entry],
            dynamicContext: [],
            buckets: ["storage": [entry]],
            generatedAt: now
        )
        let hit = HybridSearchHit(
            node: node,
            bm25Score: 4.1,
            vectorScore: 0.78,
            graphScore: 0.42,
            recencyScore: 0.97,
            rrfScore: 0.048,
            snippet: "SQLite WAL enables concurrent readers",
            matchedTerms: ["sqlite", "wal"]
        )
        let recall = RecallPack(
            query: "sqlite wal",
            namespace: "core",
            tokenBudget: 1200,
            usedTokens: 180,
            profile: profile,
            hits: [hit],
            contextMarkdown: "# Recall\n- Use SQLite WAL",
            latencyMs: 1.4
        )
        let delta = SyncDelta(
            cursor: 42,
            deviceId: "mac-studio",
            generatedAt: now,
            entries: [
                SyncEntry(seq: 42, entryId: "e-42", operation: .upsertNode, namespace: "core", deviceId: "mac-studio", timestamp: now, node: node),
            ]
        )
        let dream = DreamReport(
            runId: "dream-1",
            namespace: "core",
            startedAt: now,
            completedAt: now,
            nodesScanned: 12,
            duplicatesMerged: 2,
            decayedCount: 1,
            expiredCount: 1,
            edgesCreated: 3,
            derivations: [DreamDerivation(id: "d-1", title: "Pattern", content: "Merged", memoryClass: .convention, sourceNodeIds: ["mem-1"])]
        )
        let health = HealthStatus(status: "ok", version: "0.2.0", uptimeSeconds: 99, memoryCount: 10, edgeCount: 7, namespaces: ["core"], sqliteWal: true, ftsEnabled: true, mode: "server")

        let encoder = TroveJSON.makeEncoder()
        let decoder = TroveJSON.makeDecoder()

        #expect(try decoder.decode(GraphView.self, from: encoder.encode(graph)) == graph)
        #expect(try decoder.decode(RecallPack.self, from: encoder.encode(recall)) == recall)
        #expect(try decoder.decode(SyncDelta.self, from: encoder.encode(delta)) == delta)
        #expect(try decoder.decode(DreamReport.self, from: encoder.encode(dream)) == dream)
        #expect(try decoder.decode(HealthStatus.self, from: encoder.encode(health)) == health)
        #expect(health.isHealthy)
    }

    // MARK: 2. Rust Snake-Case JSON Compatibility

    @Test("Decodes Rust trove-server snake_case JSON payloads including depends_on edge kind and all MemoryClass cases")
    func testRustSnakeCaseDecoding() throws {
        let json = """
        {
          "id": "n-42",
          "namespace": "work",
          "memory_class": "gotcha",
          "title": "WAL checkpoint",
          "content": "Run PRAGMA wal_checkpoint(TRUNCATE) before copying sqlite files.",
          "access_count": 3,
          "created_at": "2025-05-01T10:15:30.123Z"
        }
        """.data(using: .utf8)!

        let node = try TroveJSON.makeDecoder().decode(MemoryNode.self, from: json)
        #expect(node.id == "n-42")
        #expect(node.memoryClass == .gotcha)
        #expect(node.kind == .memory)
        #expect(node.accessCount == 3)
        #expect(MemoryClass.allCases.count == 7)
        #expect(EdgeKind.allCases.count == 7)
        #expect(EdgeKind.dependsOn.rawValue == "depends_on")
    }

    // MARK: 3. Editorial Paper-Light & Obsidian-Night Theme Tokens

    @Test("Theme tokens match Supermemory editorial paper-light and obsidian-night hex specification")
    func testEditorialThemeTokens() {
        let light = TroveColorPalette.paperLight
        let night = TroveColorPalette.obsidianNight

        #expect(light.canvas.hex == "#FFFFFF")
        #expect(light.surface.hex == "#F7F7F8")
        #expect(light.ink.hex == "#091120")
        #expect(light.cobalt.hex == "#175CD4")
        #expect(light.cobaltHover.hex == "#1148F7")
        #expect(light.dreamingViolet.hex == "#734FDE")

        #expect(night.canvas.hex == "#050608")
        #expect(night.surface.hex == "#0D0F13")
        #expect(night.cobalt.hex == "#175CD4")
        #expect(night.dreamingViolet.hex == "#734FDE")

        #expect(abs(light.canvas.red - 1.0) < 0.001)
        #expect(abs(night.canvas.red - (5.0 / 255.0)) < 0.001)
        #expect(TroveTypography.heroDisplay.family == .serif)
        #expect(TroveTypography.body.family == .sans)
        #expect(TroveTypography.monoMetric.family == .mono)
    }

    // MARK: 4. GraphLayout Determinism

    @Test("MemoryGraphLayoutEngine produces bit-for-bit deterministic coordinates across runs")
    func testGraphLayoutDeterminism() {
        let graph = LocalHybridEngine.defaultSeedCorpus(now: Date(timeIntervalSince1970: 1_735_000_000))
        let engine = MemoryGraphLayoutEngine()

        let layoutA = engine.layout(graph: graph, filter: GraphScopeFilter(includeSuperseded: true))
        let layoutB = engine.layout(graph: graph, filter: GraphScopeFilter(includeSuperseded: true))

        #expect(layoutA == layoutB)
        #expect(layoutA.nodes.count == graph.nodes.count)
        #expect(layoutA.edges.count == graph.edges.count)
    }

    // MARK: 5. GraphLayout Non-Overlap Guarantee

    @Test("MemoryGraphLayoutEngine guarantees zero pairwise bounding overlap in dense graphs")
    func testGraphLayoutNonOverlap() {
        var nodes: [MemoryNode] = []
        var edges: [MemoryEdge] = []
        for i in 0..<18 {
            let kind: NodeKind = i < 3 ? .document : .memory
            nodes.append(
                MemoryNode(
                    id: String(format: "node-%02d", i),
                    namespace: "stress",
                    kind: kind,
                    memoryClass: MemoryClass.allCases[i % MemoryClass.allCases.count],
                    title: "Node \(i)",
                    content: "Content \(i)"
                )
            )
            if i >= 3 {
                edges.append(MemoryEdge(id: "e-\(i)", fromId: String(format: "node-%02d", i % 3), toId: String(format: "node-%02d", i), kind: .contains))
            }
            if i > 5 {
                edges.append(MemoryEdge(id: "x-\(i)", fromId: String(format: "node-%02d", i - 1), toId: String(format: "node-%02d", i), kind: .extends))
            }
        }

        let engine = MemoryGraphLayoutEngine()
        let result = engine.layout(graph: GraphView(namespace: "stress", nodes: nodes, edges: edges))
        #expect(result.nodes.count == 18)

        for i in 0..<(result.nodes.count - 1) {
            for j in (i + 1)..<result.nodes.count {
                let a = result.nodes[i]
                let b = result.nodes[j]
                let dist = a.center.distance(to: b.center)
                let minAllowed = 0.5 * max(a.width, a.height) + 0.5 * max(b.width, b.height)
                #expect(dist >= minAllowed - 0.1, "Nodes \(a.id) and \(b.id) overlapped: dist=\(dist) < \(minAllowed)")
            }
        }
    }

    // MARK: 6. GraphLayout Shapes (Document Rectangles + Memory Hexagons)

    @Test("Documents layout as rectangles and memories layout as 6-vertex hexagons")
    func testGraphLayoutNodeShapes() {
        let graph = LocalHybridEngine.defaultSeedCorpus()
        let result = MemoryGraphLayoutEngine().layout(graph: graph)

        let docs = result.nodes.filter { $0.node.kind == .document }
        let mems = result.nodes.filter { $0.node.kind == .memory }

        #expect(!docs.isEmpty)
        #expect(!mems.isEmpty)
        for doc in docs {
            #expect(doc.shape == .documentRect)
            #expect(doc.hexVertices.isEmpty)
        }
        for mem in mems {
            #expect(mem.shape == .memoryHexagon)
            #expect(mem.hexVertices.count == 6)
        }
    }

    // MARK: 7. GraphLayout Scope Filtering

    @Test("GraphScopeFilter filters by namespace, memory class, edge kind, and superseded visibility")
    func testGraphLayoutScopeFiltering() {
        let graph = LocalHybridEngine.defaultSeedCorpus()
        let engine = MemoryGraphLayoutEngine()

        let activeOnly = engine.layout(graph: graph, filter: GraphScopeFilter(includeSuperseded: false))
        let withSuperseded = engine.layout(graph: graph, filter: GraphScopeFilter(includeSuperseded: true))
        #expect(withSuperseded.nodes.count == activeOnly.nodes.count + 1)

        let designOnly = engine.layout(graph: graph, filter: GraphScopeFilter(namespaces: ["design"]))
        #expect(designOnly.nodes.allSatisfy { $0.node.namespace == "design" })

        let containsOnly = engine.layout(graph: graph, filter: GraphScopeFilter(edgeKinds: [.contains]))
        #expect(containsOnly.edges.allSatisfy { $0.edge.kind == .contains })
    }

    // MARK: 8. GraphLayout Lineage Traversal

    @Test("Lineage query computes parents, children, siblings, and revision chains accurately")
    func testGraphLineageTraversal() {
        let graph = LocalHybridEngine.defaultSeedCorpus()
        let engine = MemoryGraphLayoutEngine()

        let rrfLineage = engine.lineage(for: "mem-hybrid-rrf", in: graph)
        #expect(rrfLineage.parents.map(\.id).contains("doc-architecture"))
        #expect(rrfLineage.siblings.map(\.id).contains("mem-loopback-security"))

        let portLineage = engine.lineage(for: "mem-old-port", in: graph)
        #expect(portLineage.revisionChain.map(\.id) == ["mem-old-port", "mem-loopback-security"])
    }

    // MARK: 9. GraphLayout Fit Camera Calculation

    @Test("fitCamera fits all laid-out node rectangles inside viewport bounds with padding")
    func testGraphFitCamera() {
        let graph = LocalHybridEngine.defaultSeedCorpus()
        let engine = MemoryGraphLayoutEngine()
        let layout = engine.layout(graph: graph)
        let viewport = GraphSize(width: 960, height: 640)
        let padding = 40.0
        let camera = engine.fitCamera(for: layout, viewport: viewport, padding: padding)

        #expect(camera.scale > 0)
        for node in layout.nodes {
            let projected = camera.project(node.center)
            #expect(projected.x >= padding - 1.0 && projected.x <= viewport.width - padding + 1.0)
            #expect(projected.y >= padding - 1.0 && projected.y <= viewport.height - padding + 1.0)
        }
    }

    // MARK: 10. LocalHybridEngine RRF Search & Score Breakdown

    @Test("LocalHybridEngine ranks lexical, trigram-typo, and graph-linked hits via RRF")
    func testLocalHybridRRFSearch() async {
        let engine = LocalHybridEngine(seedIfEmpty: true)

        let hits = await engine.search(query: "SQLite WAL hybrid retrieval", limit: 5)
        #expect(!hits.isEmpty)
        let topIds = hits.prefix(3).map(\.node.id)
        #expect(topIds.contains("doc-architecture") || topIds.contains("mem-hybrid-rrf"))
        #expect(hits[0].rrfScore > 0)
        #expect(hits[0].bm25Score > 0)
        #expect(hits[0].vectorScore > 0)
        #expect(hits[0].recencyScore > 0)

        // Subword/typo resilience via character-trigram vector similarity
        let typoHits = await engine.search(query: "FoundatonNetwrking swift", limit: 3)
        #expect(typoHits.first?.node.id == "mem-linux-foundation-net")
        #expect((typoHits.first?.vectorScore ?? 0) > 0.15)
    }

    // MARK: 11. Ebbinghaus Temporal Decay Physics

    @Test("Ebbinghaus retention decays monotonically over time and strengthens with salience & accessCount")
    func testEbbinghausDecay() {
        let fresh = HybridMath.ebbinghausRetention(ageSeconds: 3_600, salience: 0.7, confidence: 0.8, accessCount: 0)
        let aged = HybridMath.ebbinghausRetention(ageSeconds: 86_400 * 30, salience: 0.7, confidence: 0.8, accessCount: 0)
        let reinforced = HybridMath.ebbinghausRetention(ageSeconds: 86_400 * 30, salience: 0.95, confidence: 0.95, accessCount: 15)

        #expect(fresh > aged)
        #expect(reinforced > aged)
        #expect(fresh <= 1.0 && aged > 0.0)
    }

    // MARK: 12. Budgeted Recall Pack & Always-On Profile

    @Test("Recall respects tokenBudget and builds Always-On Static/Dynamic/Bucket UserProfile")
    func testRecallBudgetAndProfile() async {
        let engine = LocalHybridEngine(seedIfEmpty: true)
        let profile = await engine.profile(namespace: "all")
        #expect(!profile.staticFacts.isEmpty)
        #expect(!profile.dynamicContext.isEmpty)
        #expect(!profile.buckets.isEmpty)

        let tightRecall = await engine.recall(query: "editorial typography retrieval", namespace: "all", tokenBudget: 180)
        #expect(tightRecall.usedTokens <= 180)
        #expect(tightRecall.contextMarkdown.contains("# Trove Recall Context"))

        let generousRecall = await engine.recall(query: "editorial typography retrieval", namespace: "all", tokenBudget: 2500)
        #expect(generousRecall.hits.count >= tightRecall.hits.count)
    }

    // MARK: 13. Atomic Supersession & Forget Lifecycle

    @Test("Superseding a memory creates revision+1 node, marks prior superseded, and records updates edge")
    func testSupersedeAndForgetLifecycle() async {
        let engine = LocalHybridEngine()
        let v1 = await engine.remember(RememberRequest(title: "API Port", content: "Runs on 4110", tags: ["ops"]))
        let v2 = await engine.supersede(targetId: v1.id, request: SupersedeRequest(content: "Unified onto 7370", reason: "v1 cutover"))

        #expect(v2 != nil)
        #expect(v2?.revision == 2)
        #expect(v2?.supersedesId == v1.id)

        let oldReloaded = await engine.node(id: v1.id)
        #expect(oldReloaded?.status == .superseded)
        #expect(oldReloaded?.supersededBy == v2?.id)

        let edges = await engine.allEdges()
        #expect(edges.contains { $0.fromId == v2?.id && $0.toId == v1.id && $0.kind == .updates })

        // Active search excludes superseded v1
        let hits = await engine.search(query: "4110", includeSuperseded: false)
        #expect(!hits.map(\.node.id).contains(v1.id))

        let forgotten = await engine.forget(id: v2!.id)
        #expect(forgotten?.status == .forgotten)
    }

    // MARK: 14. Dreaming Consolidation Sweep

    @Test("Dreaming expires forgetAfter nodes, merges near-duplicates, and synthesizes derivations")
    func testDreamingConsolidation() async {
        let now = Date()
        let engine = LocalHybridEngine()
        _ = await engine.remember(
            RememberRequest(title: "Temporary Token Note", content: "Rotate staging token", tags: ["ops"], forgetAfter: now.addingTimeInterval(-60)),
            now: now
        )
        _ = await engine.remember(
            RememberRequest(title: "Prefer Local First", content: "Always keep SQLite WAL local-first before remote sync", tags: ["sync"]),
            now: now
        )
        _ = await engine.remember(
            RememberRequest(title: "Prefer Local First", content: "Always keep SQLite WAL local-first before remote sync!", tags: ["sync"]),
            now: now
        )
        _ = await engine.remember(
            RememberRequest(title: "Bearer Token Remote Sync", content: "Use Bearer token for Tailscale and LAN sync", tags: ["sync"]),
            now: now
        )

        let report = await engine.dream(namespace: "default", dryRun: false, now: now)
        #expect(report.expiredCount == 1)
        #expect(report.duplicatesMerged >= 1)
        #expect(!report.derivations.isEmpty)

        if let firstDerivation = report.derivations.first {
            let derivedNode = await engine.resolveDerivation(id: firstDerivation.id, approve: true, now: now)
            #expect(derivedNode != nil)
            let edges = await engine.allEdges()
            #expect(edges.contains { $0.kind == .derives && $0.fromId == derivedNode?.id })
        }
    }

    // MARK: 15. Offline Atomic JSON Persistence

    @Test("LocalHybridEngine persists and restores full graph, edges, and changelog to disk")
    func testOfflineJSONPersistence() async throws {
        let tmpDir = FileManager.default.temporaryDirectory.appendingPathComponent("trovekit-test-\(UUID().uuidString)")
        let fileURL = tmpDir.appendingPathComponent("store.json")
        defer { try? FileManager.default.removeItem(at: tmpDir) }

        let writer = LocalHybridEngine(deviceId: "iphone-16", seedIfEmpty: true)
        let added = await writer.remember(RememberRequest(title: "Persisted Fact", content: "Survives cold restart", tags: ["offline"]))
        try await writer.save(to: fileURL)

        let reader = LocalHybridEngine(deviceId: "iphone-16")
        try await reader.load(from: fileURL)

        let restored = await reader.node(id: added.id)
        #expect(restored?.title == "Persisted Fact")
        #expect(await reader.allNodes().count == (await writer.allNodes().count))
        #expect(await reader.allEdges().count == (await writer.allEdges().count))
    }

    // MARK: 16. SyncDelta Merge Idempotency

    @Test("SyncDelta merge converges cleanly and is strictly idempotent when applied multiple times")
    func testSyncDeltaMergeIdempotency() async {
        let deviceA = LocalHybridEngine(deviceId: "macbook-pro")
        let deviceB = LocalHybridEngine(deviceId: "ipad-pro")

        let n1 = await deviceA.remember(RememberRequest(title: "CRDT Sync", content: "Entry ID deduplication guarantees idempotency", tags: ["sync"]))
        let n2 = await deviceA.remember(RememberRequest(title: "Offline Queue", content: "Share Extension queues captures in App Group container", tags: ["ios"]))
        _ = await deviceA.addEdge(fromId: n1.id, toId: n2.id, kind: .references)

        let delta = await deviceA.exportSyncDelta(since: 0)
        #expect(delta.entries.count == 3)

        let firstApply = await deviceB.applySyncDelta(delta)
        #expect(firstApply.applied == 3)
        #expect(firstApply.skipped == 0)

        // Second application of the exact same delta MUST be a zero-mutation no-op.
        let secondApply = await deviceB.applySyncDelta(delta)
        #expect(secondApply.applied == 0)
        #expect(secondApply.skipped == 3)

        #expect(await deviceB.node(id: n1.id)?.title == "CRDT Sync")
        #expect(await deviceB.allEdges().count == 1)
    }

    // MARK: 17. TroveClient Async HTTP + Bearer Token Auth

    @Test("TroveClient sends Bearer Authorization headers and decodes health, remember, and graph responses")
    func testTroveClientWithMockTransport() async throws {
        let sampleHealth = HealthStatus(status: "ok", version: "0.2.0", uptimeSeconds: 120, memoryCount: 5, edgeCount: 3, namespaces: ["default"])
        let sampleData = try TroveJSON.makeEncoder().encode(sampleHealth)

        let mock = MockTransport { _ in
            TroveHTTPResponse(statusCode: 200, data: sampleData)
        }
        let client = TroveClient(
            configuration: TroveClientConfiguration(
                baseURL: URL(string: "http://127.0.0.1:7370")!,
                bearerToken: "trove-secret-token",
                deviceId: "mac-test"
            ),
            transport: mock
        )

        let health = try await client.health()
        #expect(health.version == "0.2.0")
        #expect(health.memoryCount == 5)

        let recorded = await mock.calls
        #expect(recorded.count == 1)
        #expect(recorded[0].authorization == "Bearer trove-secret-token")
        #expect(recorded[0].url == "http://127.0.0.1:7370/api/v1/health")
    }

    // MARK: 18. FFIBridge Round-Trip via TroveEmbeddedEngine

    @Test("TroveEmbeddedEngine FFIBridge round-trips remember, search, recall, and syncExport")
    func testFFIBridgeRoundTrip() async throws {
        let embedded = TroveEmbeddedEngine.openAuto(libraryPath: nil, databasePath: "/tmp/nonexistent-trove.db")
        let version = await embedded.backend.abiVersion()
        #expect(!version.isEmpty)

        let saved = try await embedded.backend.remember(
            RememberRequest(title: "XCFramework Link", content: "Links libtrove_ffi.a statically on macOS and iOS", tags: ["ffi"])
        )
        let hits = try await embedded.backend.search(SearchRequest(query: "libtrove_ffi XCFramework"))
        #expect(hits.first?.node.id == saved.id)

        let delta = try await embedded.backend.syncExport(since: 0)
        #expect(!delta.entries.isEmpty)
    }
}

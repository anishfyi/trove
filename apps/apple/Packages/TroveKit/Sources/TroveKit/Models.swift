import Foundation

// MARK: - Core Enumerations

/// Semantic classification of a memory node in Trove's unified v1 Memory API.
public enum MemoryClass: String, Codable, Sendable, CaseIterable, Hashable {
    case fact
    case preference
    case episode
    case decision
    case convention
    case gotcha
    case reference

    public var displayName: String {
        switch self {
        case .fact: return "Fact"
        case .preference: return "Preference"
        case .episode: return "Episode"
        case .decision: return "Decision"
        case .convention: return "Convention"
        case .gotcha: return "Gotcha"
        case .reference: return "Reference"
        }
    }

    public var symbolName: String {
        switch self {
        case .fact: return "doc.text.magnifyingglass"
        case .preference: return "slider.horizontal.3"
        case .episode: return "clock.arrow.circlepath"
        case .decision: return "arrow.triangle.branch"
        case .convention: return "ruler"
        case .gotcha: return "exclamationmark.triangle"
        case .reference: return "bookmark"
        }
    }

    /// Whether this memory class belongs primarily to the static Always-On profile layer.
    public var isStaticProfileClass: Bool {
        switch self {
        case .fact, .preference, .convention, .reference:
            return true
        case .episode, .decision, .gotcha:
            return false
        }
    }
}

/// Directed temporal & semantic relationship between nodes in the memory graph.
public enum EdgeKind: String, Codable, Sendable, CaseIterable, Hashable {
    case updates
    case extends
    case derives
    case references
    case contradicts
    case dependsOn = "depends_on"
    case contains

    public var displayName: String {
        switch self {
        case .updates: return "Updates"
        case .extends: return "Extends"
        case .derives: return "Derives"
        case .references: return "References"
        case .contradicts: return "Contradicts"
        case .dependsOn: return "Depends On"
        case .contains: return "Contains"
        }
    }
}

/// Visual and structural kind of node in the Memory Graph.
public enum NodeKind: String, Codable, Sendable, CaseIterable, Hashable {
    case document
    case memory
}

/// Lifecycle state of a memory node.
public enum MemoryStatus: String, Codable, Sendable, CaseIterable, Hashable {
    case active
    case superseded
    case forgotten
    case expired
}

// MARK: - Memory Node & Edge

/// A single versioned knowledge unit or source document in Trove.
public struct MemoryNode: Codable, Sendable, Equatable, Hashable, Identifiable {
    public let id: String
    public var namespace: String
    public var kind: NodeKind
    public var memoryClass: MemoryClass
    public var title: String
    public var content: String
    public var summary: String?
    public var tags: [String]
    public var metadata: [String: String]
    public var confidence: Double
    public var salience: Double
    public var accessCount: Int
    public var revision: Int
    public var status: MemoryStatus
    public var supersededBy: String?
    public var supersedesId: String?
    public var sourceDocumentId: String?
    public var forgetAfter: Date?
    public var createdAt: Date
    public var updatedAt: Date
    public var lastAccessedAt: Date

    public enum CodingKeys: String, CodingKey {
        case id
        case namespace
        case kind
        case memoryClass = "memory_class"
        case title
        case content
        case summary
        case tags
        case metadata
        case confidence
        case salience
        case accessCount = "access_count"
        case revision
        case status
        case supersededBy = "superseded_by"
        case supersedesId = "supersedes_id"
        case sourceDocumentId = "source_document_id"
        case forgetAfter = "forget_after"
        case createdAt = "created_at"
        case updatedAt = "updated_at"
        case lastAccessedAt = "last_accessed_at"
    }

    public init(
        id: String = UUID().uuidString.lowercased(),
        namespace: String = "default",
        kind: NodeKind = .memory,
        memoryClass: MemoryClass = .fact,
        title: String,
        content: String,
        summary: String? = nil,
        tags: [String] = [],
        metadata: [String: String] = [:],
        confidence: Double = 0.85,
        salience: Double = 0.75,
        accessCount: Int = 0,
        revision: Int = 1,
        status: MemoryStatus = .active,
        supersededBy: String? = nil,
        supersedesId: String? = nil,
        sourceDocumentId: String? = nil,
        forgetAfter: Date? = nil,
        createdAt: Date = Date(),
        updatedAt: Date = Date(),
        lastAccessedAt: Date = Date()
    ) {
        self.id = id
        self.namespace = namespace
        self.kind = kind
        self.memoryClass = memoryClass
        self.title = title
        self.content = content
        self.summary = summary
        self.tags = tags
        self.metadata = metadata
        self.confidence = confidence
        self.salience = salience
        self.accessCount = accessCount
        self.revision = revision
        self.status = status
        self.supersededBy = supersededBy
        self.supersedesId = supersedesId
        self.sourceDocumentId = sourceDocumentId
        self.forgetAfter = forgetAfter
        self.createdAt = createdAt
        self.updatedAt = updatedAt
        self.lastAccessedAt = lastAccessedAt
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        id = try container.decode(String.self, forKey: .id)
        namespace = try container.decodeIfPresent(String.self, forKey: .namespace) ?? "default"
        kind = try container.decodeIfPresent(NodeKind.self, forKey: .kind) ?? .memory
        memoryClass = try container.decodeIfPresent(MemoryClass.self, forKey: .memoryClass) ?? .fact
        title = try container.decodeIfPresent(String.self, forKey: .title) ?? ""
        content = try container.decode(String.self, forKey: .content)
        summary = try container.decodeIfPresent(String.self, forKey: .summary)
        tags = try container.decodeIfPresent([String].self, forKey: .tags) ?? []
        metadata = try container.decodeIfPresent([String: String].self, forKey: .metadata) ?? [:]
        confidence = try container.decodeIfPresent(Double.self, forKey: .confidence) ?? 0.85
        salience = try container.decodeIfPresent(Double.self, forKey: .salience) ?? 0.75
        accessCount = try container.decodeIfPresent(Int.self, forKey: .accessCount) ?? 0
        revision = try container.decodeIfPresent(Int.self, forKey: .revision) ?? 1
        status = try container.decodeIfPresent(MemoryStatus.self, forKey: .status) ?? .active
        supersededBy = try container.decodeIfPresent(String.self, forKey: .supersededBy)
        supersedesId = try container.decodeIfPresent(String.self, forKey: .supersedesId)
        sourceDocumentId = try container.decodeIfPresent(String.self, forKey: .sourceDocumentId)
        forgetAfter = try container.decodeIfPresent(Date.self, forKey: .forgetAfter)
        let now = Date()
        createdAt = try container.decodeIfPresent(Date.self, forKey: .createdAt) ?? now
        updatedAt = try container.decodeIfPresent(Date.self, forKey: .updatedAt) ?? createdAt
        lastAccessedAt = try container.decodeIfPresent(Date.self, forKey: .lastAccessedAt) ?? updatedAt
    }

    public var isSuperseded: Bool { status == .superseded || supersededBy != nil }
    public var isForgotten: Bool { status == .forgotten || status == .expired }
}

/// Directed typed edge connecting two `MemoryNode`s.
public struct MemoryEdge: Codable, Sendable, Equatable, Hashable, Identifiable {
    public let id: String
    public let fromId: String
    public let toId: String
    public var kind: EdgeKind
    public var weight: Double
    public var reason: String?
    public var createdAt: Date

    public enum CodingKeys: String, CodingKey {
        case id
        case fromId = "from_id"
        case toId = "to_id"
        case kind
        case weight
        case reason
        case createdAt = "created_at"
    }

    public init(
        id: String = UUID().uuidString.lowercased(),
        fromId: String,
        toId: String,
        kind: EdgeKind,
        weight: Double = 1.0,
        reason: String? = nil,
        createdAt: Date = Date()
    ) {
        self.id = id
        self.fromId = fromId
        self.toId = toId
        self.kind = kind
        self.weight = weight
        self.reason = reason
        self.createdAt = createdAt
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        id = try container.decode(String.self, forKey: .id)
        fromId = try container.decode(String.self, forKey: .fromId)
        toId = try container.decode(String.self, forKey: .toId)
        kind = try container.decode(EdgeKind.self, forKey: .kind)
        weight = try container.decodeIfPresent(Double.self, forKey: .weight) ?? 1.0
        reason = try container.decodeIfPresent(String.self, forKey: .reason)
        createdAt = try container.decodeIfPresent(Date.self, forKey: .createdAt) ?? Date()
    }
}

/// Complete subgraph snapshot returned by `/api/v1/graph`.
public struct GraphView: Codable, Sendable, Equatable {
    public var namespace: String
    public var nodes: [MemoryNode]
    public var edges: [MemoryEdge]
    public var generatedAt: Date

    public enum CodingKeys: String, CodingKey {
        case namespace
        case nodes
        case edges
        case generatedAt = "generated_at"
    }

    public init(
        namespace: String = "default",
        nodes: [MemoryNode] = [],
        edges: [MemoryEdge] = [],
        generatedAt: Date = Date()
    ) {
        self.namespace = namespace
        self.nodes = nodes
        self.edges = edges
        self.generatedAt = generatedAt
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        namespace = try container.decodeIfPresent(String.self, forKey: .namespace) ?? "default"
        nodes = try container.decodeIfPresent([MemoryNode].self, forKey: .nodes) ?? []
        edges = try container.decodeIfPresent([MemoryEdge].self, forKey: .edges) ?? []
        generatedAt = try container.decodeIfPresent(Date.self, forKey: .generatedAt) ?? Date()
    }
}

// MARK: - Always-On Profile Brain

/// A structured entry inside the Always-On User Profile.
public struct ProfileEntry: Codable, Sendable, Equatable, Hashable, Identifiable {
    public let id: String
    public let memoryId: String
    public var label: String
    public var value: String
    public var memoryClass: MemoryClass
    public var confidence: Double
    public var bucket: String
    public var updatedAt: Date

    public enum CodingKeys: String, CodingKey {
        case id
        case memoryId = "memory_id"
        case label
        case value
        case memoryClass = "memory_class"
        case confidence
        case bucket
        case updatedAt = "updated_at"
    }

    public init(
        id: String = UUID().uuidString.lowercased(),
        memoryId: String,
        label: String,
        value: String,
        memoryClass: MemoryClass = .fact,
        confidence: Double = 0.85,
        bucket: String = "general",
        updatedAt: Date = Date()
    ) {
        self.id = id
        self.memoryId = memoryId
        self.label = label
        self.value = value
        self.memoryClass = memoryClass
        self.confidence = confidence
        self.bucket = bucket
        self.updatedAt = updatedAt
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        id = try container.decodeIfPresent(String.self, forKey: .id) ?? UUID().uuidString.lowercased()
        memoryId = try container.decodeIfPresent(String.self, forKey: .memoryId) ?? id
        label = try container.decodeIfPresent(String.self, forKey: .label) ?? ""
        value = try container.decode(String.self, forKey: .value)
        memoryClass = try container.decodeIfPresent(MemoryClass.self, forKey: .memoryClass) ?? .fact
        confidence = try container.decodeIfPresent(Double.self, forKey: .confidence) ?? 0.85
        bucket = try container.decodeIfPresent(String.self, forKey: .bucket) ?? "general"
        updatedAt = try container.decodeIfPresent(Date.self, forKey: .updatedAt) ?? Date()
    }
}

/// Always-On User Profile combining static durable facts, dynamic working context, and topical buckets.
public struct UserProfile: Codable, Sendable, Equatable {
    public var namespace: String
    public var staticFacts: [ProfileEntry]
    public var dynamicContext: [ProfileEntry]
    public var buckets: [String: [ProfileEntry]]
    public var generatedAt: Date

    public enum CodingKeys: String, CodingKey {
        case namespace
        case staticFacts = "static_facts"
        case dynamicContext = "dynamic_context"
        case buckets
        case generatedAt = "generated_at"
    }

    public init(
        namespace: String = "default",
        staticFacts: [ProfileEntry] = [],
        dynamicContext: [ProfileEntry] = [],
        buckets: [String: [ProfileEntry]] = [:],
        generatedAt: Date = Date()
    ) {
        self.namespace = namespace
        self.staticFacts = staticFacts
        self.dynamicContext = dynamicContext
        self.buckets = buckets
        self.generatedAt = generatedAt
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        namespace = try container.decodeIfPresent(String.self, forKey: .namespace) ?? "default"
        staticFacts = try container.decodeIfPresent([ProfileEntry].self, forKey: .staticFacts) ?? []
        dynamicContext = try container.decodeIfPresent([ProfileEntry].self, forKey: .dynamicContext) ?? []
        buckets = try container.decodeIfPresent([String: [ProfileEntry]].self, forKey: .buckets) ?? [:]
        generatedAt = try container.decodeIfPresent(Date.self, forKey: .generatedAt) ?? Date()
    }
}

// MARK: - Hybrid Search & Budgeted Recall

/// Single ranked hit from Trove's Hybrid RRF (BM25 + Vector + Graph + Recency) pipeline.
public struct HybridSearchHit: Codable, Sendable, Equatable, Identifiable {
    public var id: String { node.id }
    public var node: MemoryNode
    public var bm25Score: Double
    public var vectorScore: Double
    public var graphScore: Double
    public var recencyScore: Double
    public var rrfScore: Double
    public var snippet: String
    public var matchedTerms: [String]

    public enum CodingKeys: String, CodingKey {
        case node
        case bm25Score = "bm25_score"
        case vectorScore = "vector_score"
        case graphScore = "graph_score"
        case recencyScore = "recency_score"
        case rrfScore = "rrf_score"
        case snippet
        case matchedTerms = "matched_terms"
    }

    public init(
        node: MemoryNode,
        bm25Score: Double,
        vectorScore: Double,
        graphScore: Double,
        recencyScore: Double,
        rrfScore: Double,
        snippet: String = "",
        matchedTerms: [String] = []
    ) {
        self.node = node
        self.bm25Score = bm25Score
        self.vectorScore = vectorScore
        self.graphScore = graphScore
        self.recencyScore = recencyScore
        self.rrfScore = rrfScore
        self.snippet = snippet.isEmpty ? String(node.content.prefix(180)) : snippet
        self.matchedTerms = matchedTerms
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        node = try container.decode(MemoryNode.self, forKey: .node)
        bm25Score = try container.decodeIfPresent(Double.self, forKey: .bm25Score) ?? 0
        vectorScore = try container.decodeIfPresent(Double.self, forKey: .vectorScore) ?? 0
        graphScore = try container.decodeIfPresent(Double.self, forKey: .graphScore) ?? 0
        recencyScore = try container.decodeIfPresent(Double.self, forKey: .recencyScore) ?? 0
        rrfScore = try container.decodeIfPresent(Double.self, forKey: .rrfScore) ?? 0
        snippet = try container.decodeIfPresent(String.self, forKey: .snippet) ?? String(node.content.prefix(180))
        matchedTerms = try container.decodeIfPresent([String].self, forKey: .matchedTerms) ?? []
    }
}

/// Budget-packed context bundle ready for LLM injection or copy-to-clipboard.
public struct RecallPack: Codable, Sendable, Equatable {
    public var query: String
    public var namespace: String
    public var tokenBudget: Int
    public var usedTokens: Int
    public var profile: UserProfile?
    public var hits: [HybridSearchHit]
    public var contextMarkdown: String
    public var latencyMs: Double

    public enum CodingKeys: String, CodingKey {
        case query
        case namespace
        case tokenBudget = "token_budget"
        case usedTokens = "used_tokens"
        case profile
        case hits
        case contextMarkdown = "context_markdown"
        case latencyMs = "latency_ms"
    }

    public init(
        query: String,
        namespace: String = "default",
        tokenBudget: Int = 2000,
        usedTokens: Int = 0,
        profile: UserProfile? = nil,
        hits: [HybridSearchHit] = [],
        contextMarkdown: String = "",
        latencyMs: Double = 0
    ) {
        self.query = query
        self.namespace = namespace
        self.tokenBudget = tokenBudget
        self.usedTokens = usedTokens
        self.profile = profile
        self.hits = hits
        self.contextMarkdown = contextMarkdown
        self.latencyMs = latencyMs
    }
}

// MARK: - CRDT-Friendly Sync Protocol

public enum SyncOperation: String, Codable, Sendable, Equatable, Hashable {
    case upsertNode = "upsert_node"
    case supersedeNode = "supersede_node"
    case forgetNode = "forget_node"
    case upsertEdge = "upsert_edge"
    case deleteEdge = "delete_edge"
}

/// Single monotonic changelog record for offline-first sync.
public struct SyncEntry: Codable, Sendable, Equatable, Hashable, Identifiable {
    public var id: String { entryId }
    public var seq: UInt64
    public var entryId: String
    public var operation: SyncOperation
    public var namespace: String
    public var deviceId: String
    public var timestamp: Date
    public var node: MemoryNode?
    public var edge: MemoryEdge?
    public var targetId: String?

    public enum CodingKeys: String, CodingKey {
        case seq
        case entryId = "entry_id"
        case operation
        case namespace
        case deviceId = "device_id"
        case timestamp
        case node
        case edge
        case targetId = "target_id"
    }

    public init(
        seq: UInt64,
        entryId: String = UUID().uuidString.lowercased(),
        operation: SyncOperation,
        namespace: String = "default",
        deviceId: String = "apple-local",
        timestamp: Date = Date(),
        node: MemoryNode? = nil,
        edge: MemoryEdge? = nil,
        targetId: String? = nil
    ) {
        self.seq = seq
        self.entryId = entryId
        self.operation = operation
        self.namespace = namespace
        self.deviceId = deviceId
        self.timestamp = timestamp
        self.node = node
        self.edge = edge
        self.targetId = targetId
    }
}

/// Delta payload exchanged during `/api/v1/sync/export` and `/api/v1/sync/import`.
public struct SyncDelta: Codable, Sendable, Equatable {
    public var cursor: UInt64
    public var deviceId: String
    public var generatedAt: Date
    public var entries: [SyncEntry]

    public enum CodingKeys: String, CodingKey {
        case cursor
        case deviceId = "device_id"
        case generatedAt = "generated_at"
        case entries
    }

    public init(
        cursor: UInt64 = 0,
        deviceId: String = "apple-local",
        generatedAt: Date = Date(),
        entries: [SyncEntry] = []
    ) {
        self.cursor = cursor
        self.deviceId = deviceId
        self.generatedAt = generatedAt
        self.entries = entries
    }
}

public struct SyncImportResult: Codable, Sendable, Equatable {
    public var applied: Int
    public var skipped: Int
    public var newCursor: UInt64

    public enum CodingKeys: String, CodingKey {
        case applied
        case skipped
        case newCursor = "new_cursor"
    }

    public init(applied: Int, skipped: Int, newCursor: UInt64) {
        self.applied = applied
        self.skipped = skipped
        self.newCursor = newCursor
    }
}

// MARK: - Dreaming Consolidation

public enum DerivationDecision: String, Codable, Sendable, Equatable, Hashable {
    case pending
    case approved
    case declined
}

public struct DreamDerivation: Codable, Sendable, Equatable, Hashable, Identifiable {
    public let id: String
    public var title: String
    public var content: String
    public var memoryClass: MemoryClass
    public var sourceNodeIds: [String]
    public var confidence: Double
    public var decision: DerivationDecision

    public enum CodingKeys: String, CodingKey {
        case id
        case title
        case content
        case memoryClass = "memory_class"
        case sourceNodeIds = "source_node_ids"
        case confidence
        case decision
    }

    public init(
        id: String = UUID().uuidString.lowercased(),
        title: String,
        content: String,
        memoryClass: MemoryClass = .fact,
        sourceNodeIds: [String] = [],
        confidence: Double = 0.82,
        decision: DerivationDecision = .pending
    ) {
        self.id = id
        self.title = title
        self.content = content
        self.memoryClass = memoryClass
        self.sourceNodeIds = sourceNodeIds
        self.confidence = confidence
        self.decision = decision
    }
}

/// Summary report produced by a Dreaming consolidation pass.
public struct DreamReport: Codable, Sendable, Equatable {
    public var runId: String
    public var namespace: String
    public var startedAt: Date
    public var completedAt: Date
    public var nodesScanned: Int
    public var duplicatesMerged: Int
    public var decayedCount: Int
    public var expiredCount: Int
    public var edgesCreated: Int
    public var derivations: [DreamDerivation]

    public enum CodingKeys: String, CodingKey {
        case runId = "run_id"
        case namespace
        case startedAt = "started_at"
        case completedAt = "completed_at"
        case nodesScanned = "nodes_scanned"
        case duplicatesMerged = "duplicates_merged"
        case decayedCount = "decayed_count"
        case expiredCount = "expired_count"
        case edgesCreated = "edges_created"
        case derivations
    }

    public init(
        runId: String = UUID().uuidString.lowercased(),
        namespace: String = "default",
        startedAt: Date = Date(),
        completedAt: Date = Date(),
        nodesScanned: Int = 0,
        duplicatesMerged: Int = 0,
        decayedCount: Int = 0,
        expiredCount: Int = 0,
        edgesCreated: Int = 0,
        derivations: [DreamDerivation] = []
    ) {
        self.runId = runId
        self.namespace = namespace
        self.startedAt = startedAt
        self.completedAt = completedAt
        self.nodesScanned = nodesScanned
        self.duplicatesMerged = duplicatesMerged
        self.decayedCount = decayedCount
        self.expiredCount = expiredCount
        self.edgesCreated = edgesCreated
        self.derivations = derivations
    }
}

// MARK: - Server Health & Library Compatibility

public struct HealthStatus: Codable, Sendable, Equatable {
    public var status: String
    public var version: String
    public var uptimeSeconds: UInt64
    public var memoryCount: Int
    public var edgeCount: Int
    public var namespaces: [String]
    public var sqliteWal: Bool
    public var ftsEnabled: Bool
    public var mode: String

    public enum CodingKeys: String, CodingKey {
        case status
        case version
        case uptimeSeconds = "uptime_seconds"
        case memoryCount = "memory_count"
        case edgeCount = "edge_count"
        case namespaces
        case sqliteWal = "sqlite_wal"
        case ftsEnabled = "fts_enabled"
        case mode
    }

    public init(
        status: String = "ok",
        version: String = "0.2.0",
        uptimeSeconds: UInt64 = 0,
        memoryCount: Int = 0,
        edgeCount: Int = 0,
        namespaces: [String] = ["default"],
        sqliteWal: Bool = true,
        ftsEnabled: Bool = true,
        mode: String = "local"
    ) {
        self.status = status
        self.version = version
        self.uptimeSeconds = uptimeSeconds
        self.memoryCount = memoryCount
        self.edgeCount = edgeCount
        self.namespaces = namespaces
        self.sqliteWal = sqliteWal
        self.ftsEnabled = ftsEnabled
        self.mode = mode
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        status = try container.decodeIfPresent(String.self, forKey: .status) ?? "ok"
        version = try container.decodeIfPresent(String.self, forKey: .version) ?? "0.2.0"
        uptimeSeconds = try container.decodeIfPresent(UInt64.self, forKey: .uptimeSeconds) ?? 0
        memoryCount = try container.decodeIfPresent(Int.self, forKey: .memoryCount) ?? 0
        edgeCount = try container.decodeIfPresent(Int.self, forKey: .edgeCount) ?? 0
        namespaces = try container.decodeIfPresent([String].self, forKey: .namespaces) ?? ["default"]
        sqliteWal = try container.decodeIfPresent(Bool.self, forKey: .sqliteWal) ?? true
        ftsEnabled = try container.decodeIfPresent(Bool.self, forKey: .ftsEnabled) ?? true
        mode = try container.decodeIfPresent(String.self, forKey: .mode) ?? "server"
    }

    public var isHealthy: Bool {
        status.lowercased() == "ok" || status.lowercased() == "healthy"
    }
}

/// Legacy Library API Book model for unified `trove-pro` compatibility.
public struct LibraryBook: Codable, Sendable, Equatable, Identifiable {
    public let id: String
    public var slug: String
    public var title: String
    public var description: String
    public var entryCount: Int

    public enum CodingKeys: String, CodingKey {
        case id
        case slug
        case title
        case description
        case entryCount = "entry_count"
    }

    public init(id: String, slug: String, title: String, description: String = "", entryCount: Int = 0) {
        self.id = id
        self.slug = slug
        self.title = title
        self.description = description
        self.entryCount = entryCount
    }
}

// MARK: - API Request Payloads

public struct RememberRequest: Codable, Sendable, Equatable {
    public var namespace: String
    public var kind: NodeKind
    public var memoryClass: MemoryClass
    public var title: String
    public var content: String
    public var tags: [String]
    public var metadata: [String: String]
    public var confidence: Double
    public var salience: Double
    public var sourceDocumentId: String?
    public var forgetAfter: Date?

    public enum CodingKeys: String, CodingKey {
        case namespace
        case kind
        case memoryClass = "memory_class"
        case title
        case content
        case tags
        case metadata
        case confidence
        case salience
        case sourceDocumentId = "source_document_id"
        case forgetAfter = "forget_after"
    }

    public init(
        namespace: String = "default",
        kind: NodeKind = .memory,
        memoryClass: MemoryClass = .fact,
        title: String,
        content: String,
        tags: [String] = [],
        metadata: [String: String] = [:],
        confidence: Double = 0.88,
        salience: Double = 0.78,
        sourceDocumentId: String? = nil,
        forgetAfter: Date? = nil
    ) {
        self.namespace = namespace
        self.kind = kind
        self.memoryClass = memoryClass
        self.title = title
        self.content = content
        self.tags = tags
        self.metadata = metadata
        self.confidence = confidence
        self.salience = salience
        self.sourceDocumentId = sourceDocumentId
        self.forgetAfter = forgetAfter
    }
}

public struct SearchRequest: Codable, Sendable, Equatable {
    public var query: String
    public var namespace: String?
    public var limit: Int
    public var includeSuperseded: Bool

    public enum CodingKeys: String, CodingKey {
        case query
        case namespace
        case limit
        case includeSuperseded = "include_superseded"
    }

    public init(query: String, namespace: String? = nil, limit: Int = 12, includeSuperseded: Bool = false) {
        self.query = query
        self.namespace = namespace
        self.limit = limit
        self.includeSuperseded = includeSuperseded
    }
}

public struct RecallRequest: Codable, Sendable, Equatable {
    public var query: String
    public var namespace: String
    public var tokenBudget: Int
    public var limit: Int
    public var includeProfile: Bool

    public enum CodingKeys: String, CodingKey {
        case query
        case namespace
        case tokenBudget = "token_budget"
        case limit
        case includeProfile = "include_profile"
    }

    public init(
        query: String,
        namespace: String = "default",
        tokenBudget: Int = 2000,
        limit: Int = 8,
        includeProfile: Bool = true
    ) {
        self.query = query
        self.namespace = namespace
        self.tokenBudget = tokenBudget
        self.limit = limit
        self.includeProfile = includeProfile
    }
}

public struct SupersedeRequest: Codable, Sendable, Equatable {
    public var title: String?
    public var content: String
    public var reason: String?
    public var tags: [String]?

    public init(title: String? = nil, content: String, reason: String? = nil, tags: [String]? = nil) {
        self.title = title
        self.content = content
        self.reason = reason
        self.tags = tags
    }
}

public struct DreamRequest: Codable, Sendable, Equatable {
    public var namespace: String
    public var dryRun: Bool

    public enum CodingKeys: String, CodingKey {
        case namespace
        case dryRun = "dry_run"
    }

    public init(namespace: String = "default", dryRun: Bool = false) {
        self.namespace = namespace
        self.dryRun = dryRun
    }
}

// MARK: - JSON Coding Helpers

public enum TroveJSON {
    public static func makeEncoder() -> JSONEncoder {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        encoder.dateEncodingStrategy = .iso8601
        return encoder
    }

    public static func makeDecoder() -> JSONDecoder {
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .custom { decoder in
            let container = try decoder.singleValueContainer()
            if let seconds = try? container.decode(Double.self) {
                return Date(timeIntervalSince1970: seconds)
            }
            let raw = try container.decode(String.self)
            if let date = parseISO8601(raw) {
                return date
            }
            throw DecodingError.dataCorruptedError(
                in: container,
                debugDescription: "Invalid ISO-8601 date string: \(raw)"
            )
        }
        return decoder
    }

    private static func parseISO8601(_ string: String) -> Date? {
        let withFractional = ISO8601DateFormatter()
        withFractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let date = withFractional.date(from: string) {
            return date
        }
        let standard = ISO8601DateFormatter()
        standard.formatOptions = [.withInternetDateTime]
        return standard.date(from: string)
    }
}

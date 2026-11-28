import Foundation

// MARK: - Pure Scoring & Decay Math

/// Pure cross-platform scoring helpers used by `LocalHybridEngine` and unit tests.
public enum HybridMath {
    /// Tokenizes text into normalized lowercase alphanumeric words (preserving snake_case and camelCase parts).
    public static func tokenize(_ text: String) -> [String] {
        var tokens: [String] = []
        var current = ""
        for scalar in text.unicodeScalars {
            if CharacterSet.alphanumerics.contains(scalar) {
                current.unicodeScalars.append(scalar)
            } else if !current.isEmpty {
                tokens.append(current.lowercased())
                current.removeAll(keepingCapacity: true)
            }
        }
        if !current.isEmpty {
            tokens.append(current.lowercased())
        }
        return tokens
    }

    /// Builds a normalized character-trigram frequency vector for subword / typo-resilient cosine similarity.
    public static func trigramVector(_ text: String) -> [String: Double] {
        let normalized = "  " + text.lowercased().trimmingCharacters(in: .whitespacesAndNewlines) + "  "
        let chars = Array(normalized)
        guard chars.count >= 3 else { return [:] }

        var counts: [String: Double] = [:]
        for i in 0...(chars.count - 3) {
            let tri = String(chars[i..<(i + 3)])
            counts[tri, default: 0.0] += 1.0
        }
        let norm = counts.values.reduce(0.0) { $0 + $1 * $1 }.squareRoot()
        guard norm > 0 else { return [:] }
        for key in counts.keys {
            counts[key] = (counts[key] ?? 0) / norm
        }
        return counts
    }

    /// Cosine similarity between two L2-normalized sparse vectors.
    public static func cosineSimilarity(_ a: [String: Double], _ b: [String: Double]) -> Double {
        guard !a.isEmpty, !b.isEmpty else { return 0.0 }
        let (smaller, larger) = a.count <= b.count ? (a, b) : (b, a)
        var dot = 0.0
        for (key, value) in smaller {
            if let other = larger[key] {
                dot += value * other
            }
        }
        return min(1.0, max(0.0, dot))
    }

    /// Ebbinghaus forgetting-curve retention score in `(0, 1]`.
    /// `R(t) = exp(-ageDays / stabilityDays)`, where stability grows with `salience`, `confidence`, and `accessCount`.
    public static func ebbinghausRetention(
        ageSeconds: TimeInterval,
        salience: Double,
        confidence: Double,
        accessCount: Int,
        baseStabilityDays: Double = 21.0
    ) -> Double {
        let ageDays = max(0.0, ageSeconds / 86_400.0)
        let clampedSalience = max(0.15, min(1.5, salience))
        let clampedConfidence = max(0.2, min(1.0, confidence))
        let reinforcement = 1.0 + 0.45 * log(1.0 + Double(max(0, accessCount)))
        let stability = max(1.0, baseStabilityDays * clampedSalience * (0.5 + 0.5 * clampedConfidence) * reinforcement)
        return exp(-ageDays / stability)
    }

    /// Estimates token count (~4 UTF-8 chars per token).
    public static func estimateTokens(_ text: String) -> Int {
        max(1, (text.utf8.count + 3) / 4)
    }
}

// MARK: - Persistence Snapshot

public struct LocalStoreSnapshot: Codable, Sendable, Equatable {
    public var schemaVersion: Int
    public var deviceId: String
    public var nextSeq: UInt64
    public var nodes: [MemoryNode]
    public var edges: [MemoryEdge]
    public var changelog: [SyncEntry]
    public var appliedEntryIds: [String]
    public var pendingDerivations: [DreamDerivation]

    public init(
        schemaVersion: Int = 1,
        deviceId: String = "apple-local",
        nextSeq: UInt64 = 1,
        nodes: [MemoryNode] = [],
        edges: [MemoryEdge] = [],
        changelog: [SyncEntry] = [],
        appliedEntryIds: [String] = [],
        pendingDerivations: [DreamDerivation] = []
    ) {
        self.schemaVersion = schemaVersion
        self.deviceId = deviceId
        self.nextSeq = nextSeq
        self.nodes = nodes
        self.edges = edges
        self.changelog = changelog
        self.appliedEntryIds = appliedEntryIds
        self.pendingDerivations = pendingDerivations
    }
}

// MARK: - Offline Local-First Hybrid Memory Engine

/// Offline local-first memory cache, hybrid BM25 + character-trigram + graph + Ebbinghaus RRF search engine,
/// dreaming consolidator, CRDT-friendly sync log, and atomic JSON persistence store.
public actor LocalHybridEngine {
    public let deviceId: String

    private var nodesById: [String: MemoryNode] = [:]
    private var edgesById: [String: MemoryEdge] = [:]
    private var changelog: [SyncEntry] = []
    private var appliedEntryIds: Set<String> = []
    private var pendingDerivations: [DreamDerivation] = []
    private var nextSeq: UInt64 = 1

    public init(deviceId: String = "apple-local", seedIfEmpty: Bool = false) {
        self.deviceId = deviceId
        if seedIfEmpty {
            let seeded = Self.defaultSeedCorpus()
            for node in seeded.nodes {
                nodesById[node.id] = node
            }
            for edge in seeded.edges {
                edgesById[edge.id] = edge
            }
        }
    }

    // MARK: - Queries & Accessors

    public func allNodes(namespace: String? = nil, includeInactive: Bool = true) -> [MemoryNode] {
        nodesById.values
            .filter { node in
                if let ns = namespace, !ns.isEmpty, node.namespace != ns { return false }
                if !includeInactive && node.status != .active { return false }
                return true
            }
            .sorted { $0.updatedAt > $1.updatedAt }
    }

    public func node(id: String) -> MemoryNode? {
        nodesById[id]
    }

    public func allEdges() -> [MemoryEdge] {
        edgesById.values.sorted { $0.createdAt < $1.createdAt }
    }

    public func namespaces() -> [String] {
        let unique = Set(nodesById.values.map(\.namespace))
        return unique.isEmpty ? ["default"] : unique.sorted()
    }

    public func health() -> HealthStatus {
        HealthStatus(
            status: "ok",
            version: "0.2.0-local",
            uptimeSeconds: 0,
            memoryCount: nodesById.count,
            edgeCount: edgesById.count,
            namespaces: namespaces(),
            sqliteWal: false,
            ftsEnabled: true,
            mode: "offline_local"
        )
    }

    public func graph(namespace: String? = nil, includeSuperseded: Bool = true) -> GraphView {
        let nodes = allNodes(namespace: namespace, includeInactive: includeSuperseded)
        let ids = Set(nodes.map(\.id))
        let edges = edgesById.values
            .filter { ids.contains($0.fromId) && ids.contains($0.toId) }
            .sorted { $0.id < $1.id }
        return GraphView(namespace: namespace ?? "all", nodes: nodes, edges: edges, generatedAt: Date())
    }

    public func derivations() -> [DreamDerivation] {
        pendingDerivations
    }

    // MARK: - Mutations

    @discardableResult
    public func remember(_ request: RememberRequest, id: String = UUID().uuidString.lowercased(), now: Date = Date()) -> MemoryNode {
        let node = MemoryNode(
            id: id,
            namespace: request.namespace,
            kind: request.kind,
            memoryClass: request.memoryClass,
            title: request.title,
            content: request.content,
            summary: String(request.content.prefix(160)),
            tags: request.tags,
            metadata: request.metadata,
            confidence: request.confidence,
            salience: request.salience,
            accessCount: 0,
            revision: 1,
            status: .active,
            supersededBy: nil,
            supersedesId: nil,
            sourceDocumentId: request.sourceDocumentId,
            forgetAfter: request.forgetAfter,
            createdAt: now,
            updatedAt: now,
            lastAccessedAt: now
        )
        nodesById[node.id] = node
        recordSync(operation: .upsertNode, namespace: node.namespace, node: node, now: now)

        if let docId = request.sourceDocumentId, nodesById[docId] != nil {
            _ = addEdge(fromId: docId, toId: node.id, kind: .contains, weight: 1.0, reason: "extracted_from", now: now)
        }
        return node
    }

    @discardableResult
    public func upsertNode(_ node: MemoryNode, recordLog: Bool = true, now: Date = Date()) -> MemoryNode {
        nodesById[node.id] = node
        if recordLog {
            recordSync(operation: .upsertNode, namespace: node.namespace, node: node, now: now)
        }
        return node
    }

    @discardableResult
    public func addEdge(
        fromId: String,
        toId: String,
        kind: EdgeKind,
        weight: Double = 1.0,
        reason: String? = nil,
        id: String = UUID().uuidString.lowercased(),
        now: Date = Date()
    ) -> MemoryEdge {
        let edge = MemoryEdge(id: id, fromId: fromId, toId: toId, kind: kind, weight: weight, reason: reason, createdAt: now)
        edgesById[edge.id] = edge
        let ns = nodesById[fromId]?.namespace ?? nodesById[toId]?.namespace ?? "default"
        recordSync(operation: .upsertEdge, namespace: ns, edge: edge, now: now)
        return edge
    }

    /// Atomically supersedes `targetId` with a new revision node linked by a `.updates` edge.
    public func supersede(targetId: String, request: SupersedeRequest, now: Date = Date()) -> MemoryNode? {
        guard var oldNode = nodesById[targetId] else { return nil }
        let newId = UUID().uuidString.lowercased()
        let newNode = MemoryNode(
            id: newId,
            namespace: oldNode.namespace,
            kind: oldNode.kind,
            memoryClass: oldNode.memoryClass,
            title: request.title ?? oldNode.title,
            content: request.content,
            summary: String(request.content.prefix(160)),
            tags: request.tags ?? oldNode.tags,
            metadata: oldNode.metadata,
            confidence: min(1.0, oldNode.confidence + 0.05),
            salience: min(1.0, oldNode.salience + 0.05),
            accessCount: oldNode.accessCount + 1,
            revision: oldNode.revision + 1,
            status: .active,
            supersededBy: nil,
            supersedesId: oldNode.id,
            sourceDocumentId: oldNode.sourceDocumentId,
            forgetAfter: oldNode.forgetAfter,
            createdAt: now,
            updatedAt: now,
            lastAccessedAt: now
        )
        oldNode.status = .superseded
        oldNode.supersededBy = newId
        oldNode.updatedAt = now

        nodesById[oldNode.id] = oldNode
        nodesById[newNode.id] = newNode

        recordSync(operation: .supersedeNode, namespace: oldNode.namespace, node: oldNode, targetId: oldNode.id, now: now)
        recordSync(operation: .upsertNode, namespace: newNode.namespace, node: newNode, now: now)
        _ = addEdge(
            fromId: newNode.id,
            toId: oldNode.id,
            kind: .updates,
            weight: 1.0,
            reason: request.reason ?? "superseded",
            now: now
        )
        return newNode
    }

    /// Marks a node forgotten (or removes it when `hardDelete` is true).
    @discardableResult
    public func forget(id: String, hardDelete: Bool = false, now: Date = Date()) -> MemoryNode? {
        guard var node = nodesById[id] else { return nil }
        node.status = .forgotten
        node.updatedAt = now
        if hardDelete {
            nodesById.removeValue(forKey: id)
            edgesById = edgesById.filter { $0.value.fromId != id && $0.value.toId != id }
        } else {
            nodesById[id] = node
        }
        recordSync(operation: .forgetNode, namespace: node.namespace, node: node, targetId: id, now: now)
        return node
    }

    // MARK: - Hybrid RRF Search (BM25 + Character Trigram Vector + Graph + Ebbinghaus Recency)

    public func search(
        query: String,
        namespace: String? = nil,
        limit: Int = 12,
        includeSuperseded: Bool = false,
        now: Date = Date()
    ) -> [HybridSearchHit] {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        let candidates = nodesById.values.filter { node in
            if let ns = namespace, !ns.isEmpty, node.namespace != ns { return false }
            if node.status == .forgotten || node.status == .expired { return false }
            if !includeSuperseded && node.isSuperseded { return false }
            return true
        }
        guard !candidates.isEmpty else { return [] }

        if trimmed.isEmpty {
            return candidates
                .sorted { $0.updatedAt > $1.updatedAt }
                .prefix(limit)
                .map { node in
                    let rec = HybridMath.ebbinghausRetention(
                        ageSeconds: now.timeIntervalSince(node.lastAccessedAt),
                        salience: node.salience,
                        confidence: node.confidence,
                        accessCount: node.accessCount
                    )
                    return HybridSearchHit(
                        node: node,
                        bm25Score: 0,
                        vectorScore: 0,
                        graphScore: 0,
                        recencyScore: rec,
                        rrfScore: rec * 0.015
                    )
                }
        }

        let queryTokens = HybridMath.tokenize(trimmed)
        let uniqueQueryTokens = Array(Set(queryTokens))
        let queryTri = HybridMath.trigramVector(trimmed)

        // Document tokenization & corpus statistics for Okapi BM25.
        var docTokensById: [String: [String]] = [:]
        var docFreq: [String: Int] = [:]
        var totalLength = 0

        for node in candidates {
            // Boost title & tags by repeating twice in BM25 bag-of-words.
            let weightedText = "\(node.title) \(node.title) \(node.tags.joined(separator: " ")) \(node.content)"
            let tokens = HybridMath.tokenize(weightedText)
            docTokensById[node.id] = tokens
            totalLength += tokens.count
            for term in Set(tokens) {
                docFreq[term, default: 0] += 1
            }
        }

        let nDocs = Double(candidates.count)
        let avgDocLen = max(1.0, Double(totalLength) / nDocs)
        let k1 = 1.5
        let b = 0.75

        var bm25Raw: [String: Double] = [:]
        var vectorRaw: [String: Double] = [:]
        var recencyRaw: [String: Double] = [:]
        var matchedById: [String: [String]] = [:]

        for node in candidates {
            let tokens = docTokensById[node.id] ?? []
            let docLen = Double(tokens.count)
            var termCounts: [String: Int] = [:]
            for token in tokens { termCounts[token, default: 0] += 1 }

            var bm25 = 0.0
            var matched: [String] = []
            for qTerm in uniqueQueryTokens {
                let tf = Double(termCounts[qTerm] ?? 0)
                if tf > 0 {
                    matched.append(qTerm)
                    let df = Double(docFreq[qTerm] ?? 0)
                    let idf = log(((nDocs - df + 0.5) / (df + 0.5)) + 1.0)
                    let denom = tf + k1 * (1.0 - b + b * (docLen / avgDocLen))
                    bm25 += idf * ((tf * (k1 + 1.0)) / max(0.0001, denom))
                }
            }
            bm25Raw[node.id] = bm25
            matchedById[node.id] = matched.sorted()

            let docTri = HybridMath.trigramVector("\(node.title) \(node.tags.joined(separator: " ")) \(node.content)")
            vectorRaw[node.id] = HybridMath.cosineSimilarity(queryTri, docTri)

            recencyRaw[node.id] = HybridMath.ebbinghausRetention(
                ageSeconds: now.timeIntervalSince(node.lastAccessedAt),
                salience: node.salience,
                confidence: node.confidence,
                accessCount: node.accessCount
            )
        }

        // Graph propagation score: neighbors of strong lexical/vector seeds receive boosted affinity.
        var adjacency: [String: [(String, Double)]] = [:]
        for edge in edgesById.values {
            adjacency[edge.fromId, default: []].append((edge.toId, edge.weight))
            adjacency[edge.toId, default: []].append((edge.fromId, edge.weight * 0.85))
        }

        let maxBM25 = max(0.0001, bm25Raw.values.max() ?? 1.0)
        var graphRaw: [String: Double] = [:]
        for node in candidates {
            let neighbors = adjacency[node.id] ?? []
            var propagated = 0.0
            for (neighborId, weight) in neighbors {
                let nbBm25 = (bm25Raw[neighborId] ?? 0.0) / maxBM25
                let nbVec = vectorRaw[neighborId] ?? 0.0
                propagated += weight * max(nbBm25, nbVec)
            }
            let degreeBonus = min(0.25, Double(neighbors.count) * 0.04)
            graphRaw[node.id] = min(1.0, propagated * 0.45 + degreeBonus)
        }

        // Compute deterministic ranks for Reciprocal Rank Fusion (RRF, k = 60).
        func ranks(from scores: [String: Double]) -> [String: Int] {
            let sorted = candidates.sorted { a, b in
                let sa = scores[a.id] ?? 0
                let sb = scores[b.id] ?? 0
                if abs(sa - sb) > 1e-9 { return sa > sb }
                return a.id < b.id
            }
            var map: [String: Int] = [:]
            for (idx, item) in sorted.enumerated() {
                map[item.id] = idx + 1
            }
            return map
        }

        let bm25Ranks = ranks(from: bm25Raw)
        let vecRanks = ranks(from: vectorRaw)
        let graphRanks = ranks(from: graphRaw)
        let recencyRanks = ranks(from: recencyRaw)
        let rrfK = 60.0

        var hits: [HybridSearchHit] = []
        for node in candidates {
            let bm25Score = bm25Raw[node.id] ?? 0
            let vectorScore = vectorRaw[node.id] ?? 0
            let graphScore = graphRaw[node.id] ?? 0
            let recencyScore = recencyRaw[node.id] ?? 0

            // Require some lexical, vector, or graph signal so pure unrelated items don't crowd out matches.
            let bm25Contrib = bm25Score > 0 ? 1.45 / (rrfK + Double(bm25Ranks[node.id] ?? 999)) : 0.0
            let vecContrib = vectorScore > 0.03 ? 1.25 / (rrfK + Double(vecRanks[node.id] ?? 999)) : 0.0
            let graphContrib = graphScore > 0.12 ? 0.55 / (rrfK + Double(graphRanks[node.id] ?? 999)) : 0.0
            let recencyContrib = 0.25 / (rrfK + Double(recencyRanks[node.id] ?? 999))

            let rrf = bm25Contrib + vecContrib + graphContrib + recencyContrib
            if bm25Score > 0 || vectorScore > 0.05 || graphScore > 0.20 {
                hits.append(
                    HybridSearchHit(
                        node: node,
                        bm25Score: bm25Score,
                        vectorScore: vectorScore,
                        graphScore: graphScore,
                        recencyScore: recencyScore,
                        rrfScore: rrf,
                        snippet: makeSnippet(for: node, matchedTerms: matchedById[node.id] ?? []),
                        matchedTerms: matchedById[node.id] ?? []
                    )
                )
            }
        }

        hits.sort { a, b in
            if abs(a.rrfScore - b.rrfScore) > 1e-9 { return a.rrfScore > b.rrfScore }
            return a.node.id < b.node.id
        }

        let topHits = Array(hits.prefix(max(1, limit)))
        // Touch accessed nodes for Ebbinghaus reinforcement.
        for hit in topHits {
            if var existing = nodesById[hit.node.id] {
                existing.accessCount += 1
                existing.lastAccessedAt = now
                nodesById[hit.node.id] = existing
            }
        }
        return topHits
    }

    // MARK: - Always-On Profile & Budgeted Recall

    public func profile(namespace: String = "default") -> UserProfile {
        let active = allNodes(namespace: namespace == "all" ? nil : namespace, includeInactive: false)
        var staticFacts: [ProfileEntry] = []
        var dynamicContext: [ProfileEntry] = []
        var buckets: [String: [ProfileEntry]] = [:]

        for node in active where node.kind == .memory {
            let bucket = node.tags.first ?? node.memoryClass.rawValue
            let entry = ProfileEntry(
                id: "prof-\(node.id)",
                memoryId: node.id,
                label: node.title.isEmpty ? node.memoryClass.displayName : node.title,
                value: node.content,
                memoryClass: node.memoryClass,
                confidence: node.confidence,
                bucket: bucket,
                updatedAt: node.updatedAt
            )
            if node.memoryClass.isStaticProfileClass {
                staticFacts.append(entry)
            } else {
                dynamicContext.append(entry)
            }
            buckets[bucket, default: []].append(entry)
        }

        staticFacts.sort { $0.confidence > $1.confidence }
        dynamicContext.sort { $0.updatedAt > $1.updatedAt }

        return UserProfile(
            namespace: namespace,
            staticFacts: Array(staticFacts.prefix(24)),
            dynamicContext: Array(dynamicContext.prefix(16)),
            buckets: buckets,
            generatedAt: Date()
        )
    }

    public func recall(
        query: String,
        namespace: String = "default",
        tokenBudget: Int = 2000,
        limit: Int = 10,
        includeProfile: Bool = true,
        now: Date = Date()
    ) -> RecallPack {
        let start = Date()
        let userProfile = includeProfile ? profile(namespace: namespace) : nil
        let rawHits = search(query: query, namespace: namespace == "all" ? nil : namespace, limit: limit, now: now)

        var lines: [String] = ["# Trove Recall Context", "Query: \(query)", ""]
        var usedTokens = HybridMath.estimateTokens(lines.joined(separator: "\n"))

        if let prof = userProfile, !prof.staticFacts.isEmpty {
            let header = "## Always-On Profile"
            let headerTokens = HybridMath.estimateTokens(header)
            if usedTokens + headerTokens <= tokenBudget {
                lines.append(header)
                usedTokens += headerTokens
                for fact in prof.staticFacts.prefix(5) {
                    let row = "- **\(fact.label)**: \(fact.value)"
                    let cost = HybridMath.estimateTokens(row)
                    if usedTokens + cost <= tokenBudget {
                        lines.append(row)
                        usedTokens += cost
                    }
                }
                lines.append("")
            }
        }

        var packedHits: [HybridSearchHit] = []
        let hitsHeader = "## Ranked Memories"
        if usedTokens + HybridMath.estimateTokens(hitsHeader) <= tokenBudget {
            lines.append(hitsHeader)
            usedTokens += HybridMath.estimateTokens(hitsHeader)
        }

        for hit in rawHits {
            let block = "- [\(hit.node.memoryClass.rawValue)] **\(hit.node.title)**: \(hit.node.content) (rrf: \(String(format: "%.4f", hit.rrfScore)))"
            let cost = HybridMath.estimateTokens(block)
            if usedTokens + cost <= tokenBudget {
                lines.append(block)
                usedTokens += cost
                packedHits.append(hit)
            }
        }

        let markdown = lines.joined(separator: "\n")
        let latencyMs = Date().timeIntervalSince(start) * 1000.0
        return RecallPack(
            query: query,
            namespace: namespace,
            tokenBudget: tokenBudget,
            usedTokens: usedTokens,
            profile: userProfile,
            hits: packedHits,
            contextMarkdown: markdown,
            latencyMs: latencyMs
        )
    }

    // MARK: - Dreaming Consolidation

    public func dream(namespace: String = "default", dryRun: Bool = false, now: Date = Date()) -> DreamReport {
        let started = now
        let active = allNodes(namespace: namespace == "all" ? nil : namespace, includeInactive: false)
        var expiredCount = 0
        var decayedCount = 0
        var duplicatesMerged = 0
        var edgesCreated = 0
        var newDerivations: [DreamDerivation] = []

        // 1. Expiration & Ebbinghaus decay sweep.
        for var node in active {
            if let forgetAfter = node.forgetAfter, forgetAfter <= now {
                expiredCount += 1
                if !dryRun {
                    node.status = .expired
                    node.updatedAt = now
                    nodesById[node.id] = node
                    recordSync(operation: .forgetNode, namespace: node.namespace, node: node, targetId: node.id, now: now)
                }
                continue
            }
            let retention = HybridMath.ebbinghausRetention(
                ageSeconds: now.timeIntervalSince(node.lastAccessedAt),
                salience: node.salience,
                confidence: node.confidence,
                accessCount: node.accessCount
            )
            if retention < 0.12 {
                decayedCount += 1
                if !dryRun {
                    node.salience = max(0.1, node.salience * 0.85)
                    nodesById[node.id] = node
                }
            }
        }

        // 2. Near-duplicate detection (character-trigram cosine >= 0.84).
        let remaining = allNodes(namespace: namespace == "all" ? nil : namespace, includeInactive: false)
            .filter { $0.kind == .memory }
        var vectors: [String: [String: Double]] = [:]
        for node in remaining {
            vectors[node.id] = HybridMath.trigramVector("\(node.title) \(node.content)")
        }

        var mergedIds: Set<String> = []
        if remaining.count > 1 {
            for i in 0..<(remaining.count - 1) {
                let a = remaining[i]
                if mergedIds.contains(a.id) { continue }
                for j in (i + 1)..<remaining.count {
                    let b = remaining[j]
                    if mergedIds.contains(b.id) { continue }
                    let sim = HybridMath.cosineSimilarity(vectors[a.id] ?? [:], vectors[b.id] ?? [:])
                    if sim >= 0.84 {
                        duplicatesMerged += 1
                        mergedIds.insert(b.id)
                        if !dryRun {
                            var superseded = b
                            superseded.status = .superseded
                            superseded.supersededBy = a.id
                            superseded.updatedAt = now
                            nodesById[b.id] = superseded
                            _ = addEdge(fromId: a.id, toId: b.id, kind: .updates, weight: sim, reason: "dream_dedup", now: now)
                            edgesCreated += 1
                        }
                    }
                }
            }
        }

        // 3. Tag-cluster synthesis into candidate DreamDerivations.
        var byTag: [String: [MemoryNode]] = [:]
        for node in remaining where !mergedIds.contains(node.id) {
            for tag in node.tags {
                byTag[tag, default: []].append(node)
            }
        }
        for (tag, cluster) in byTag.sorted(by: { $0.key < $1.key }) where cluster.count >= 2 {
            let titles = cluster.prefix(3).map(\.title).joined(separator: "; ")
            let derivation = DreamDerivation(
                title: "Synthesized \(tag.capitalized) Principle",
                content: "Consolidated pattern across \(cluster.count) memories in #\(tag): \(titles).",
                memoryClass: .convention,
                sourceNodeIds: cluster.map(\.id),
                confidence: min(0.95, (cluster.map(\.confidence).reduce(0, +) / Double(cluster.count)) + 0.04),
                decision: .pending
            )
            newDerivations.append(derivation)
        }

        if !dryRun && !newDerivations.isEmpty {
            pendingDerivations = newDerivations
        }

        return DreamReport(
            namespace: namespace,
            startedAt: started,
            completedAt: Date(),
            nodesScanned: active.count,
            duplicatesMerged: duplicatesMerged,
            decayedCount: decayedCount,
            expiredCount: expiredCount,
            edgesCreated: edgesCreated,
            derivations: newDerivations
        )
    }

    @discardableResult
    public func resolveDerivation(id: String, approve: Bool, now: Date = Date()) -> MemoryNode? {
        guard let idx = pendingDerivations.firstIndex(where: { $0.id == id }) else { return nil }
        var item = pendingDerivations[idx]
        item.decision = approve ? .approved : .declined
        pendingDerivations[idx] = item

        guard approve else { return nil }
        let created = remember(
            RememberRequest(
                namespace: "default",
                kind: .memory,
                memoryClass: item.memoryClass,
                title: item.title,
                content: item.content,
                tags: ["dream-derived"],
                confidence: item.confidence,
                salience: 0.85
            ),
            now: now
        )
        for sourceId in item.sourceNodeIds where nodesById[sourceId] != nil {
            _ = addEdge(fromId: created.id, toId: sourceId, kind: .derives, weight: 0.9, reason: "dream_approved", now: now)
        }
        return created
    }

    // MARK: - CRDT-Friendly Idempotent Sync

    public func exportSyncDelta(since cursor: UInt64 = 0, namespace: String? = nil) -> SyncDelta {
        let entries = changelog.filter { entry in
            entry.seq > cursor && (namespace == nil || entry.namespace == namespace)
        }
        let maxSeq = changelog.last?.seq ?? cursor
        return SyncDelta(cursor: maxSeq, deviceId: deviceId, generatedAt: Date(), entries: entries)
    }

    /// Applies an incoming `SyncDelta` idempotently using `entryId` deduplication and revision/LWW conflict resolution.
    public func applySyncDelta(_ delta: SyncDelta) -> SyncImportResult {
        var applied = 0
        var skipped = 0

        for entry in delta.entries.sorted(by: { $0.seq < $1.seq }) {
            if appliedEntryIds.contains(entry.entryId) {
                skipped += 1
                continue
            }

            switch entry.operation {
            case .upsertNode, .supersedeNode, .forgetNode:
                guard let incoming = entry.node else {
                    skipped += 1
                    continue
                }
                if let existing = nodesById[incoming.id] {
                    // LWW + revision precedence for CRDT convergence.
                    let shouldOverwrite =
                        incoming.revision > existing.revision ||
                        (incoming.revision == existing.revision && incoming.updatedAt > existing.updatedAt) ||
                        (incoming.status != .active && existing.status == .active)
                    if shouldOverwrite {
                        nodesById[incoming.id] = incoming
                        applied += 1
                    } else {
                        skipped += 1
                    }
                } else {
                    nodesById[incoming.id] = incoming
                    applied += 1
                }

            case .upsertEdge:
                guard let incomingEdge = entry.edge else {
                    skipped += 1
                    continue
                }
                if edgesById[incomingEdge.id] == nil {
                    edgesById[incomingEdge.id] = incomingEdge
                    applied += 1
                } else {
                    skipped += 1
                }

            case .deleteEdge:
                if let target = entry.targetId, edgesById.removeValue(forKey: target) != nil {
                    applied += 1
                } else {
                    skipped += 1
                }
            }

            appliedEntryIds.insert(entry.entryId)
            nextSeq = max(nextSeq, entry.seq + 1)
        }

        return SyncImportResult(applied: applied, skipped: skipped, newCursor: nextSeq - 1)
    }

    // MARK: - Atomic JSON Persistence (Linux / macOS / iOS)

    public func exportSnapshot() -> LocalStoreSnapshot {
        LocalStoreSnapshot(
            schemaVersion: 1,
            deviceId: deviceId,
            nextSeq: nextSeq,
            nodes: Array(nodesById.values).sorted { $0.id < $1.id },
            edges: Array(edgesById.values).sorted { $0.id < $1.id },
            changelog: changelog,
            appliedEntryIds: Array(appliedEntryIds).sorted(),
            pendingDerivations: pendingDerivations
        )
    }

    public func importSnapshot(_ snapshot: LocalStoreSnapshot) {
        nodesById = Dictionary(uniqueKeysWithValues: snapshot.nodes.map { ($0.id, $0) })
        edgesById = Dictionary(uniqueKeysWithValues: snapshot.edges.map { ($0.id, $0) })
        changelog = snapshot.changelog
        appliedEntryIds = Set(snapshot.appliedEntryIds)
        pendingDerivations = snapshot.pendingDerivations
        nextSeq = max(1, snapshot.nextSeq)
    }

    public func save(to url: URL) throws {
        let dir = url.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let data = try TroveJSON.makeEncoder().encode(exportSnapshot())
        try data.write(to: url, options: .atomic)
    }

    public func load(from url: URL) throws {
        let data = try Data(contentsOf: url)
        let snapshot = try TroveJSON.makeDecoder().decode(LocalStoreSnapshot.self, from: data)
        importSnapshot(snapshot)
    }

    // MARK: - Helpers & Curated Seed Corpus

    private func recordSync(
        operation: SyncOperation,
        namespace: String,
        node: MemoryNode? = nil,
        edge: MemoryEdge? = nil,
        targetId: String? = nil,
        now: Date
    ) {
        let entry = SyncEntry(
            seq: nextSeq,
            operation: operation,
            namespace: namespace,
            deviceId: deviceId,
            timestamp: now,
            node: node,
            edge: edge,
            targetId: targetId
        )
        nextSeq += 1
        changelog.append(entry)
        appliedEntryIds.insert(entry.entryId)
    }

    private func makeSnippet(for node: MemoryNode, matchedTerms: [String]) -> String {
        let content = node.content
        guard let firstTerm = matchedTerms.first,
              let range = content.lowercased().range(of: firstTerm) else {
            return String(content.prefix(180))
        }
        let dist = content.distance(from: content.startIndex, to: range.lowerBound)
        let startOffset = max(0, dist - 48)
        let startIdx = content.index(content.startIndex, offsetBy: startOffset)
        let slice = String(content[startIdx...].prefix(180))
        return startOffset > 0 ? "…\(slice)" : slice
    }

    /// Rich sample memory graph for offline demos, onboarding, and previews.
    public static func defaultSeedCorpus(now: Date = Date()) -> GraphView {
        let docArch = MemoryNode(
            id: "doc-architecture",
            namespace: "engineering",
            kind: .document,
            memoryClass: .reference,
            title: "Trove v1 Memory Architecture RFC",
            content: "SQLite WAL + FTS5 BM25 + subword feature-hash vectors + temporal fact-on-fact knowledge graph with Ebbinghaus decay and dreaming consolidation.",
            tags: ["architecture", "sqlite", "memory"],
            confidence: 0.98,
            salience: 0.95,
            createdAt: now.addingTimeInterval(-86_400 * 6),
            updatedAt: now.addingTimeInterval(-86_400 * 2)
        )
        let docDesign = MemoryNode(
            id: "doc-editorial-design",
            namespace: "design",
            kind: .document,
            memoryClass: .reference,
            title: "Editorial Paper-Light & Obsidian-Night Spec",
            content: "Supermemory-inspired editorial canvas (#FFFFFF / #F7F7F8) with ink #091120, cobalt #175CD4, dreaming violet #734FDE, and #050608 obsidian night mode.",
            tags: ["design", "typography", "theme"],
            confidence: 0.96,
            salience: 0.90,
            createdAt: now.addingTimeInterval(-86_400 * 4),
            updatedAt: now.addingTimeInterval(-86_400)
        )
        let memRrf = MemoryNode(
            id: "mem-hybrid-rrf",
            namespace: "engineering",
            kind: .memory,
            memoryClass: .decision,
            title: "Hybrid RRF Retrieval Fusion",
            content: "Combine BM25 lexical search, character-trigram vector cosine similarity, graph neighbor affinity, and Ebbinghaus recency with k=60 Reciprocal Rank Fusion.",
            tags: ["architecture", "retrieval"],
            confidence: 0.94,
            salience: 0.92,
            accessCount: 9,
            sourceDocumentId: "doc-architecture",
            createdAt: now.addingTimeInterval(-86_400 * 5),
            updatedAt: now.addingTimeInterval(-3_600 * 5)
        )
        let memLoopback = MemoryNode(
            id: "mem-loopback-security",
            namespace: "engineering",
            kind: .memory,
            memoryClass: .convention,
            title: "Loopback + Bearer Auth Default",
            content: "trove-server binds 127.0.0.1:7370 by default; remote LAN or Tailscale sync requires an explicit Bearer token.",
            tags: ["security", "sync"],
            confidence: 0.95,
            salience: 0.88,
            accessCount: 6,
            sourceDocumentId: "doc-architecture",
            createdAt: now.addingTimeInterval(-86_400 * 3),
            updatedAt: now.addingTimeInterval(-3_600 * 12)
        )
        let memOldPort = MemoryNode(
            id: "mem-old-port",
            namespace: "engineering",
            kind: .memory,
            memoryClass: .fact,
            title: "Legacy Port 4110",
            content: "Early prototype used port 4110 before unifying onto 7370.",
            tags: ["sync"],
            confidence: 0.55,
            salience: 0.40,
            revision: 1,
            status: .superseded,
            supersededBy: "mem-loopback-security",
            createdAt: now.addingTimeInterval(-86_400 * 30),
            updatedAt: now.addingTimeInterval(-86_400 * 15)
        )
        let memGotcha = MemoryNode(
            id: "mem-linux-foundation-net",
            namespace: "engineering",
            kind: .memory,
            memoryClass: .gotcha,
            title: "Swift Linux FoundationNetworking",
            content: "Always guard URLSession and URLRequest imports with #if canImport(FoundationNetworking) so TroveKit compiles cleanly on both Linux CI and Apple SDKs.",
            tags: ["swift", "architecture"],
            confidence: 0.97,
            salience: 0.91,
            accessCount: 7,
            createdAt: now.addingTimeInterval(-86_400 * 2),
            updatedAt: now.addingTimeInterval(-1_800)
        )
        let memPref = MemoryNode(
            id: "mem-editorial-pref",
            namespace: "design",
            kind: .memory,
            memoryClass: .preference,
            title: "Newsreader + Geist Typography",
            content: "Use Newsreader editorial serif for display headlines, Geist sans for UI chrome, and Geist Mono for scores, timestamps, and graph coordinates.",
            tags: ["design", "typography"],
            confidence: 0.93,
            salience: 0.87,
            accessCount: 5,
            sourceDocumentId: "doc-editorial-design",
            createdAt: now.addingTimeInterval(-86_400 * 3),
            updatedAt: now.addingTimeInterval(-7_200)
        )
        let memDream = MemoryNode(
            id: "mem-dream-derivation",
            namespace: "engineering",
            kind: .memory,
            memoryClass: .episode,
            title: "Nightly Dreaming Consolidation Pass",
            content: "Dreaming sweeps expired forget_after nodes, merges cosine>=0.84 duplicates, and drafts convention derivations for user approval.",
            tags: ["architecture", "dreaming"],
            confidence: 0.90,
            salience: 0.84,
            accessCount: 4,
            createdAt: now.addingTimeInterval(-86_400),
            updatedAt: now.addingTimeInterval(-900)
        )

        let edges: [MemoryEdge] = [
            MemoryEdge(id: "edge-1", fromId: "doc-architecture", toId: "mem-hybrid-rrf", kind: .contains),
            MemoryEdge(id: "edge-2", fromId: "doc-architecture", toId: "mem-loopback-security", kind: .contains),
            MemoryEdge(id: "edge-3", fromId: "mem-loopback-security", toId: "mem-old-port", kind: .updates, reason: "Unified on :7370"),
            MemoryEdge(id: "edge-4", fromId: "mem-dream-derivation", toId: "mem-hybrid-rrf", kind: .derives, reason: "Uses trigram similarity"),
            MemoryEdge(id: "edge-5", fromId: "mem-linux-foundation-net", toId: "mem-loopback-security", kind: .dependsOn),
            MemoryEdge(id: "edge-6", fromId: "doc-editorial-design", toId: "mem-editorial-pref", kind: .contains),
            MemoryEdge(id: "edge-7", fromId: "mem-editorial-pref", toId: "mem-dream-derivation", kind: .references),
        ]

        return GraphView(
            namespace: "all",
            nodes: [docArch, docDesign, memRrf, memLoopback, memOldPort, memGotcha, memPref, memDream],
            edges: edges,
            generatedAt: now
        )
    }
}

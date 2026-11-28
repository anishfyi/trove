import Foundation

// MARK: - Geometry Primitives (CoreGraphics-free for Linux & Apple portability)

public struct GraphPoint: Codable, Sendable, Equatable, Hashable {
    public var x: Double
    public var y: Double

    public init(x: Double, y: Double) {
        self.x = x
        self.y = y
    }

    public func distance(to other: GraphPoint) -> Double {
        let dx = x - other.x
        let dy = y - other.y
        return (dx * dx + dy * dy).squareRoot()
    }
}

public struct GraphSize: Codable, Sendable, Equatable {
    public var width: Double
    public var height: Double

    public init(width: Double, height: Double) {
        self.width = width
        self.height = height
    }
}

public struct GraphRect: Codable, Sendable, Equatable {
    public var minX: Double
    public var minY: Double
    public var maxX: Double
    public var maxY: Double

    public var width: Double { max(0, maxX - minX) }
    public var height: Double { max(0, maxY - minY) }
    public var center: GraphPoint { GraphPoint(x: (minX + maxX) / 2.0, y: (minY + maxY) / 2.0) }

    public init(minX: Double, minY: Double, maxX: Double, maxY: Double) {
        self.minX = minX
        self.minY = minY
        self.maxX = maxX
        self.maxY = maxY
    }

    public static let zero = GraphRect(minX: 0, minY: 0, maxX: 0, maxY: 0)
}

public struct CameraTransform: Codable, Sendable, Equatable {
    public var offsetX: Double
    public var offsetY: Double
    public var scale: Double

    public init(offsetX: Double = 0, offsetY: Double = 0, scale: Double = 1.0) {
        self.offsetX = offsetX
        self.offsetY = offsetY
        self.scale = scale
    }

    public func project(_ point: GraphPoint) -> GraphPoint {
        GraphPoint(x: point.x * scale + offsetX, y: point.y * scale + offsetY)
    }
}

// MARK: - Graph Layout Models

public enum GraphNodeShape: String, Codable, Sendable, Equatable {
    case documentRect = "document_rect"
    case memoryHexagon = "memory_hexagon"
}

public struct GraphScopeFilter: Codable, Sendable, Equatable {
    public var namespaces: Set<String>?
    public var classes: Set<MemoryClass>?
    public var edgeKinds: Set<EdgeKind>?
    public var includeSuperseded: Bool
    public var includeForgotten: Bool
    public var searchQuery: String?

    public init(
        namespaces: Set<String>? = nil,
        classes: Set<MemoryClass>? = nil,
        edgeKinds: Set<EdgeKind>? = nil,
        includeSuperseded: Bool = false,
        includeForgotten: Bool = false,
        searchQuery: String? = nil
    ) {
        self.namespaces = namespaces
        self.classes = classes
        self.edgeKinds = edgeKinds
        self.includeSuperseded = includeSuperseded
        self.includeForgotten = includeForgotten
        self.searchQuery = searchQuery
    }

    public static let activeDefault = GraphScopeFilter()
}

public struct PositionedNode: Sendable, Equatable, Identifiable {
    public var id: String { node.id }
    public let node: MemoryNode
    public var center: GraphPoint
    public let width: Double
    public let height: Double
    public let shape: GraphNodeShape
    public let layer: Int
    public let degree: Int

    public var boundingRadius: Double {
        0.5 * (width * width + height * height).squareRoot()
    }

    public var rect: GraphRect {
        GraphRect(
            minX: center.x - width / 2.0,
            minY: center.y - height / 2.0,
            maxX: center.x + width / 2.0,
            maxY: center.y + height / 2.0
        )
    }

    /// Flat-top hexagon vertices for memory nodes (empty for document rectangles).
    public var hexVertices: [GraphPoint] {
        guard shape == .memoryHexagon else { return [] }
        return MemoryGraphLayoutEngine.hexagonVertices(center: center, radius: width / 2.0)
    }
}

public struct PositionedEdge: Sendable, Equatable, Identifiable {
    public var id: String { edge.id }
    public let edge: MemoryEdge
    public let start: GraphPoint
    public let end: GraphPoint
    public let control1: GraphPoint
    public let control2: GraphPoint
}

public struct GraphLineage: Sendable, Equatable {
    public let focusId: String
    public let parents: [MemoryNode]
    public let children: [MemoryNode]
    public let siblings: [MemoryNode]
    public let revisionChain: [MemoryNode]
}

public struct GraphLayoutResult: Sendable, Equatable {
    public let nodes: [PositionedNode]
    public let edges: [PositionedEdge]
    public let bounds: GraphRect
    public let layerCount: Int

    public static let empty = GraphLayoutResult(nodes: [], edges: [], bounds: .zero, layerCount: 0)
}

// MARK: - Deterministic Cross-Platform Graph Layout Engine

/// Pure deterministic layered-DAG + force-relaxed layout engine for Trove's Memory Graph.
public struct MemoryGraphLayoutEngine: Sendable {
    public struct Configuration: Sendable, Equatable {
        public var layerSpacingX: Double
        public var nodeSpacingY: Double
        public var documentWidth: Double
        public var documentHeight: Double
        public var memoryDiameter: Double
        public var relaxationIterations: Int
        public var minClearance: Double

        public init(
            layerSpacingX: Double = 260,
            nodeSpacingY: Double = 148,
            documentWidth: Double = 176,
            documentHeight: Double = 78,
            memoryDiameter: Double = 96,
            relaxationIterations: Int = 24,
            minClearance: Double = 24
        ) {
            self.layerSpacingX = layerSpacingX
            self.nodeSpacingY = nodeSpacingY
            self.documentWidth = documentWidth
            self.documentHeight = documentHeight
            self.memoryDiameter = memoryDiameter
            self.relaxationIterations = relaxationIterations
            self.minClearance = minClearance
        }

        public static let `default` = Configuration()
    }

    public let config: Configuration

    public init(config: Configuration = .default) {
        self.config = config
    }

    /// Generates 6 flat-top hexagon vertices around `center`.
    public static func hexagonVertices(center: GraphPoint, radius: Double) -> [GraphPoint] {
        (0..<6).map { index in
            let angle = (Double(index) * 60.0) * .pi / 180.0
            return GraphPoint(
                x: center.x + radius * cos(angle),
                y: center.y + radius * sin(angle)
            )
        }
    }

    /// Computes a deterministic non-overlapping layout for `graph` under `filter`.
    public func layout(graph: GraphView, filter: GraphScopeFilter = .activeDefault) -> GraphLayoutResult {
        // 1. Filter nodes deterministically sorted by ID.
        let queryLower = filter.searchQuery?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let filteredNodes = graph.nodes.filter { node in
            if let namespaces = filter.namespaces, !namespaces.isEmpty, !namespaces.contains(node.namespace) {
                return false
            }
            if let classes = filter.classes, !classes.isEmpty, node.kind == .memory, !classes.contains(node.memoryClass) {
                return false
            }
            if !filter.includeSuperseded && node.isSuperseded {
                return false
            }
            if !filter.includeForgotten && node.isForgotten {
                return false
            }
            if let q = queryLower, !q.isEmpty {
                let hay = "\(node.title) \(node.content) \(node.tags.joined(separator: " "))".lowercased()
                if !hay.contains(q) {
                    return false
                }
            }
            return true
        }.sorted { lhs, rhs in
            if lhs.kind != rhs.kind { return lhs.kind == .document }
            return lhs.id < rhs.id
        }

        guard !filteredNodes.isEmpty else { return .empty }

        let visibleIds = Set(filteredNodes.map(\.id))
        let filteredEdges = graph.edges.filter { edge in
            guard visibleIds.contains(edge.fromId), visibleIds.contains(edge.toId), edge.fromId != edge.toId else {
                return false
            }
            if let kinds = filter.edgeKinds, !kinds.isEmpty, !kinds.contains(edge.kind) {
                return false
            }
            return true
        }.sorted { $0.id < $1.id }

        // 2. Compute degrees and layered DAG ranks (Kahn-like longest path with deterministic cycle breaking).
        var incoming: [String: [String]] = [:]
        var outgoing: [String: [String]] = [:]
        var degree: [String: Int] = [:]
        for node in filteredNodes {
            incoming[node.id] = []
            outgoing[node.id] = []
            degree[node.id] = 0
        }
        for edge in filteredEdges {
            outgoing[edge.fromId, default: []].append(edge.toId)
            incoming[edge.toId, default: []].append(edge.fromId)
            degree[edge.fromId, default: 0] += 1
            degree[edge.toId, default: 0] += 1
        }

        var layers: [String: Int] = [:]
        for node in filteredNodes {
            // Documents anchor layer 0; memories start at layer 1 if they have parents or layer 0 if standalone.
            if node.kind == .document {
                layers[node.id] = 0
            } else if !(incoming[node.id]?.isEmpty ?? true) {
                layers[node.id] = 1
            } else {
                layers[node.id] = 0
            }
        }

        // Longest-path relaxation bounded by N iterations so cycles converge deterministically.
        let maxLayer = max(1, min(filteredNodes.count - 1, 8))
        for _ in 0..<filteredNodes.count {
            var changed = false
            for edge in filteredEdges {
                let fromLayer = layers[edge.fromId] ?? 0
                let targetMin = min(maxLayer, fromLayer + 1)
                if (layers[edge.toId] ?? 0) < targetMin {
                    layers[edge.toId] = targetMin
                    changed = true
                }
            }
            if !changed { break }
        }

        // 3. Group nodes into layers and compute initial coordinates.
        var groupedByLayer: [Int: [MemoryNode]] = [:]
        for node in filteredNodes {
            let layer = layers[node.id] ?? 0
            groupedByLayer[layer, default: []].append(node)
        }
        let sortedLayerKeys = groupedByLayer.keys.sorted()

        var positions: [String: GraphPoint] = [:]
        var sizes: [String: (Double, Double, GraphNodeShape)] = [:]

        for (colIndex, layerKey) in sortedLayerKeys.enumerated() {
            var columnNodes = groupedByLayer[layerKey] ?? []
            // Sort by barycenter of already-placed parents, breaking ties deterministically by ID.
            columnNodes.sort { a, b in
                let aParents = (incoming[a.id] ?? []).compactMap { positions[$0]?.y }
                let bParents = (incoming[b.id] ?? []).compactMap { positions[$0]?.y }
                let aBary = aParents.isEmpty ? nil : (aParents.reduce(0, +) / Double(aParents.count))
                let bBary = bParents.isEmpty ? nil : (bParents.reduce(0, +) / Double(bParents.count))
                if let ay = aBary, let by = bBary, abs(ay - by) > 0.001 {
                    return ay < by
                }
                return a.id < b.id
            }

            let count = columnNodes.count
            let totalHeight = Double(max(0, count - 1)) * config.nodeSpacingY
            let startY = -totalHeight / 2.0
            let x = Double(colIndex) * config.layerSpacingX

            for (rowIndex, node) in columnNodes.enumerated() {
                let y = startY + Double(rowIndex) * config.nodeSpacingY
                positions[node.id] = GraphPoint(x: x, y: y)
                if node.kind == .document {
                    sizes[node.id] = (config.documentWidth, config.documentHeight, .documentRect)
                } else {
                    sizes[node.id] = (config.memoryDiameter, config.memoryDiameter, .memoryHexagon)
                }
            }
        }

        // 4. Deterministic force-relaxation (vertical spring attraction to connected neighbors + repulsion)
        // followed by guaranteed pairwise separation pass.
        let orderedIds = filteredNodes.map(\.id)
        for iter in 0..<config.relaxationIterations {
            let damping = 0.25 * (1.0 - Double(iter) / Double(config.relaxationIterations + 4))
            var dyAccum: [String: Double] = [:]

            for edge in filteredEdges {
                guard let p1 = positions[edge.fromId], let p2 = positions[edge.toId] else { continue }
                let pull = (p2.y - p1.y) * 0.14 * max(0.3, edge.weight)
                dyAccum[edge.fromId, default: 0] += pull
                dyAccum[edge.toId, default: 0] -= pull
            }

            for id in orderedIds {
                guard var point = positions[id] else { continue }
                point.y += (dyAccum[id] ?? 0) * damping
                positions[id] = point
            }

            resolveOverlaps(orderedIds: orderedIds, positions: &positions, sizes: sizes)
        }

        // Final strict overlap resolution passes to guarantee zero collisions even in dense graphs.
        for _ in 0..<12 {
            let moved = resolveOverlaps(orderedIds: orderedIds, positions: &positions, sizes: sizes)
            if !moved { break }
        }

        // 5. Build positioned nodes & bounds.
        var positionedNodes: [PositionedNode] = []
        var minX = Double.infinity
        var minY = Double.infinity
        var maxX = -Double.infinity
        var maxY = -Double.infinity

        for node in filteredNodes {
            let center = positions[node.id] ?? GraphPoint(x: 0, y: 0)
            let (w, h, shape) = sizes[node.id] ?? (config.memoryDiameter, config.memoryDiameter, .memoryHexagon)
            let positioned = PositionedNode(
                node: node,
                center: center,
                width: w,
                height: h,
                shape: shape,
                layer: layers[node.id] ?? 0,
                degree: degree[node.id] ?? 0
            )
            positionedNodes.append(positioned)
            let rect = positioned.rect
            minX = min(minX, rect.minX)
            minY = min(minY, rect.minY)
            maxX = max(maxX, rect.maxX)
            maxY = max(maxY, rect.maxY)
        }

        // 6. Compute curved Bezier paths for edges, separating reciprocal/parallel edges cleanly.
        var pairCounts: [String: Int] = [:]
        var positionedEdges: [PositionedEdge] = []
        for edge in filteredEdges {
            guard let start = positions[edge.fromId], let end = positions[edge.toId] else { continue }
            let pairKey = edge.fromId < edge.toId ? "\(edge.fromId)|\(edge.toId)" : "\(edge.toId)|\(edge.fromId)"
            let seen = pairCounts[pairKey, default: 0]
            pairCounts[pairKey] = seen + 1

            let dx = end.x - start.x
            let dy = end.y - start.y
            let dist = max(1.0, (dx * dx + dy * dy).squareRoot())
            let nx = -dy / dist
            let ny = dx / dist
            let curveMagnitude = seen == 0 ? 18.0 : Double(seen) * 34.0 * (seen % 2 == 0 ? 1.0 : -1.0)

            let c1 = GraphPoint(
                x: start.x + dx * 0.35 + nx * curveMagnitude,
                y: start.y + dy * 0.35 + ny * curveMagnitude
            )
            let c2 = GraphPoint(
                x: start.x + dx * 0.65 + nx * curveMagnitude,
                y: start.y + dy * 0.65 + ny * curveMagnitude
            )
            positionedEdges.append(PositionedEdge(edge: edge, start: start, end: end, control1: c1, control2: c2))
        }

        let bounds = GraphRect(
            minX: minX.isFinite ? minX : 0,
            minY: minY.isFinite ? minY : 0,
            maxX: maxX.isFinite ? maxX : 0,
            maxY: maxY.isFinite ? maxY : 0
        )

        return GraphLayoutResult(
            nodes: positionedNodes,
            edges: positionedEdges,
            bounds: bounds,
            layerCount: sortedLayerKeys.count
        )
    }

    /// Queries immediate parents, children, siblings, and supersession revision chain for `nodeId`.
    public func lineage(for nodeId: String, in graph: GraphView) -> GraphLineage {
        let byId = Dictionary(uniqueKeysWithValues: graph.nodes.map { ($0.id, $0) })

        let parentIds = Set(graph.edges.filter { $0.toId == nodeId }.map(\.fromId))
        let childIds = Set(graph.edges.filter { $0.fromId == nodeId }.map(\.toId))

        var siblingIds: Set<String> = []
        if !parentIds.isEmpty {
            for edge in graph.edges where parentIds.contains(edge.fromId) && edge.toId != nodeId {
                siblingIds.insert(edge.toId)
            }
        }

        // Build chronological revision chain via `supersedesId` / `supersededBy` + `.updates` edges.
        var chainIds: [String] = []
        var visited: Set<String> = []
        if var cursor = byId[nodeId] {
            // Walk backward to oldest ancestor.
            while let prevId = cursor.supersedesId ?? graph.edges.first(where: { $0.kind == .updates && $0.fromId == cursor.id })?.toId,
                  !visited.contains(prevId),
                  let prev = byId[prevId] {
                visited.insert(cursor.id)
                cursor = prev
            }
            // Walk forward collecting revisions.
            visited.removeAll()
            var forward: MemoryNode? = cursor
            while let current = forward, !visited.contains(current.id) {
                visited.insert(current.id)
                chainIds.append(current.id)
                let nextId = current.supersededBy ?? graph.edges.first(where: { $0.kind == .updates && $0.toId == current.id })?.fromId
                forward = nextId.flatMap { byId[$0] }
            }
        }

        return GraphLineage(
            focusId: nodeId,
            parents: parentIds.compactMap { byId[$0] }.sorted { $0.id < $1.id },
            children: childIds.compactMap { byId[$0] }.sorted { $0.id < $1.id },
            siblings: siblingIds.compactMap { byId[$0] }.sorted { $0.id < $1.id },
            revisionChain: chainIds.compactMap { byId[$0] }
        )
    }

    /// Computes a camera transform fitting `layout.bounds` cleanly inside `viewport` with `padding`.
    public func fitCamera(for layout: GraphLayoutResult, viewport: GraphSize, padding: Double = 48.0) -> CameraTransform {
        guard !layout.nodes.isEmpty, viewport.width > 0, viewport.height > 0 else {
            return CameraTransform(offsetX: viewport.width / 2.0, offsetY: viewport.height / 2.0, scale: 1.0)
        }
        let availW = max(40.0, viewport.width - padding * 2.0)
        let availH = max(40.0, viewport.height - padding * 2.0)
        let contentW = max(1.0, layout.bounds.width)
        let contentH = max(1.0, layout.bounds.height)
        let scale = min(1.35, min(availW / contentW, availH / contentH))
        let center = layout.bounds.center
        return CameraTransform(
            offsetX: viewport.width / 2.0 - center.x * scale,
            offsetY: viewport.height / 2.0 - center.y * scale,
            scale: scale
        )
    }

    @discardableResult
    private func resolveOverlaps(
        orderedIds: [String],
        positions: inout [String: GraphPoint],
        sizes: [String: (Double, Double, GraphNodeShape)]
    ) -> Bool {
        var moved = false
        let count = orderedIds.count
        guard count > 1 else { return false }

        for i in 0..<(count - 1) {
            let idA = orderedIds[i]
            guard var posA = positions[idA], let sizeA = sizes[idA] else { continue }
            let radA = 0.5 * max(sizeA.0, sizeA.1)

            for j in (i + 1)..<count {
                let idB = orderedIds[j]
                guard var posB = positions[idB], let sizeB = sizes[idB] else { continue }
                let radB = 0.5 * max(sizeB.0, sizeB.1)
                let minDist = radA + radB + config.minClearance

                let dx = posB.x - posA.x
                let dy = posB.y - posA.y
                let dist = (dx * dx + dy * dy).squareRoot()

                if dist < minDist {
                    moved = true
                    let overlap = (minDist - dist) / 2.0 + 0.5
                    let ux: Double
                    let uy: Double
                    if dist < 0.0001 {
                        // Deterministic vertical push when centers coincide.
                        ux = 0.0
                        uy = 1.0
                    } else {
                        ux = dx / dist
                        uy = dy / dist
                    }
                    posA.x -= ux * overlap
                    posA.y -= uy * overlap
                    posB.x += ux * overlap
                    posB.y += uy * overlap
                    positions[idA] = posA
                    positions[idB] = posB
                }
            }
        }
        return moved
    }
}

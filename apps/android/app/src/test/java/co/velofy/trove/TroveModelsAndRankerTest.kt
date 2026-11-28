package co.velofy.trove

import co.velofy.trove.data.DreamReport
import co.velofy.trove.data.EdgeKind
import co.velofy.trove.data.GraphView
import co.velofy.trove.data.HealthStatus
import co.velofy.trove.data.HybridSearchHit
import co.velofy.trove.data.IngestRequest
import co.velofy.trove.data.MemoryClass
import co.velofy.trove.data.MemoryEdge
import co.velofy.trove.data.MemoryNode
import co.velofy.trove.data.ProfileItem
import co.velofy.trove.data.RecallPack
import co.velofy.trove.data.ScoreBreakdown
import co.velofy.trove.data.SearchMode
import co.velofy.trove.data.SyncDelta
import co.velofy.trove.data.SyncEntry
import co.velofy.trove.data.SyncOp
import co.velofy.trove.data.TroveJson
import co.velofy.trove.data.TroveRanker
import co.velofy.trove.data.UserProfile
import kotlinx.serialization.encodeToString
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import kotlin.math.hypot

class TroveModelsAndRankerTest {

    @Test
    fun `unified v1 models round-trip cleanly via Kotlinx Serialization`() {
        val now = 1_735_000_000_000L
        val node = MemoryNode(
            id = "mem_001",
            namespace = "engineering",
            title = "SQLite WAL Architecture",
            content = "Trove persists memories locally in SQLite WAL mode with FTS indexing.",
            memoryClass = MemoryClass.DECISION,
            isDocument = false,
            confidence = 0.94,
            stabilityDays = 28.0,
            accessCount = 5,
            createdAtMs = now - 86_400_000L,
            updatedAtMs = now,
            lastAccessedAtMs = now,
            sourceUrl = "https://trove.velofy.co/arch",
            tags = listOf("sqlite", "local-first"),
            lamportClock = 42L
        )
        val edge = MemoryEdge(
            id = "edge_001",
            namespace = "engineering",
            sourceId = "mem_001",
            targetId = "doc_001",
            kind = EdgeKind.UPDATES,
            weight = 0.95,
            rationale = "Supersedes initial draft",
            createdAtMs = now,
            lamportClock = 43L
        )

        val nodeJson = TroveJson.encodeToString(node)
        assertTrue(nodeJson.contains("\"memory_class\":\"decision\""))
        assertTrue(nodeJson.contains("\"lamport_clock\":42"))
        assertEquals(node, TroveJson.decodeFromString<MemoryNode>(nodeJson))

        val edgeJson = TroveJson.encodeToString(edge)
        assertTrue(edgeJson.contains("\"kind\":\"updates\""))
        assertEquals(edge, TroveJson.decodeFromString<MemoryEdge>(edgeJson))

        val delta = SyncDelta(
            namespace = "engineering",
            deviceId = "android-test-1",
            sinceCursor = 10L,
            newCursor = 15L,
            lamportClock = 43L,
            entries = listOf(
                SyncEntry(
                    seq = 15L,
                    namespace = "engineering",
                    lamportClock = 43L,
                    deviceId = "android-test-1",
                    op = SyncOp.UPSERT_NODE,
                    nodeId = node.id,
                    payloadJson = nodeJson,
                    timestampMs = now
                )
            ),
            nodes = listOf(node),
            edges = listOf(edge)
        )
        val decodedDelta = TroveJson.decodeFromString<SyncDelta>(TroveJson.encodeToString(delta))
        assertEquals(delta, decodedDelta)

        val profile = UserProfile(
            namespace = "engineering",
            staticFacts = listOf(ProfileItem(id = node.id, statement = node.content, confidence = 0.94)),
            dynamicContext = emptyList(),
            buckets = mapOf("decisions" to listOf(ProfileItem(id = node.id, statement = node.content))),
            summary = "Prefers local-first SQLite",
            updatedAtMs = now
        )
        assertEquals(profile, TroveJson.decodeFromString<UserProfile>(TroveJson.encodeToString(profile)))

        val pack = RecallPack(
            namespace = "engineering",
            query = "sqlite wal",
            charBudget = 2000,
            usedChars = 128,
            formattedContext = "# Trove Memory Recall",
            hits = listOf(
                HybridSearchHit(
                    memory = node,
                    snippet = node.content,
                    rank = 1,
                    score = 1.0,
                    breakdown = ScoreBreakdown(bm25 = 0.9, vector = 0.85, graph = 0.5, recency = 0.99, rrfCombined = 0.015)
                )
            ),
            profileSummary = profile.summary,
            generatedAtMs = now
        )
        assertEquals(pack, TroveJson.decodeFromString<RecallPack>(TroveJson.encodeToString(pack)))
        assertEquals(32, pack.estimatedTokens)

        val dream = DreamReport(
            namespace = "engineering",
            ranAtMs = now,
            memoriesScanned = 12,
            clustersFound = 2,
            inferredMemories = listOf(node.copy(id = "dream_1", memoryClass = MemoryClass.INFERRED, isInferred = true, approved = false)),
            derivedEdges = listOf(edge.copy(kind = EdgeKind.DERIVES)),
            contradictionsDetected = 1,
            decayedCount = 3,
            summary = "Consolidated 2 clusters"
        )
        assertEquals(dream, TroveJson.decodeFromString<DreamReport>(TroveJson.encodeToString(dream)))

        val health = HealthStatus(status = "ok", version = "0.1.0", engine = "trove-server", namespaceCount = 3, totalMemories = 420, uptimeSecs = 9001)
        assertEquals(health, TroveJson.decodeFromString<HealthStatus>(TroveJson.encodeToString(health)))

        val ingest = IngestRequest(content = "Use Jetpack Compose UDF", title = "Compose Rule", memoryClass = MemoryClass.PROCEDURE, tags = listOf("android"))
        assertEquals(ingest, TroveJson.decodeFromString<IngestRequest>(TroveJson.encodeToString(ingest)))

        val graph = GraphView(namespace = "engineering", nodes = listOf(node), edges = listOf(edge), generatedAtMs = now)
        assertEquals(graph, TroveJson.decodeFromString<GraphView>(TroveJson.encodeToString(graph)))
    }

    @Test
    fun `ebbinghaus temporal decay is monotonic and strengthens with rehearsals and confidence`() {
        val now = 1_735_000_000_000L
        val day = 86_400_000L

        val fresh = TroveRanker.ebbinghausRetention(
            lastAccessedAtMs = now,
            nowMs = now,
            baseStabilityDays = 14.0,
            accessCount = 1,
            confidence = 0.85
        )
        assertEquals(1.0, fresh, 1e-6)

        val day7 = TroveRanker.ebbinghausRetention(now - 7 * day, now, baseStabilityDays = 14.0, accessCount = 1, confidence = 0.85)
        val day30 = TroveRanker.ebbinghausRetention(now - 30 * day, now, baseStabilityDays = 14.0, accessCount = 1, confidence = 0.85)
        val day90 = TroveRanker.ebbinghausRetention(now - 90 * day, now, baseStabilityDays = 14.0, accessCount = 1, confidence = 0.85)

        assertTrue(fresh > day7 && day7 > day30 && day30 > day90, "Retention must monotonically decay over time")
        assertTrue(day90 > 0.0 && day90 < 0.25)

        val rehearsedDay30 = TroveRanker.ebbinghausRetention(now - 30 * day, now, baseStabilityDays = 14.0, accessCount = 12, confidence = 0.85)
        assertTrue(rehearsedDay30 > day30, "Frequently accessed memory must decay slower")

        val highConfDay30 = TroveRanker.ebbinghausRetention(now - 30 * day, now, baseStabilityDays = 14.0, accessCount = 1, confidence = 0.99)
        val lowConfDay30 = TroveRanker.ebbinghausRetention(now - 30 * day, now, baseStabilityDays = 14.0, accessCount = 1, confidence = 0.30)
        assertTrue(highConfDay30 > lowConfDay30, "Higher confidence memory should retain longer")
    }

    @Test
    fun `character trigram cosine similarity captures lexical and morphological similarity`() {
        val identical = TroveRanker.trigramCosine("Jetpack Compose Canvas", "Jetpack Compose Canvas")
        assertEquals(1.0, identical, 1e-6)

        val close = TroveRanker.trigramCosine("Jetpack Compose memory graph", "Compose graph memory nodes")
        val unrelated = TroveRanker.trigramCosine("Jetpack Compose memory graph", "Sourdough fermentation bakery recipe")

        assertTrue(close > 0.35, "Related query should have substantial trigram similarity, got $close")
        assertTrue(close > unrelated * 3.0, "Related ($close) should vastly outrank unrelated ($unrelated)")
        assertEquals(0.0, TroveRanker.trigramCosine("", "anything"), 1e-6)
    }

    @Test
    fun `hybrid RRF fusion ranks relevant active memories above superseded and unrelated ones`() {
        val now = 1_735_000_000_000L
        val day = 86_400_000L

        val canonical = MemoryNode(
            id = "m_canonical",
            title = "Tailscale Sync Protocol",
            content = "Trove Android syncs Lamport deltas over Tailscale to trove-server with Bearer auth.",
            memoryClass = MemoryClass.DECISION,
            confidence = 0.95,
            accessCount = 6,
            createdAtMs = now - 2 * day,
            updatedAtMs = now - 3_600_000L,
            lastAccessedAtMs = now - 3_600_000L,
            tags = listOf("sync", "tailscale")
        )
        val superseded = canonical.copy(
            id = "m_old",
            title = "Old Sync Draft",
            isSuperseded = true,
            supersededBy = canonical.id,
            lastAccessedAtMs = now - 20 * day,
            accessCount = 1
        )
        val docNode = MemoryNode(
            id = "doc_sync",
            title = "Sync Architecture Document",
            content = "Complete specification of conflict-free Lamport delta reconciliation and cursor tracking across devices.",
            memoryClass = MemoryClass.DOCUMENT,
            isDocument = true,
            confidence = 0.96,
            createdAtMs = now - 5 * day,
            updatedAtMs = now - 2 * day,
            lastAccessedAtMs = now - 2 * day,
            tags = listOf("sync", "lamport")
        )
        val unrelated = MemoryNode(
            id = "m_coffee",
            title = "Espresso Dial-In",
            content = "Grind Ethiopian beans at setting 14 for 28 second extraction at 93C.",
            memoryClass = MemoryClass.PREFERENCE,
            confidence = 0.9,
            createdAtMs = now - day,
            updatedAtMs = now - day,
            lastAccessedAtMs = now - day,
            tags = listOf("coffee")
        )

        val edges = listOf(
            MemoryEdge(id = "e1", sourceId = canonical.id, targetId = superseded.id, kind = EdgeKind.UPDATES),
            MemoryEdge(id = "e2", sourceId = canonical.id, targetId = docNode.id, kind = EdgeKind.REFERENCES)
        )

        val hits = TroveRanker.hybridRank(
            query = "Tailscale Lamport sync",
            nodes = listOf(unrelated, superseded, docNode, canonical),
            edges = edges,
            mode = SearchMode.HYBRID,
            nowMs = now
        )

        assertTrue(hits.isNotEmpty())
        assertEquals(canonical.id, hits.first().memory.id, "Active canonical connected memory should rank #1")
        val canonicalHit = hits.first { it.memory.id == canonical.id }
        val supersededHit = hits.first { it.memory.id == superseded.id }
        assertTrue(canonicalHit.breakdown.rrfCombined > supersededHit.breakdown.rrfCombined)
        assertTrue(canonicalHit.breakdown.bm25 > 0.0)
        assertTrue(canonicalHit.breakdown.vector > 0.0)
        assertTrue(canonicalHit.breakdown.graph > 0.0)
        assertTrue(canonicalHit.breakdown.recency > 0.8)

        // Memories-only mode excludes Document nodes
        val memoryOnlyHits = TroveRanker.hybridRank(
            query = "Lamport sync",
            nodes = listOf(unrelated, superseded, docNode, canonical),
            edges = edges,
            mode = SearchMode.MEMORIES,
            nowMs = now
        )
        assertFalse(memoryOnlyHits.any { it.memory.isDocument })
    }

    @Test
    fun `deterministic graph layout produces finite non-overlapping coordinates and accurate degrees`() {
        val now = 1_735_000_000_000L
        val nodes = (1..10).map { i ->
            MemoryNode(
                id = if (i <= 2) "doc_$i" else "mem_$i",
                title = "Node $i",
                content = "Content for node $i",
                memoryClass = if (i <= 2) MemoryClass.DOCUMENT else MemoryClass.FACT,
                isDocument = i <= 2,
                createdAtMs = now
            )
        }
        val edges = listOf(
            MemoryEdge(id = "e1", sourceId = "mem_3", targetId = "doc_1", kind = EdgeKind.REFERENCES),
            MemoryEdge(id = "e2", sourceId = "mem_4", targetId = "doc_1", kind = EdgeKind.EXTENDS),
            MemoryEdge(id = "e3", sourceId = "mem_5", targetId = "mem_3", kind = EdgeKind.UPDATES),
            MemoryEdge(id = "e4", sourceId = "mem_6", targetId = "doc_2", kind = EdgeKind.DERIVES),
            MemoryEdge(id = "e5", sourceId = "mem_7", targetId = "mem_4", kind = EdgeKind.CONTRADICTS)
        )

        val layout1 = TroveRanker.computeGraphLayout(nodes, edges)
        val layout2 = TroveRanker.computeGraphLayout(nodes, edges)

        assertEquals(nodes.size, layout1.size)
        assertEquals(layout1, layout2, "Layout must be strictly deterministic")

        // Verify all coordinates are finite and pairwise separated
        val coords = layout1.values.toList()
        for (p in coords) {
            assertTrue(p.x.isFinite() && p.y.isFinite())
        }
        for (i in coords.indices) {
            for (j in (i + 1) until coords.size) {
                val dist = hypot(coords[i].x - coords[j].x, coords[i].y - coords[j].y)
                assertTrue(dist >= 90f, "Nodes ${coords[i].nodeId} and ${coords[j].nodeId} overlapped (dist=$dist)")
            }
        }

        assertEquals(2, layout1.getValue("doc_1").degree)
        assertEquals(2, layout1.getValue("mem_3").degree)
        assertEquals(0, layout1.getValue("mem_10").degree)
    }
}

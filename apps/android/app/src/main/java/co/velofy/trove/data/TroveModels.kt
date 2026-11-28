package co.velofy.trove.data

import androidx.compose.runtime.Immutable
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/**
 * Shared Kotlinx Serialization Json configuration aligned with Trove's unified v1 API.
 */
val TroveJson: Json = Json {
    ignoreUnknownKeys = true
    encodeDefaults = true
    explicitNulls = false
    isLenient = true
    coerceInputValues = true
}

@Serializable
enum class MemoryClass(val label: String, val wireName: String) {
    @SerialName("fact")
    FACT("Fact", "fact"),

    @SerialName("preference")
    PREFERENCE("Preference", "preference"),

    @SerialName("decision")
    DECISION("Decision", "decision"),

    @SerialName("event")
    EVENT("Event", "event"),

    @SerialName("concept")
    CONCEPT("Concept", "concept"),

    @SerialName("procedure")
    PROCEDURE("Procedure", "procedure"),

    @SerialName("document")
    DOCUMENT("Document", "document"),

    @SerialName("inferred")
    INFERRED("Inferred", "inferred");

    companion object {
        fun fromWire(value: String): MemoryClass =
            entries.firstOrNull { it.wireName.equals(value, ignoreCase = true) || it.name.equals(value, ignoreCase = true) }
                ?: FACT
    }
}

@Serializable
enum class EdgeKind(val label: String, val wireName: String) {
    @SerialName("updates")
    UPDATES("updates", "updates"),

    @SerialName("extends")
    EXTENDS("extends", "extends"),

    @SerialName("derives")
    DERIVES("derives", "derives"),

    @SerialName("contradicts")
    CONTRADICTS("contradicts", "contradicts"),

    @SerialName("references")
    REFERENCES("references", "references");

    companion object {
        fun fromWire(value: String): EdgeKind =
            entries.firstOrNull { it.wireName.equals(value, ignoreCase = true) || it.name.equals(value, ignoreCase = true) }
                ?: REFERENCES
    }
}

@Serializable
enum class SearchMode(val label: String, val wireName: String) {
    @SerialName("hybrid")
    HYBRID("Hybrid", "hybrid"),

    @SerialName("memories")
    MEMORIES("Memories", "memories"),

    @SerialName("chunks")
    CHUNKS("Chunks", "chunks")
}

@Immutable
@Serializable
data class MemoryNode(
    val id: String,
    val namespace: String = "default",
    val content: String,
    val title: String? = null,
    @SerialName("memory_class")
    val memoryClass: MemoryClass = MemoryClass.FACT,
    @SerialName("is_document")
    val isDocument: Boolean = false,
    val confidence: Double = 0.85,
    @SerialName("stability_days")
    val stabilityDays: Double = 14.0,
    @SerialName("access_count")
    val accessCount: Int = 1,
    @SerialName("created_at_ms")
    val createdAtMs: Long,
    @SerialName("updated_at_ms")
    val updatedAtMs: Long = createdAtMs,
    @SerialName("last_accessed_at_ms")
    val lastAccessedAtMs: Long = updatedAtMs,
    @SerialName("is_superseded")
    val isSuperseded: Boolean = false,
    @SerialName("superseded_by")
    val supersededBy: String? = null,
    @SerialName("source_url")
    val sourceUrl: String? = null,
    val tags: List<String> = emptyList(),
    val metadata: Map<String, String> = emptyMap(),
    @SerialName("is_inferred")
    val isInferred: Boolean = false,
    val approved: Boolean = true,
    @SerialName("lamport_clock")
    val lamportClock: Long = 1L,
    val deleted: Boolean = false
) {
    /**
     * Current Ebbinghaus retention score in [0.0, 1.0].
     */
    fun retentionAt(nowMs: Long = System.currentTimeMillis()): Double =
        TroveRanker.ebbinghausRetention(
            lastAccessedAtMs = lastAccessedAtMs,
            nowMs = nowMs,
            baseStabilityDays = stabilityDays,
            accessCount = accessCount,
            confidence = confidence
        )

    fun displayTitle(): String {
        val explicit = title?.trim().orEmpty()
        if (explicit.isNotEmpty()) return explicit
        val firstLine = content.lineSequence().firstOrNull { it.isNotBlank() }?.trim().orEmpty()
        return if (firstLine.length <= 54) firstLine else firstLine.take(51).trimEnd() + "..."
    }
}

@Immutable
@Serializable
data class MemoryEdge(
    val id: String,
    val namespace: String = "default",
    @SerialName("source_id")
    val sourceId: String,
    @SerialName("target_id")
    val targetId: String,
    val kind: EdgeKind,
    val weight: Double = 0.8,
    val rationale: String? = null,
    @SerialName("created_at_ms")
    val createdAtMs: Long = System.currentTimeMillis(),
    @SerialName("lamport_clock")
    val lamportClock: Long = 1L
)

@Immutable
@Serializable
data class GraphNodePosition(
    @SerialName("node_id")
    val nodeId: String,
    val x: Float,
    val y: Float,
    val degree: Int = 0
)

@Immutable
@Serializable
data class GraphView(
    val namespace: String = "default",
    val nodes: List<MemoryNode> = emptyList(),
    val edges: List<MemoryEdge> = emptyList(),
    val positions: Map<String, GraphNodePosition> = emptyMap(),
    @SerialName("generated_at_ms")
    val generatedAtMs: Long = System.currentTimeMillis()
)

@Immutable
@Serializable
data class ProfileItem(
    val id: String,
    val statement: String,
    @SerialName("memory_class")
    val memoryClass: MemoryClass = MemoryClass.FACT,
    val confidence: Double = 0.85,
    val retention: Double = 1.0,
    @SerialName("updated_at_ms")
    val updatedAtMs: Long = System.currentTimeMillis(),
    val tags: List<String> = emptyList()
)

@Immutable
@Serializable
data class UserProfile(
    val namespace: String = "default",
    @SerialName("static_facts")
    val staticFacts: List<ProfileItem> = emptyList(),
    @SerialName("dynamic_context")
    val dynamicContext: List<ProfileItem> = emptyList(),
    val buckets: Map<String, List<ProfileItem>> = mapOf(
        "preferences" to emptyList(),
        "decisions" to emptyList(),
        "conventions" to emptyList(),
        "goals" to emptyList()
    ),
    val summary: String = "",
    @SerialName("updated_at_ms")
    val updatedAtMs: Long = System.currentTimeMillis()
)

@Immutable
@Serializable
data class ScoreBreakdown(
    val bm25: Double = 0.0,
    val vector: Double = 0.0,
    val graph: Double = 0.0,
    val recency: Double = 0.0,
    @SerialName("rrf_combined")
    val rrfCombined: Double = 0.0
)

@Immutable
@Serializable
data class HybridSearchHit(
    val memory: MemoryNode,
    val snippet: String,
    val rank: Int,
    val score: Double,
    val breakdown: ScoreBreakdown,
    @SerialName("match_type")
    val matchType: String = "hybrid"
)

@Immutable
@Serializable
data class SearchRequest(
    val query: String,
    val mode: SearchMode = SearchMode.HYBRID,
    val limit: Int = 20,
    @SerialName("include_superseded")
    val includeSuperseded: Boolean = false
)

@Immutable
@Serializable
data class SearchResponse(
    val namespace: String,
    val query: String,
    val mode: SearchMode = SearchMode.HYBRID,
    val hits: List<HybridSearchHit> = emptyList(),
    @SerialName("took_ms")
    val tookMs: Long = 0L
)

@Immutable
@Serializable
data class RecallRequest(
    val query: String,
    @SerialName("char_budget")
    val charBudget: Int = 2400,
    val mode: SearchMode = SearchMode.HYBRID,
    @SerialName("include_profile")
    val includeProfile: Boolean = true
)

@Immutable
@Serializable
data class RecallPack(
    val namespace: String = "default",
    val query: String = "",
    @SerialName("char_budget")
    val charBudget: Int = 2400,
    @SerialName("used_chars")
    val usedChars: Int = 0,
    @SerialName("formatted_context")
    val formattedContext: String = "",
    val hits: List<HybridSearchHit> = emptyList(),
    @SerialName("profile_summary")
    val profileSummary: String = "",
    @SerialName("generated_at_ms")
    val generatedAtMs: Long = System.currentTimeMillis()
) {
    val estimatedTokens: Int
        get() = (usedChars + 3) / 4
}

@Serializable
enum class SyncOp {
    @SerialName("upsert_node")
    UPSERT_NODE,

    @SerialName("delete_node")
    DELETE_NODE,

    @SerialName("upsert_edge")
    UPSERT_EDGE,

    @SerialName("supersede")
    SUPERSEDE,

    @SerialName("approve_inferred")
    APPROVE_INFERRED
}

@Immutable
@Serializable
data class SyncEntry(
    val seq: Long = 0L,
    val namespace: String = "default",
    @SerialName("lamport_clock")
    val lamportClock: Long,
    @SerialName("device_id")
    val deviceId: String,
    val op: SyncOp,
    @SerialName("node_id")
    val nodeId: String,
    @SerialName("payload_json")
    val payloadJson: String,
    @SerialName("timestamp_ms")
    val timestampMs: Long
)

@Immutable
@Serializable
data class SyncDelta(
    val namespace: String = "default",
    @SerialName("device_id")
    val deviceId: String,
    @SerialName("since_cursor")
    val sinceCursor: Long = 0L,
    @SerialName("new_cursor")
    val newCursor: Long = 0L,
    @SerialName("lamport_clock")
    val lamportClock: Long = 0L,
    val entries: List<SyncEntry> = emptyList(),
    val nodes: List<MemoryNode> = emptyList(),
    val edges: List<MemoryEdge> = emptyList()
)

@Immutable
@Serializable
data class DreamReport(
    val namespace: String = "default",
    @SerialName("ran_at_ms")
    val ranAtMs: Long = System.currentTimeMillis(),
    @SerialName("memories_scanned")
    val memoriesScanned: Int = 0,
    @SerialName("clusters_found")
    val clustersFound: Int = 0,
    @SerialName("inferred_memories")
    val inferredMemories: List<MemoryNode> = emptyList(),
    @SerialName("derived_edges")
    val derivedEdges: List<MemoryEdge> = emptyList(),
    @SerialName("contradictions_detected")
    val contradictionsDetected: Int = 0,
    @SerialName("decayed_count")
    val decayedCount: Int = 0,
    val summary: String = ""
)

@Immutable
@Serializable
data class HealthStatus(
    val status: String = "ok",
    val version: String = "0.1.0",
    val engine: String = "trove-server",
    @SerialName("namespace_count")
    val namespaceCount: Int = 1,
    @SerialName("total_memories")
    val totalMemories: Int = 0,
    @SerialName("uptime_secs")
    val uptimeSecs: Long = 0L
)

@Immutable
@Serializable
data class IngestRequest(
    val content: String,
    val title: String? = null,
    @SerialName("memory_class")
    val memoryClass: MemoryClass = MemoryClass.FACT,
    @SerialName("is_document")
    val isDocument: Boolean = false,
    val confidence: Double = 0.88,
    @SerialName("source_url")
    val sourceUrl: String? = null,
    val tags: List<String> = emptyList(),
    val metadata: Map<String, String> = emptyMap(),
    @SerialName("supersede_node_id")
    val supersedeNodeId: String? = null
)

@Immutable
@Serializable
data class SyncServerConfig(
    @SerialName("base_url")
    val baseUrl: String = "http://10.0.2.2:7370",
    @SerialName("auth_token")
    val authToken: String = "",
    @SerialName("auto_sync_enabled")
    val autoSyncEnabled: Boolean = false,
    @SerialName("last_synced_cursor")
    val lastSyncedCursor: Long = 0L,
    @SerialName("last_synced_at_ms")
    val lastSyncedAtMs: Long = 0L
)

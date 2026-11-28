package co.velofy.trove.data

import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import kotlinx.serialization.encodeToString
import java.util.Locale
import java.util.UUID
import kotlin.math.max

/**
 * 100% Offline Android SQLite engine for Trove.
 *
 * Uses WAL journaling, FTS4 full-text indexing, local character-trigram cosine RRF hybrid scoring,
 * Ebbinghaus temporal decay, Lamport-clocked `sync_changelog`, Dream consolidation, and Profile synthesis.
 */
class TroveLocalStore(
    context: Context,
    dbName: String = DB_NAME
) : SQLiteOpenHelper(context.applicationContext, dbName, null, DB_VERSION) {

    init {
        setWriteAheadLoggingEnabled(true)
        ensureInitializedAndSeeded()
    }

    override fun onConfigure(db: SQLiteDatabase) {
        super.onConfigure(db)
        db.enableWriteAheadLogging()
        db.setForeignKeyConstraintsEnabled(true)
    }

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            """
            CREATE TABLE IF NOT EXISTS memories (
                id TEXT PRIMARY KEY NOT NULL,
                namespace TEXT NOT NULL DEFAULT 'default',
                content TEXT NOT NULL,
                title TEXT,
                memory_class TEXT NOT NULL DEFAULT 'fact',
                is_document INTEGER NOT NULL DEFAULT 0,
                confidence REAL NOT NULL DEFAULT 0.85,
                stability_days REAL NOT NULL DEFAULT 14.0,
                access_count INTEGER NOT NULL DEFAULT 1,
                created_at_ms INTEGER NOT NULL,
                updated_at_ms INTEGER NOT NULL,
                last_accessed_at_ms INTEGER NOT NULL,
                is_superseded INTEGER NOT NULL DEFAULT 0,
                superseded_by TEXT,
                source_url TEXT,
                tags_json TEXT NOT NULL DEFAULT '[]',
                metadata_json TEXT NOT NULL DEFAULT '{}',
                is_inferred INTEGER NOT NULL DEFAULT 0,
                approved INTEGER NOT NULL DEFAULT 1,
                lamport_clock INTEGER NOT NULL DEFAULT 1,
                deleted INTEGER NOT NULL DEFAULT 0
            )
            """.trimIndent()
        )
        db.execSQL("CREATE INDEX IF NOT EXISTS idx_memories_ns ON memories(namespace, deleted, updated_at_ms DESC)")
        db.execSQL("CREATE INDEX IF NOT EXISTS idx_memories_class ON memories(namespace, memory_class)")

        // FTS4 is universally bundled across Android API 26-35 SQLite runtimes
        db.execSQL(
            """
            CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts4(
                node_id,
                namespace,
                title,
                content,
                tags
            )
            """.trimIndent()
        )

        db.execSQL(
            """
            CREATE TABLE IF NOT EXISTS memory_edges (
                id TEXT PRIMARY KEY NOT NULL,
                namespace TEXT NOT NULL DEFAULT 'default',
                source_id TEXT NOT NULL,
                target_id TEXT NOT NULL,
                kind TEXT NOT NULL,
                weight REAL NOT NULL DEFAULT 0.8,
                rationale TEXT,
                created_at_ms INTEGER NOT NULL,
                lamport_clock INTEGER NOT NULL DEFAULT 1
            )
            """.trimIndent()
        )
        db.execSQL("CREATE INDEX IF NOT EXISTS idx_edges_ns ON memory_edges(namespace)")
        db.execSQL("CREATE INDEX IF NOT EXISTS idx_edges_source ON memory_edges(source_id)")
        db.execSQL("CREATE INDEX IF NOT EXISTS idx_edges_target ON memory_edges(target_id)")

        db.execSQL(
            """
            CREATE TABLE IF NOT EXISTS sync_changelog (
                seq INTEGER PRIMARY KEY AUTOINCREMENT,
                namespace TEXT NOT NULL,
                lamport_clock INTEGER NOT NULL,
                device_id TEXT NOT NULL,
                op TEXT NOT NULL,
                node_id TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                timestamp_ms INTEGER NOT NULL,
                synced INTEGER NOT NULL DEFAULT 0
            )
            """.trimIndent()
        )
        db.execSQL("CREATE INDEX IF NOT EXISTS idx_sync_ns_seq ON sync_changelog(namespace, seq)")

        db.execSQL(
            """
            CREATE TABLE IF NOT EXISTS kv_meta (
                k TEXT PRIMARY KEY NOT NULL,
                v TEXT NOT NULL
            )
            """.trimIndent()
        )
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) {
        // Additive future migrations go here
    }

    // ---- Metadata / Preferences / Lamport Clock ----

    @Synchronized
    fun getDeviceId(): String {
        val existing = getMeta(KEY_DEVICE_ID)
        if (!existing.isNullOrBlank()) return existing
        val generated = "android-${UUID.randomUUID().toString().take(12)}"
        putMeta(KEY_DEVICE_ID, generated)
        return generated
    }

    @Synchronized
    fun currentLamportClock(): Long = getMeta(KEY_LAMPORT_CLOCK)?.toLongOrNull() ?: 0L

    @Synchronized
    fun nextLamportClock(remoteClock: Long = 0L): Long {
        val next = max(currentLamportClock(), remoteClock) + 1L
        putMeta(KEY_LAMPORT_CLOCK, next.toString())
        return next
    }

    fun getSyncConfig(): SyncServerConfig {
        val raw = getMeta(KEY_SYNC_CONFIG)
        return if (raw.isNullOrBlank()) {
            SyncServerConfig()
        } else {
            runCatching { TroveJson.decodeFromString<SyncServerConfig>(raw) }.getOrDefault(SyncServerConfig())
        }
    }

    fun saveSyncConfig(config: SyncServerConfig) {
        putMeta(KEY_SYNC_CONFIG, TroveJson.encodeToString(config))
    }

    fun getSavedNamespace(): String = getMeta(KEY_ACTIVE_NAMESPACE)?.takeIf { it.isNotBlank() } ?: "default"

    fun saveActiveNamespace(namespace: String) {
        putMeta(KEY_ACTIVE_NAMESPACE, namespace.trim().ifEmpty { "default" })
    }

    fun isDarkThemePreferred(): Boolean = getMeta(KEY_DARK_THEME) == "true"

    fun saveDarkThemePreferred(dark: Boolean) {
        putMeta(KEY_DARK_THEME, if (dark) "true" else "false")
    }

    fun listNamespaces(): List<String> {
        val set = LinkedHashSet<String>()
        set.add("default")
        set.add(getSavedNamespace())
        readableDatabase.rawQuery(
            "SELECT DISTINCT namespace FROM memories WHERE deleted = 0 ORDER BY namespace ASC",
            null
        ).use { c ->
            while (c.moveToNext()) {
                val ns = c.getString(0)
                if (!ns.isNullOrBlank()) set.add(ns)
            }
        }
        return set.toList()
    }

    // ---- CRUD & Memory Operations ----

    fun listMemories(namespace: String, includeSuperseded: Boolean = true, limit: Int = 200): List<MemoryNode> {
        val where = buildString {
            append("namespace = ? AND deleted = 0")
            if (!includeSuperseded) append(" AND is_superseded = 0")
        }
        val result = ArrayList<MemoryNode>()
        readableDatabase.query(
            "memories",
            null,
            where,
            arrayOf(namespace),
            null,
            null,
            "updated_at_ms DESC",
            limit.toString()
        ).use { cursor ->
            while (cursor.moveToNext()) {
                result.add(cursor.toMemoryNode())
            }
        }
        return result
    }

    fun getMemoryById(nodeId: String): MemoryNode? {
        readableDatabase.query(
            "memories",
            null,
            "id = ? AND deleted = 0",
            arrayOf(nodeId),
            null,
            null,
            null,
            "1"
        ).use { cursor ->
            return if (cursor.moveToFirst()) cursor.toMemoryNode() else null
        }
    }

    fun listEdges(namespace: String): List<MemoryEdge> {
        val result = ArrayList<MemoryEdge>()
        readableDatabase.query(
            "memory_edges",
            null,
            "namespace = ?",
            arrayOf(namespace),
            null,
            null,
            "created_at_ms DESC"
        ).use { cursor ->
            while (cursor.moveToNext()) {
                result.add(cursor.toMemoryEdge())
            }
        }
        return result
    }

    @Synchronized
    fun remember(
        namespace: String,
        request: IngestRequest,
        nowMs: Long = System.currentTimeMillis()
    ): MemoryNode {
        val cleanNs = namespace.trim().ifEmpty { "default" }
        val clock = nextLamportClock()
        val id = "mem_${UUID.randomUUID().toString().replace("-", "").take(12)}"
        val isDoc = request.isDocument || request.memoryClass == MemoryClass.DOCUMENT
        val resolvedClass = if (isDoc) MemoryClass.DOCUMENT else request.memoryClass

        val node = MemoryNode(
            id = id,
            namespace = cleanNs,
            content = request.content.trim(),
            title = request.title?.trim()?.takeIf { it.isNotEmpty() },
            memoryClass = resolvedClass,
            isDocument = isDoc,
            confidence = request.confidence.coerceIn(0.1, 1.0),
            stabilityDays = if (isDoc) 30.0 else 14.0,
            accessCount = 1,
            createdAtMs = nowMs,
            updatedAtMs = nowMs,
            lastAccessedAtMs = nowMs,
            isSuperseded = false,
            supersededBy = null,
            sourceUrl = request.sourceUrl?.trim()?.takeIf { it.isNotEmpty() },
            tags = request.tags.map { it.trim().lowercase(Locale.US) }.filter { it.isNotEmpty() }.distinct(),
            metadata = request.metadata,
            isInferred = resolvedClass == MemoryClass.INFERRED,
            approved = resolvedClass != MemoryClass.INFERRED,
            lamportClock = clock,
            deleted = false
        )

        val db = writableDatabase
        db.beginTransaction()
        try {
            upsertNodeInternal(db, node)
            appendSyncLogInternal(
                db = db,
                namespace = cleanNs,
                lamportClock = clock,
                op = SyncOp.UPSERT_NODE,
                nodeId = node.id,
                payloadJson = TroveJson.encodeToString(node),
                timestampMs = nowMs
            )

            // Handle explicit supersede lineage
            val supersedeId = request.supersedeNodeId?.trim()?.takeIf { it.isNotEmpty() }
            if (supersedeId != null) {
                markSupersededInternal(db, cleanNs, supersedeId, node.id, nowMs)
            } else {
                // Auto-link to top semantically similar active memories/documents
                autoLinkNewNodeInternal(db, node, nowMs)
            }

            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
        return node
    }

    @Synchronized
    fun supersede(
        namespace: String,
        oldNodeId: String,
        newContent: String,
        newTitle: String? = null,
        nowMs: Long = System.currentTimeMillis()
    ): MemoryNode {
        val old = getMemoryById(oldNodeId)
        val req = IngestRequest(
            content = newContent,
            title = newTitle ?: old?.title,
            memoryClass = old?.memoryClass ?: MemoryClass.FACT,
            isDocument = old?.isDocument ?: false,
            confidence = max(0.88, old?.confidence ?: 0.88),
            sourceUrl = old?.sourceUrl,
            tags = old?.tags.orEmpty(),
            supersedeNodeId = oldNodeId
        )
        return remember(namespace, req, nowMs)
    }

    @Synchronized
    fun approveInferred(nodeId: String, nowMs: Long = System.currentTimeMillis()): MemoryNode? {
        val existing = getMemoryById(nodeId) ?: return null
        val clock = nextLamportClock()
        val promotedClass = if (existing.memoryClass == MemoryClass.INFERRED) MemoryClass.CONCEPT else existing.memoryClass
        val updated = existing.copy(
            memoryClass = promotedClass,
            approved = true,
            confidence = max(existing.confidence, 0.86),
            stabilityDays = max(existing.stabilityDays, 21.0),
            updatedAtMs = nowMs,
            lastAccessedAtMs = nowMs,
            accessCount = existing.accessCount + 1,
            lamportClock = clock
        )
        val db = writableDatabase
        db.beginTransaction()
        try {
            upsertNodeInternal(db, updated)
            appendSyncLogInternal(
                db = db,
                namespace = updated.namespace,
                lamportClock = clock,
                op = SyncOp.APPROVE_INFERRED,
                nodeId = updated.id,
                payloadJson = TroveJson.encodeToString(updated),
                timestampMs = nowMs
            )
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
        return updated
    }

    @Synchronized
    fun deleteMemory(nodeId: String, nowMs: Long = System.currentTimeMillis()): Boolean {
        val existing = getMemoryById(nodeId) ?: return false
        val clock = nextLamportClock()
        val tombstone = existing.copy(
            deleted = true,
            updatedAtMs = nowMs,
            lamportClock = clock
        )
        val db = writableDatabase
        db.beginTransaction()
        try {
            upsertNodeInternal(db, tombstone)
            db.delete("memories_fts", "node_id = ?", arrayOf(nodeId))
            db.delete("memory_edges", "source_id = ? OR target_id = ?", arrayOf(nodeId, nodeId))
            appendSyncLogInternal(
                db = db,
                namespace = existing.namespace,
                lamportClock = clock,
                op = SyncOp.DELETE_NODE,
                nodeId = nodeId,
                payloadJson = TroveJson.encodeToString(tombstone),
                timestampMs = nowMs
            )
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
        return true
    }

    @Synchronized
    fun recordAccess(nodeIds: Collection<String>, nowMs: Long = System.currentTimeMillis()) {
        if (nodeIds.isEmpty()) return
        val db = writableDatabase
        db.beginTransaction()
        try {
            for (id in nodeIds.take(8)) {
                db.execSQL(
                    "UPDATE memories SET access_count = access_count + 1, last_accessed_at_ms = ? WHERE id = ?",
                    arrayOf<Any>(nowMs, id)
                )
            }
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
    }

    // ---- Hybrid Search (FTS4 + Trigram Cosine + Graph + Ebbinghaus Decay RRF) ----

    fun search(
        namespace: String,
        query: String,
        mode: SearchMode = SearchMode.HYBRID,
        limit: Int = 20,
        includeSuperseded: Boolean = false,
        nowMs: Long = System.currentTimeMillis()
    ): SearchResponse {
        val started = System.nanoTime()
        val nodes = listMemories(namespace, includeSuperseded = includeSuperseded, limit = 500)
        val edges = listEdges(namespace)
        val ftsBonus = queryFtsBonus(namespace, query)

        val hits = TroveRanker.hybridRank(
            query = query,
            nodes = nodes,
            edges = edges,
            mode = mode,
            ftsBonusById = ftsBonus,
            limit = limit,
            nowMs = nowMs
        )

        if (query.isNotBlank() && hits.isNotEmpty()) {
            recordAccess(hits.take(5).map { it.memory.id }, nowMs)
        }

        val elapsedMs = (System.nanoTime() - started) / 1_000_000L
        return SearchResponse(
            namespace = namespace,
            query = query,
            mode = mode,
            hits = hits,
            tookMs = elapsedMs
        )
    }

    private fun queryFtsBonus(namespace: String, query: String): Map<String, Double> {
        val terms = TroveRanker.tokenize(query).take(8)
        if (terms.isEmpty()) return emptyMap()
        val matchExpr = terms.joinToString(" OR ") { "${it}*" }
        val bonuses = HashMap<String, Double>()
        try {
            readableDatabase.rawQuery(
                "SELECT node_id FROM memories_fts WHERE namespace = ? AND memories_fts MATCH ? LIMIT 60",
                arrayOf(namespace, matchExpr)
            ).use { c ->
                var rank = 0
                while (c.moveToNext()) {
                    val id = c.getString(0)
                    bonuses[id] = max(0.35, 1.5 - rank * 0.03)
                    rank++
                }
            }
        } catch (_: Throwable) {
            // Fall back cleanly to pure BM25 + trigram scoring if SQLite FTS syntax rejects a token
        }
        return bonuses
    }

    // ---- Budgeted Recall Context Pack ----

    fun recall(
        namespace: String,
        query: String,
        charBudget: Int = 2400,
        mode: SearchMode = SearchMode.HYBRID,
        includeProfile: Boolean = true,
        nowMs: Long = System.currentTimeMillis()
    ): RecallPack {
        val safeBudget = charBudget.coerceIn(300, 16_000)
        val searchResponse = search(namespace, query, mode = mode, limit = 24, includeSuperseded = false, nowMs = nowMs)
        val profile = if (includeProfile) buildProfile(namespace, nowMs) else null

        val builder = StringBuilder()
        val selectedHits = ArrayList<HybridSearchHit>()

        fun appendIfFits(chunk: String): Boolean {
            if (builder.length + chunk.length > safeBudget) return false
            builder.append(chunk)
            return true
        }

        appendIfFits("# Trove Memory Recall [$namespace]\n")
        if (query.isNotBlank()) {
            appendIfFits("Query: ${query.trim()}\n")
        }
        appendIfFits("\n")

        val profileSummary = profile?.summary.orEmpty()
        if (includeProfile && profileSummary.isNotBlank()) {
            val section = "## Profile Snapshot\n$profileSummary\n\n"
            if (!appendIfFits(section)) {
                val room = (safeBudget - builder.length - 24).coerceAtLeast(0)
                if (room > 40) {
                    builder.append("## Profile\n").append(profileSummary.take(room)).append("\n\n")
                }
            }
        }

        if (searchResponse.hits.isNotEmpty() && builder.length < safeBudget - 40) {
            appendIfFits("## Ranked Memories (${mode.label})\n")
            for (hit in searchResponse.hits) {
                val m = hit.memory
                val retentionPct = (hit.breakdown.recency * 100).toInt()
                val header = "- [${m.memoryClass.wireName} | score=${"%.2f".format(Locale.US, hit.score)} | ret=${retentionPct}%] "
                val body = buildString {
                    if (!m.title.isNullOrBlank()) append("${m.title}: ")
                    append(m.content.replace('\n', ' ').trim())
                    if (!m.sourceUrl.isNullOrBlank()) append(" (${m.sourceUrl})")
                }
                val line = "$header$body\n"
                if (appendIfFits(line)) {
                    selectedHits.add(hit)
                } else {
                    val remaining = safeBudget - builder.length - header.length - 6
                    if (remaining >= 48) {
                        builder.append(header).append(body.take(remaining)).append("...\n")
                        selectedHits.add(hit)
                    }
                    break
                }
            }
        }

        val finalText = builder.toString().trimEnd()
        return RecallPack(
            namespace = namespace,
            query = query,
            charBudget = safeBudget,
            usedChars = finalText.length,
            formattedContext = finalText,
            hits = selectedHits,
            profileSummary = profileSummary,
            generatedAtMs = nowMs
        )
    }

    // ---- Always-On User Profile Brain ----

    fun buildProfile(namespace: String, nowMs: Long = System.currentTimeMillis()): UserProfile {
        val active = listMemories(namespace, includeSuperseded = false, limit = 300)
            .filter { it.approved && !it.deleted }

        fun MemoryNode.toItem() = ProfileItem(
            id = id,
            statement = if (!title.isNullOrBlank() && title != content) "$title — $content" else content,
            memoryClass = memoryClass,
            confidence = confidence,
            retention = retentionAt(nowMs),
            updatedAtMs = updatedAtMs,
            tags = tags
        )

        val staticFacts = active
            .filter {
                it.memoryClass in setOf(MemoryClass.FACT, MemoryClass.CONCEPT, MemoryClass.PROCEDURE) &&
                    !it.isDocument
            }
            .sortedByDescending { it.confidence * 0.6 + it.retentionAt(nowMs) * 0.4 }
            .take(10)
            .map { it.toItem() }

        val dynamicContext = active
            .filter {
                it.memoryClass == MemoryClass.EVENT ||
                    (nowMs - it.updatedAtMs) <= 7L * 86_400_000L
            }
            .sortedByDescending { it.updatedAtMs }
            .take(8)
            .map { it.toItem() }

        val preferences = active.filter {
            it.memoryClass == MemoryClass.PREFERENCE || it.tags.any { t -> t.contains("pref") || t.contains("style") }
        }.sortedByDescending { it.confidence }.map { it.toItem() }

        val decisions = active.filter {
            it.memoryClass == MemoryClass.DECISION || it.tags.any { t -> t.contains("arch") || t.contains("decision") }
        }.sortedByDescending { it.updatedAtMs }.map { it.toItem() }

        val conventions = active.filter {
            it.memoryClass == MemoryClass.PROCEDURE ||
                it.tags.any { t -> t in setOf("convention", "conventions", "workflow", "rule", "standard", "kotlin", "rust") }
        }.sortedByDescending { it.confidence }.map { it.toItem() }

        val goals = active.filter {
            it.tags.any { t -> t in setOf("goal", "goals", "roadmap", "milestone", "ship", "q1", "q2") } ||
                it.content.contains("goal", ignoreCase = true) ||
                it.content.contains("ship", ignoreCase = true) ||
                it.content.contains("target", ignoreCase = true)
        }.sortedByDescending { it.updatedAtMs }.map { it.toItem() }

        val buckets = linkedMapOf(
            "preferences" to preferences.take(12),
            "decisions" to decisions.take(12),
            "conventions" to conventions.take(12),
            "goals" to goals.take(12)
        )

        val summary = buildString {
            val parts = ArrayList<String>()
            if (staticFacts.isNotEmpty()) {
                parts.add("Core: " + staticFacts.take(2).joinToString("; ") { it.statement.take(90) })
            }
            if (preferences.isNotEmpty()) {
                parts.add("Prefs: " + preferences.take(2).joinToString("; ") { it.statement.take(80) })
            }
            if (decisions.isNotEmpty()) {
                parts.add("Decisions: " + decisions.take(2).joinToString("; ") { it.statement.take(80) })
            }
            append(parts.joinToString("\n"))
        }

        return UserProfile(
            namespace = namespace,
            staticFacts = staticFacts,
            dynamicContext = dynamicContext,
            buckets = buckets,
            summary = summary,
            updatedAtMs = nowMs
        )
    }

    // ---- Memory Graph View ----

    fun getGraph(namespace: String, limit: Int = 120, nowMs: Long = System.currentTimeMillis()): GraphView {
        val nodes = listMemories(namespace, includeSuperseded = true, limit = limit)
        val nodeIds = nodes.mapTo(HashSet()) { it.id }
        val edges = listEdges(namespace).filter { it.sourceId in nodeIds && it.targetId in nodeIds }
        val positions = TroveRanker.computeGraphLayout(nodes, edges)
        return GraphView(
            namespace = namespace,
            nodes = nodes,
            edges = edges,
            positions = positions,
            generatedAtMs = nowMs
        )
    }

    // ---- Offline Dream Consolidation Engine ----

    @Synchronized
    fun runDream(namespace: String, nowMs: Long = System.currentTimeMillis()): DreamReport {
        val activeNodes = listMemories(namespace, includeSuperseded = false, limit = 250)
            .filter { !it.isInferred && !it.deleted }
        val existingEdges = listEdges(namespace)
        val existingEdgeKeys = existingEdges.mapTo(HashSet()) { "${it.sourceId}|${it.targetId}|${it.kind.wireName}" }

        val vectors = activeNodes.associate { it.id to TroveRanker.charTrigramVector("${it.title.orEmpty()} ${it.content} ${it.tags.joinToString(" ")}") }
        val termSets = activeNodes.associate { it.id to TroveRanker.significantTerms("${it.title.orEmpty()} ${it.content}") }

        val inferredList = ArrayList<MemoryNode>()
        val derivedEdges = ArrayList<MemoryEdge>()
        var clustersFound = 0
        var contradictionsFound = 0

        val existingInferredTitles = listMemories(namespace, includeSuperseded = true, limit = 250)
            .filter { it.isInferred }
            .mapTo(HashSet()) { it.title.orEmpty().lowercase(Locale.US) }

        val negationWords = setOf("avoid", "never", "dont", "don't", "deprecated", "replaced", "without", "drop", "instead")

        val db = writableDatabase
        db.beginTransaction()
        try {
            val paired = HashSet<String>()
            for (i in activeNodes.indices) {
                val a = activeNodes[i]
                val vecA = vectors.getValue(a.id)
                val termsA = termSets.getValue(a.id)
                for (j in (i + 1) until activeNodes.size) {
                    val b = activeNodes[j]
                    val sim = TroveRanker.cosineSimilarity(vecA, vectors.getValue(b.id))
                    val sharedTerms = termsA.intersect(termSets.getValue(b.id))

                    // Detect potential polarity contradiction on strongly overlapping topic
                    val aNeg = TroveRanker.tokenize(a.content).any { it in negationWords }
                    val bNeg = TroveRanker.tokenize(b.content).any { it in negationWords }
                    if (sim >= 0.24 && sharedTerms.size >= 2 && aNeg != bNeg) {
                        val edgeKey = "${a.id}|${b.id}|${EdgeKind.CONTRADICTS.wireName}"
                        val revKey = "${b.id}|${a.id}|${EdgeKind.CONTRADICTS.wireName}"
                        if (edgeKey !in existingEdgeKeys && revKey !in existingEdgeKeys) {
                            val clock = nextLamportClock()
                            val edge = MemoryEdge(
                                id = "edge_${UUID.randomUUID().toString().take(10)}",
                                namespace = namespace,
                                sourceId = b.id,
                                targetId = a.id,
                                kind = EdgeKind.CONTRADICTS,
                                weight = sim.coerceIn(0.45, 0.95),
                                rationale = "Polarity divergence around: ${sharedTerms.take(3).joinToString(", ")}",
                                createdAtMs = nowMs,
                                lamportClock = clock
                            )
                            upsertEdgeInternal(db, edge)
                            existingEdgeKeys.add(edgeKey)
                            contradictionsFound++
                        }
                    }

                    // Thematic synthesis cluster -> produce an unapproved INFERRED memory + DERIVES edges
                    if (sim >= 0.20 && sharedTerms.size >= 2 && a.id !in paired && b.id !in paired && inferredList.size < 3) {
                        clustersFound++
                        val theme = sharedTerms.take(3).joinToString(" · ")
                        val inferredTitle = "Synthesis: $theme"
                        if (inferredTitle.lowercase(Locale.US) !in existingInferredTitles) {
                            val clock = nextLamportClock()
                            val inferredNode = MemoryNode(
                                id = "dream_${UUID.randomUUID().toString().replace("-", "").take(10)}",
                                namespace = namespace,
                                title = inferredTitle,
                                content = "Dream consolidation linked \"${a.displayTitle()}\" and \"${b.displayTitle()}\" around shared concepts ($theme). Review to promote into durable profile memory.",
                                memoryClass = MemoryClass.INFERRED,
                                isDocument = false,
                                confidence = (0.68 + sim * 0.35).coerceIn(0.68, 0.92),
                                stabilityDays = 10.0,
                                accessCount = 1,
                                createdAtMs = nowMs,
                                updatedAtMs = nowMs,
                                lastAccessedAtMs = nowMs,
                                tags = (a.tags + b.tags + listOf("dream", "inferred")).distinct().take(6),
                                isInferred = true,
                                approved = false,
                                lamportClock = clock
                            )
                            upsertNodeInternal(db, inferredNode)
                            appendSyncLogInternal(
                                db, namespace, clock, SyncOp.UPSERT_NODE, inferredNode.id,
                                TroveJson.encodeToString(inferredNode), nowMs
                            )
                            inferredList.add(inferredNode)
                            existingInferredTitles.add(inferredTitle.lowercase(Locale.US))

                            listOf(a, b).forEach { src ->
                                val eClock = nextLamportClock()
                                val edge = MemoryEdge(
                                    id = "edge_${UUID.randomUUID().toString().take(10)}",
                                    namespace = namespace,
                                    sourceId = inferredNode.id,
                                    targetId = src.id,
                                    kind = EdgeKind.DERIVES,
                                    weight = sim.coerceIn(0.55, 0.95),
                                    rationale = "Consolidated from shared theme: $theme",
                                    createdAtMs = nowMs,
                                    lamportClock = eClock
                                )
                                upsertEdgeInternal(db, edge)
                                derivedEdges.add(edge)
                            }
                            paired.add(a.id)
                            paired.add(b.id)
                        }
                    }
                }
            }
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }

        val decayedCount = activeNodes.count { it.retentionAt(nowMs) < 0.45 }
        val summary = buildString {
            append("Scanned ${activeNodes.size} memories across $namespace. ")
            append("Discovered $clustersFound clusters, synthesized ${inferredList.size} inferred memories, ")
            append("flagged $contradictionsFound contradictions, and observed $decayedCount low-retention memories.")
        }

        return DreamReport(
            namespace = namespace,
            ranAtMs = nowMs,
            memoriesScanned = activeNodes.size,
            clustersFound = clustersFound,
            inferredMemories = inferredList,
            derivedEdges = derivedEdges,
            contradictionsDetected = contradictionsFound,
            decayedCount = decayedCount,
            summary = summary
        )
    }

    // ---- Sync Delta Export / Conflict-Free Import ----

    fun exportSyncDelta(namespace: String, sinceCursor: Long): SyncDelta {
        val entries = ArrayList<SyncEntry>()
        var maxSeq = sinceCursor
        readableDatabase.query(
            "sync_changelog",
            null,
            "namespace = ? AND seq > ?",
            arrayOf(namespace, sinceCursor.toString()),
            null,
            null,
            "seq ASC",
            "500"
        ).use { c ->
            while (c.moveToNext()) {
                val seq = c.getLong(c.getColumnIndexOrThrow("seq"))
                if (seq > maxSeq) maxSeq = seq
                val opStr = c.getString(c.getColumnIndexOrThrow("op"))
                val op = SyncOp.entries.firstOrNull { it.name.equals(opStr, ignoreCase = true) } ?: SyncOp.UPSERT_NODE
                entries.add(
                    SyncEntry(
                        seq = seq,
                        namespace = c.getString(c.getColumnIndexOrThrow("namespace")),
                        lamportClock = c.getLong(c.getColumnIndexOrThrow("lamport_clock")),
                        deviceId = c.getString(c.getColumnIndexOrThrow("device_id")),
                        op = op,
                        nodeId = c.getString(c.getColumnIndexOrThrow("node_id")),
                        payloadJson = c.getString(c.getColumnIndexOrThrow("payload_json")),
                        timestampMs = c.getLong(c.getColumnIndexOrThrow("timestamp_ms"))
                    )
                )
            }
        }

        val changedNodeIds = entries.mapTo(HashSet()) { it.nodeId }
        val nodes = if (sinceCursor == 0L) {
            listMemories(namespace, includeSuperseded = true, limit = 500)
        } else {
            changedNodeIds.mapNotNull { getMemoryByIdRaw(it) }
        }
        val edges = listEdges(namespace)

        return SyncDelta(
            namespace = namespace,
            deviceId = getDeviceId(),
            sinceCursor = sinceCursor,
            newCursor = maxSeq,
            lamportClock = currentLamportClock(),
            entries = entries,
            nodes = nodes,
            edges = edges
        )
    }

    /**
     * Conflict-free Last-Write-Wins reconciliation by `(lamportClock, updatedAtMs, id)`.
     */
    @Synchronized
    fun importSyncDelta(delta: SyncDelta): Int {
        var applied = 0
        nextLamportClock(delta.lamportClock)
        val db = writableDatabase
        db.beginTransaction()
        try {
            for (remoteNode in delta.nodes) {
                val local = getMemoryByIdRaw(remoteNode.id)
                val shouldApply = local == null ||
                    remoteNode.lamportClock > local.lamportClock ||
                    (remoteNode.lamportClock == local.lamportClock && remoteNode.updatedAtMs > local.updatedAtMs)
                if (shouldApply) {
                    upsertNodeInternal(db, remoteNode)
                    if (remoteNode.deleted) {
                        db.delete("memories_fts", "node_id = ?", arrayOf(remoteNode.id))
                    }
                    applied++
                }
            }
            for (remoteEdge in delta.edges) {
                upsertEdgeInternal(db, remoteEdge)
            }
            if (delta.newCursor > 0L) {
                val cfg = getSyncConfig()
                saveSyncConfig(
                    cfg.copy(
                        lastSyncedCursor = max(cfg.lastSyncedCursor, delta.newCursor),
                        lastSyncedAtMs = System.currentTimeMillis()
                    )
                )
            }
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
        return applied
    }

    // ---- Internal SQLite Helpers ----

    private fun markSupersededInternal(
        db: SQLiteDatabase,
        namespace: String,
        oldNodeId: String,
        newNodeId: String,
        nowMs: Long
    ) {
        val oldNode = getMemoryByIdRaw(oldNodeId) ?: return
        val clock = nextLamportClock()
        val updatedOld = oldNode.copy(
            isSuperseded = true,
            supersededBy = newNodeId,
            updatedAtMs = nowMs,
            lamportClock = clock
        )
        upsertNodeInternal(db, updatedOld)
        val edge = MemoryEdge(
            id = "edge_${UUID.randomUUID().toString().take(10)}",
            namespace = namespace,
            sourceId = newNodeId,
            targetId = oldNodeId,
            kind = EdgeKind.UPDATES,
            weight = 1.0,
            rationale = "Supersedes previous memory version",
            createdAtMs = nowMs,
            lamportClock = clock
        )
        upsertEdgeInternal(db, edge)
        appendSyncLogInternal(
            db, namespace, clock, SyncOp.SUPERSEDE, oldNodeId,
            TroveJson.encodeToString(edge), nowMs
        )
    }

    private fun autoLinkNewNodeInternal(db: SQLiteDatabase, node: MemoryNode, nowMs: Long) {
        val peers = listMemories(node.namespace, includeSuperseded = false, limit = 80)
            .filter { it.id != node.id && !it.deleted }
        if (peers.isEmpty()) return

        val nodeVec = TroveRanker.charTrigramVector("${node.title.orEmpty()} ${node.content} ${node.tags.joinToString(" ")}")
        val matches = peers.map { peer ->
            val sim = TroveRanker.cosineSimilarity(
                nodeVec,
                TroveRanker.charTrigramVector("${peer.title.orEmpty()} ${peer.content} ${peer.tags.joinToString(" ")}")
            )
            peer to sim
        }.filter { it.second >= 0.22 }
            .sortedByDescending { it.second }
            .take(2)

        for ((peer, sim) in matches) {
            val kind = if (peer.isDocument || node.isDocument) EdgeKind.REFERENCES else EdgeKind.EXTENDS
            val clock = nextLamportClock()
            val edge = MemoryEdge(
                id = "edge_${UUID.randomUUID().toString().take(10)}",
                namespace = node.namespace,
                sourceId = node.id,
                targetId = peer.id,
                kind = kind,
                weight = sim.coerceIn(0.45, 0.95),
                rationale = "Auto-linked via local semantic similarity (${"%.2f".format(Locale.US, sim)})",
                createdAtMs = nowMs,
                lamportClock = clock
            )
            upsertEdgeInternal(db, edge)
        }
    }

    private fun upsertNodeInternal(db: SQLiteDatabase, node: MemoryNode) {
        val values = ContentValues().apply {
            put("id", node.id)
            put("namespace", node.namespace)
            put("content", node.content)
            put("title", node.title)
            put("memory_class", node.memoryClass.wireName)
            put("is_document", if (node.isDocument) 1 else 0)
            put("confidence", node.confidence)
            put("stability_days", node.stabilityDays)
            put("access_count", node.accessCount)
            put("created_at_ms", node.createdAtMs)
            put("updated_at_ms", node.updatedAtMs)
            put("last_accessed_at_ms", node.lastAccessedAtMs)
            put("is_superseded", if (node.isSuperseded) 1 else 0)
            put("superseded_by", node.supersededBy)
            put("source_url", node.sourceUrl)
            put("tags_json", TroveJson.encodeToString(node.tags))
            put("metadata_json", TroveJson.encodeToString(node.metadata))
            put("is_inferred", if (node.isInferred) 1 else 0)
            put("approved", if (node.approved) 1 else 0)
            put("lamport_clock", node.lamportClock)
            put("deleted", if (node.deleted) 1 else 0)
        }
        db.insertWithOnConflict("memories", null, values, SQLiteDatabase.CONFLICT_REPLACE)

        db.delete("memories_fts", "node_id = ?", arrayOf(node.id))
        if (!node.deleted) {
            val fts = ContentValues().apply {
                put("node_id", node.id)
                put("namespace", node.namespace)
                put("title", node.title.orEmpty())
                put("content", node.content)
                put("tags", node.tags.joinToString(" "))
            }
            db.insert("memories_fts", null, fts)
        }
    }

    private fun upsertEdgeInternal(db: SQLiteDatabase, edge: MemoryEdge) {
        val values = ContentValues().apply {
            put("id", edge.id)
            put("namespace", edge.namespace)
            put("source_id", edge.sourceId)
            put("target_id", edge.targetId)
            put("kind", edge.kind.wireName)
            put("weight", edge.weight)
            put("rationale", edge.rationale)
            put("created_at_ms", edge.createdAtMs)
            put("lamport_clock", edge.lamportClock)
        }
        db.insertWithOnConflict("memory_edges", null, values, SQLiteDatabase.CONFLICT_REPLACE)
    }

    private fun appendSyncLogInternal(
        db: SQLiteDatabase,
        namespace: String,
        lamportClock: Long,
        op: SyncOp,
        nodeId: String,
        payloadJson: String,
        timestampMs: Long
    ) {
        val values = ContentValues().apply {
            put("namespace", namespace)
            put("lamport_clock", lamportClock)
            put("device_id", getDeviceId())
            put("op", op.name)
            put("node_id", nodeId)
            put("payload_json", payloadJson)
            put("timestamp_ms", timestampMs)
            put("synced", 0)
        }
        db.insert("sync_changelog", null, values)
    }

    private fun getMemoryByIdRaw(nodeId: String): MemoryNode? {
        readableDatabase.query(
            "memories", null, "id = ?", arrayOf(nodeId), null, null, null, "1"
        ).use { c ->
            return if (c.moveToFirst()) c.toMemoryNode() else null
        }
    }

    private fun getMeta(key: String): String? {
        readableDatabase.query("kv_meta", arrayOf("v"), "k = ?", arrayOf(key), null, null, null, "1")
            .use { c -> return if (c.moveToFirst()) c.getString(0) else null }
    }

    private fun putMeta(key: String, value: String) {
        val cv = ContentValues().apply {
            put("k", key)
            put("v", value)
        }
        writableDatabase.insertWithOnConflict("kv_meta", null, cv, SQLiteDatabase.CONFLICT_REPLACE)
    }

    private fun Cursor.toMemoryNode(): MemoryNode {
        val tagsRaw = getString(getColumnIndexOrThrow("tags_json")) ?: "[]"
        val metaRaw = getString(getColumnIndexOrThrow("metadata_json")) ?: "{}"
        return MemoryNode(
            id = getString(getColumnIndexOrThrow("id")),
            namespace = getString(getColumnIndexOrThrow("namespace")),
            content = getString(getColumnIndexOrThrow("content")),
            title = getString(getColumnIndexOrThrow("title")),
            memoryClass = MemoryClass.fromWire(getString(getColumnIndexOrThrow("memory_class"))),
            isDocument = getInt(getColumnIndexOrThrow("is_document")) == 1,
            confidence = getDouble(getColumnIndexOrThrow("confidence")),
            stabilityDays = getDouble(getColumnIndexOrThrow("stability_days")),
            accessCount = getInt(getColumnIndexOrThrow("access_count")),
            createdAtMs = getLong(getColumnIndexOrThrow("created_at_ms")),
            updatedAtMs = getLong(getColumnIndexOrThrow("updated_at_ms")),
            lastAccessedAtMs = getLong(getColumnIndexOrThrow("last_accessed_at_ms")),
            isSuperseded = getInt(getColumnIndexOrThrow("is_superseded")) == 1,
            supersededBy = getString(getColumnIndexOrThrow("superseded_by")),
            sourceUrl = getString(getColumnIndexOrThrow("source_url")),
            tags = runCatching { TroveJson.decodeFromString<List<String>>(tagsRaw) }.getOrDefault(emptyList()),
            metadata = runCatching { TroveJson.decodeFromString<Map<String, String>>(metaRaw) }.getOrDefault(emptyMap()),
            isInferred = getInt(getColumnIndexOrThrow("is_inferred")) == 1,
            approved = getInt(getColumnIndexOrThrow("approved")) == 1,
            lamportClock = getLong(getColumnIndexOrThrow("lamport_clock")),
            deleted = getInt(getColumnIndexOrThrow("deleted")) == 1
        )
    }

    private fun Cursor.toMemoryEdge(): MemoryEdge = MemoryEdge(
        id = getString(getColumnIndexOrThrow("id")),
        namespace = getString(getColumnIndexOrThrow("namespace")),
        sourceId = getString(getColumnIndexOrThrow("source_id")),
        targetId = getString(getColumnIndexOrThrow("target_id")),
        kind = EdgeKind.fromWire(getString(getColumnIndexOrThrow("kind"))),
        weight = getDouble(getColumnIndexOrThrow("weight")),
        rationale = getString(getColumnIndexOrThrow("rationale")),
        createdAtMs = getLong(getColumnIndexOrThrow("created_at_ms")),
        lamportClock = getLong(getColumnIndexOrThrow("lamport_clock"))
    )

    // ---- Initial Editorial Seed Data (first-run offline experience) ----

    private fun ensureInitializedAndSeeded() {
        if (getMeta(KEY_SEEDED) == "1") return
        val now = System.currentTimeMillis()
        val day = 86_400_000L

        val seedNodes = listOf(
            MemoryNode(
                id = "doc_arch_01",
                namespace = "default",
                title = "Trove Local-First Architecture Spec",
                content = "Trove stores all personal and coding memory in a single SQLite WAL database with FTS full-text indexing, local semantic vectors, Ebbinghaus temporal decay, and conflict-free Lamport sync deltas to optional self-hosted trove-server instances.",
                memoryClass = MemoryClass.DOCUMENT,
                isDocument = true,
                confidence = 0.98,
                stabilityDays = 45.0,
                accessCount = 7,
                createdAtMs = now - 6 * day,
                updatedAtMs = now - 1 * day,
                lastAccessedAtMs = now - 4 * 3_600_000L,
                sourceUrl = "https://trove.velofy.co/docs/architecture",
                tags = listOf("architecture", "sqlite", "local-first"),
                lamportClock = 1L
            ),
            MemoryNode(
                id = "doc_design_02",
                namespace = "default",
                title = "Editorial Memory Graph Visual System",
                content = "Paper Light (#FFFFFF / #F7F7F8 / #091120) and Obsidian Night (#050608 / #0D0F13) palettes paired with serif display headers, cobalt update edges, emerald extensions, and dreaming violet derived insights. Documents render as rounded rectangles; memories render as hexagons.",
                memoryClass = MemoryClass.DOCUMENT,
                isDocument = true,
                confidence = 0.96,
                stabilityDays = 40.0,
                accessCount = 5,
                createdAtMs = now - 5 * day,
                updatedAtMs = now - 2 * day,
                lastAccessedAtMs = now - 8 * 3_600_000L,
                tags = listOf("design", "editorial", "graph"),
                lamportClock = 2L
            ),
            MemoryNode(
                id = "mem_dec_01",
                namespace = "default",
                title = "Adopt Hybrid 4-Signal RRF Ranking",
                content = "Combine BM25 lexical recall, character-trigram cosine similarity, graph centrality degree, and Ebbinghaus forgetting-curve recency via Reciprocal Rank Fusion (k=60) so offline search works cleanly with zero cloud latency.",
                memoryClass = MemoryClass.DECISION,
                confidence = 0.94,
                stabilityDays = 28.0,
                accessCount = 6,
                createdAtMs = now - 4 * day,
                updatedAtMs = now - 1 * day,
                lastAccessedAtMs = now - 2 * 3_600_000L,
                tags = listOf("decision", "search", "rrf", "arch"),
                lamportClock = 3L
            ),
            MemoryNode(
                id = "mem_pref_01",
                namespace = "default",
                title = "Offline-First Sync Preference",
                content = "Prefer local SQLite WAL persistence as the source of truth on mobile; sync asynchronously over LAN or Tailscale using Bearer auth rather than requiring cloud accounts.",
                memoryClass = MemoryClass.PREFERENCE,
                confidence = 0.93,
                stabilityDays = 30.0,
                accessCount = 4,
                createdAtMs = now - 5 * day,
                updatedAtMs = now - 2 * day,
                lastAccessedAtMs = now - 12 * 3_600_000L,
                tags = listOf("preference", "sync", "privacy"),
                lamportClock = 4L
            ),
            MemoryNode(
                id = "mem_fact_old",
                namespace = "default",
                title = "Legacy Cloud-Only Embedding Note",
                content = "Initial prototype relied on remote cloud embeddings for semantic recall before offline trigram vectors and Rust FFI were introduced.",
                memoryClass = MemoryClass.FACT,
                confidence = 0.72,
                stabilityDays = 7.0,
                accessCount = 1,
                createdAtMs = now - 14 * day,
                updatedAtMs = now - 4 * day,
                lastAccessedAtMs = now - 12 * day,
                isSuperseded = true,
                supersededBy = "mem_dec_01",
                tags = listOf("legacy", "search"),
                lamportClock = 5L
            ),
            MemoryNode(
                id = "mem_proc_01",
                namespace = "default",
                title = "Android UDF StateFlow Convention",
                content = "Expose a single immutable UiState StateFlow from TroveViewModel, collect with collectAsStateWithLifecycle in Compose, and keep screens stateless for deterministic previews and unit tests.",
                memoryClass = MemoryClass.PROCEDURE,
                confidence = 0.92,
                stabilityDays = 24.0,
                accessCount = 5,
                createdAtMs = now - 3 * day,
                updatedAtMs = now - 1 * day,
                lastAccessedAtMs = now - 5 * 3_600_000L,
                tags = listOf("convention", "kotlin", "compose"),
                lamportClock = 6L
            ),
            MemoryNode(
                id = "mem_event_01",
                namespace = "default",
                title = "Shipped Android Share Sheet Capture",
                content = "Added ShareReceiverActivity listening for ACTION_SEND text/plain so Chrome links, article quotes, and code snippets flow directly into Trove memory with one tap.",
                memoryClass = MemoryClass.EVENT,
                confidence = 0.91,
                stabilityDays = 14.0,
                accessCount = 3,
                createdAtMs = now - 18 * 3_600_000L,
                updatedAtMs = now - 6 * 3_600_000L,
                lastAccessedAtMs = now - 1 * 3_600_000L,
                tags = listOf("ship", "android", "goal"),
                lamportClock = 7L
            ),
            MemoryNode(
                id = "mem_dream_01",
                namespace = "default",
                title = "Inferred: Zero-Latency Cognitive Recall Loop",
                content = "Combining SQLite WAL offline storage with 4-signal RRF and Share Sheet capture creates a closed-loop personal knowledge engine that remains responsive on flights and unreliable mobile networks.",
                memoryClass = MemoryClass.INFERRED,
                confidence = 0.81,
                stabilityDays = 12.0,
                accessCount = 1,
                createdAtMs = now - 10 * 3_600_000L,
                updatedAtMs = now - 10 * 3_600_000L,
                lastAccessedAtMs = now - 10 * 3_600_000L,
                tags = listOf("dream", "inferred", "local-first"),
                isInferred = true,
                approved = false,
                lamportClock = 8L
            )
        )

        val seedEdges = listOf(
            MemoryEdge(
                id = "edge_seed_1",
                namespace = "default",
                sourceId = "mem_dec_01",
                targetId = "mem_fact_old",
                kind = EdgeKind.UPDATES,
                weight = 0.98,
                rationale = "Replaces cloud-only embedding dependency with local 4-signal RRF",
                createdAtMs = now - 4 * day,
                lamportClock = 9L
            ),
            MemoryEdge(
                id = "edge_seed_2",
                namespace = "default",
                sourceId = "mem_dec_01",
                targetId = "doc_arch_01",
                kind = EdgeKind.REFERENCES,
                weight = 0.92,
                rationale = "Implements retrieval architecture described in spec",
                createdAtMs = now - 4 * day,
                lamportClock = 10L
            ),
            MemoryEdge(
                id = "edge_seed_3",
                namespace = "default",
                sourceId = "mem_pref_01",
                targetId = "doc_arch_01",
                kind = EdgeKind.EXTENDS,
                weight = 0.89,
                rationale = "Extends local-first storage with Tailscale sync preference",
                createdAtMs = now - 3 * day,
                lamportClock = 11L
            ),
            MemoryEdge(
                id = "edge_seed_4",
                namespace = "default",
                sourceId = "mem_dream_01",
                targetId = "mem_dec_01",
                kind = EdgeKind.DERIVES,
                weight = 0.86,
                rationale = "Dream cycle synthesized offline recall insight",
                createdAtMs = now - 10 * 3_600_000L,
                lamportClock = 12L
            ),
            MemoryEdge(
                id = "edge_seed_5",
                namespace = "default",
                sourceId = "mem_dream_01",
                targetId = "mem_event_01",
                kind = EdgeKind.DERIVES,
                weight = 0.84,
                rationale = "Connects Share Sheet capture with offline recall loop",
                createdAtMs = now - 10 * 3_600_000L,
                lamportClock = 13L
            ),
            MemoryEdge(
                id = "edge_seed_6",
                namespace = "default",
                sourceId = "mem_pref_01",
                targetId = "mem_fact_old",
                kind = EdgeKind.CONTRADICTS,
                weight = 0.78,
                rationale = "Offline-first preference conflicts with legacy cloud-only requirement",
                createdAtMs = now - 3 * day,
                lamportClock = 14L
            ),
            MemoryEdge(
                id = "edge_seed_7",
                namespace = "default",
                sourceId = "mem_proc_01",
                targetId = "doc_design_02",
                kind = EdgeKind.REFERENCES,
                weight = 0.82,
                rationale = "Compose UDF drives editorial graph & stream UI",
                createdAtMs = now - 2 * day,
                lamportClock = 15L
            )
        )

        val db = writableDatabase
        db.beginTransaction()
        try {
            seedNodes.forEach { upsertNodeInternal(db, it) }
            seedEdges.forEach { upsertEdgeInternal(db, it) }
            putMeta(KEY_LAMPORT_CLOCK, "16")
            putMeta(KEY_SEEDED, "1")
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
    }

    companion object {
        private const val DB_NAME = "trove_offline.db"
        private const val DB_VERSION = 1

        private const val KEY_DEVICE_ID = "device_id"
        private const val KEY_LAMPORT_CLOCK = "lamport_clock"
        private const val KEY_SYNC_CONFIG = "sync_config"
        private const val KEY_ACTIVE_NAMESPACE = "active_namespace"
        private const val KEY_DARK_THEME = "dark_theme"
        private const val KEY_SEEDED = "initial_seeded_v1"
    }
}

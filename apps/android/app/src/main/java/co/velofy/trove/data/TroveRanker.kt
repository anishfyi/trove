package co.velofy.trove.data

import java.util.Locale
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.ln
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * Pure-Kotlin offline ranking, Ebbinghaus temporal decay, hybrid RRF fusion,
 * character-trigram cosine vectorization, and deterministic graph layout engine.
 *
 * Shared between TroveLocalStore (runtime offline engine) and JVM unit tests.
 */
object TroveRanker {

    private const val MILLIS_PER_DAY = 86_400_000.0
    const val DEFAULT_RRF_K = 60.0

    private val TOKEN_REGEX = Regex("[\\p{L}\\p{N}_-]+")
    private val STOP_WORDS = setOf(
        "the", "and", "for", "with", "that", "this", "from", "are", "was", "were",
        "have", "has", "had", "not", "but", "into", "about", "your", "our", "they",
        "them", "then", "than", "when", "what", "where", "which", "will", "would",
        "could", "should", "can", "all", "any", "its", "use", "using", "used"
    )

    /**
     * Tokenizes normalized lowercase terms for BM25 and snippet matching.
     */
    fun tokenize(text: String): List<String> =
        TOKEN_REGEX.findAll(text.lowercase(Locale.US))
            .map { it.value }
            .filter { it.length >= 2 }
            .toList()

    /**
     * Significant keywords (stop-words removed) used for clustering & contradiction analysis.
     */
    fun significantTerms(text: String): Set<String> =
        tokenize(text).filterTo(LinkedHashSet()) { it.length >= 3 && it !in STOP_WORDS }

    /**
     * Builds an L2-normalized character 3-gram vector over normalized text.
     * Captures morphological similarity, typos, URLs, and code identifiers offline with zero ML weights.
     */
    fun charTrigramVector(text: String): Map<String, Double> {
        val normalized = " " + text.lowercase(Locale.US)
            .replace(Regex("\\s+"), " ")
            .trim() + " "
        if (normalized.length < 3) return emptyMap()

        val counts = HashMap<String, Double>(normalized.length)
        for (i in 0..(normalized.length - 3)) {
            val tri = normalized.substring(i, i + 3)
            counts[tri] = (counts[tri] ?: 0.0) + 1.0
        }

        // Sublinear TF weighting + L2 normalization
        var sumSq = 0.0
        for ((k, v) in counts) {
            val w = 1.0 + ln(v)
            counts[k] = w
            sumSq += w * w
        }
        val norm = sqrt(sumSq)
        if (norm <= 1e-12) return emptyMap()
        for (k in counts.keys) {
            counts[k] = counts.getValue(k) / norm
        }
        return counts
    }

    /**
     * Cosine similarity between two L2-normalized sparse vectors in [0.0, 1.0].
     */
    fun cosineSimilarity(a: Map<String, Double>, b: Map<String, Double>): Double {
        if (a.isEmpty() || b.isEmpty()) return 0.0
        val (smaller, larger) = if (a.size <= b.size) a to b else b to a
        var dot = 0.0
        for ((key, value) in smaller) {
            val other = larger[key]
            if (other != null) {
                dot += value * other
            }
        }
        return dot.coerceIn(0.0, 1.0)
    }

    /**
     * Convenience character-trigram cosine similarity between two strings.
     */
    fun trigramCosine(a: String, b: String): Double =
        cosineSimilarity(charTrigramVector(a), charTrigramVector(b))

    /**
     * Ebbinghaus forgetting curve:
     *   R(t) = exp(-elapsedDays / effectiveStabilityDays)
     * where effective stability grows logarithmically with access count and linearly with confidence.
     */
    fun ebbinghausRetention(
        lastAccessedAtMs: Long,
        nowMs: Long,
        baseStabilityDays: Double = 14.0,
        accessCount: Int = 1,
        confidence: Double = 0.85
    ): Double {
        val elapsedDays = max(0.0, (nowMs - lastAccessedAtMs).toDouble() / MILLIS_PER_DAY)
        val safeBase = max(1.0, baseStabilityDays)
        val rehearsalBoost = 1.0 + 0.55 * ln(1.0 + max(0, accessCount).toDouble())
        val confidenceBoost = 0.65 + 0.50 * confidence.coerceIn(0.0, 1.0)
        val effectiveStability = safeBase * rehearsalBoost * confidenceBoost
        return exp(-elapsedDays / effectiveStability).coerceIn(0.0, 1.0)
    }

    /**
     * Computes Okapi BM25 scores over a corpus of tokenized documents.
     */
    fun bm25Scores(
        query: String,
        documents: List<Pair<String, String>>,
        k1: Double = 1.5,
        b: Double = 0.75
    ): Map<String, Double> {
        val queryTerms = tokenize(query).distinct()
        if (queryTerms.isEmpty() || documents.isEmpty()) return emptyMap()

        val tokenizedDocs = documents.map { (id, text) -> id to tokenize(text) }
        val docCount = tokenizedDocs.size.toDouble()
        val avgDocLen = max(1.0, tokenizedDocs.sumOf { it.second.size } / docCount)

        // Document frequency per query term
        val df = HashMap<String, Int>(queryTerms.size)
        for (term in queryTerms) {
            df[term] = tokenizedDocs.count { (_, tokens) -> tokens.contains(term) }
        }

        val scores = HashMap<String, Double>(documents.size)
        for ((id, tokens) in tokenizedDocs) {
            if (tokens.isEmpty()) {
                scores[id] = 0.0
                continue
            }
            val tf = HashMap<String, Int>()
            for (t in tokens) {
                tf[t] = (tf[t] ?: 0) + 1
            }
            val docLen = tokens.size.toDouble()
            var score = 0.0
            for (term in queryTerms) {
                val freq = tf[term] ?: 0
                if (freq == 0) continue
                val n = df[term] ?: 0
                val idf = ln(((docCount - n + 0.5) / (n + 0.5)) + 1.0)
                val denom = freq + k1 * (1.0 - b + b * (docLen / avgDocLen))
                score += idf * ((freq * (k1 + 1.0)) / denom)
            }
            scores[id] = max(0.0, score)
        }
        return scores
    }

    /**
     * Performs 4-signal Reciprocal Rank Fusion (BM25 + Trigram Vector + Graph Centrality + Ebbinghaus Recency)
     * returning ranked HybridSearchHit objects with normalized [0..1] micro-bar breakdowns.
     */
    fun hybridRank(
        query: String,
        nodes: List<MemoryNode>,
        edges: List<MemoryEdge>,
        mode: SearchMode = SearchMode.HYBRID,
        ftsBonusById: Map<String, Double> = emptyMap(),
        limit: Int = 20,
        nowMs: Long = System.currentTimeMillis(),
        rrfK: Double = DEFAULT_RRF_K
    ): List<HybridSearchHit> {
        val candidates = nodes.filter { node ->
            !node.deleted && when (mode) {
                SearchMode.HYBRID -> true
                SearchMode.MEMORIES -> !node.isDocument
                SearchMode.CHUNKS -> node.isDocument || node.content.length >= 140
            }
        }
        if (candidates.isEmpty()) return emptyList()

        // Build adjacency degrees for graph centrality signal
        val degreeById = HashMap<String, Double>()
        for (edge in edges) {
            val weight = when (edge.kind) {
                EdgeKind.UPDATES -> 1.3
                EdgeKind.DERIVES -> 1.2
                EdgeKind.EXTENDS -> 1.1
                EdgeKind.REFERENCES -> 0.9
                EdgeKind.CONTRADICTS -> 0.7
            } * edge.weight
            degreeById[edge.sourceId] = (degreeById[edge.sourceId] ?: 0.0) + weight
            degreeById[edge.targetId] = (degreeById[edge.targetId] ?: 0.0) + weight
        }
        val maxDegree = max(1.0, degreeById.values.maxOrNull() ?: 1.0)

        val trimmedQuery = query.trim()
        val corpusText = candidates.map { node ->
            val combined = buildString {
                if (!node.title.isNullOrBlank()) {
                    append(node.title).append(' ').append(node.title).append(' ')
                }
                append(node.content)
                if (node.tags.isNotEmpty()) {
                    append(' ').append(node.tags.joinToString(" "))
                }
            }
            node.id to combined
        }

        val rawBm25 = if (trimmedQuery.isEmpty()) {
            candidates.associate { it.id to 0.0 }
        } else {
            bm25Scores(trimmedQuery, corpusText).mapValues { (id, score) ->
                score + (ftsBonusById[id] ?: 0.0)
            }
        }
        val maxBm25 = max(1e-6, rawBm25.values.maxOrNull() ?: 0.0)

        val queryVec = if (trimmedQuery.isEmpty()) emptyMap() else charTrigramVector(trimmedQuery)
        val rawVector = corpusText.associate { (id, text) ->
            id to if (queryVec.isEmpty()) 0.0 else cosineSimilarity(queryVec, charTrigramVector(text))
        }
        val maxVector = max(1e-6, rawVector.values.maxOrNull() ?: 0.0)

        val rawGraph = candidates.associate { it.id to ((degreeById[it.id] ?: 0.0) / maxDegree).coerceIn(0.0, 1.0) }
        val rawRecency = candidates.associate { it.id to it.retentionAt(nowMs) }

        // Compute 1-based ranks per signal
        val bm25Rank = rankMap(rawBm25)
        val vectorRank = rankMap(rawVector)
        val graphRank = rankMap(rawGraph)
        val recencyRank = rankMap(rawRecency)

        // Signal weights adapt gently to mode and empty-query browse state
        val (wBm25, wVector, wGraph, wRecency) = when {
            trimmedQuery.isEmpty() -> Quad(0.0, 0.0, 0.35, 0.65)
            mode == SearchMode.CHUNKS -> Quad(0.45, 0.35, 0.08, 0.12)
            mode == SearchMode.MEMORIES -> Quad(0.32, 0.36, 0.16, 0.16)
            else -> Quad(0.36, 0.34, 0.15, 0.15)
        }

        val scored = candidates.mapNotNull { node ->
            val bm = (rawBm25[node.id] ?: 0.0)
            val vec = (rawVector[node.id] ?: 0.0)
            val gr = (rawGraph[node.id] ?: 0.0)
            val rec = (rawRecency[node.id] ?: 0.0)

            // If user provided a query, filter out pure zero-lexical/near-zero-vector noise unless corpus is small
            if (trimmedQuery.isNotEmpty() && bm <= 0.0 && vec < 0.06 && candidates.size > 6) {
                return@mapNotNull null
            }

            val rrfBm25 = if (bm > 0.0) wBm25 / (rrfK + (bm25Rank[node.id] ?: candidates.size)) else 0.0
            val rrfVec = if (vec > 0.0) wVector / (rrfK + (vectorRank[node.id] ?: candidates.size)) else 0.0
            val rrfGraph = wGraph / (rrfK + (graphRank[node.id] ?: candidates.size))
            val rrfRec = wRecency / (rrfK + (recencyRank[node.id] ?: candidates.size))

            // Penalize superseded & unapproved inferred nodes gently so active canonical truth rises first
            val statusMultiplier = when {
                node.isSuperseded -> 0.55
                node.isInferred && !node.approved -> 0.82
                else -> 1.0
            }
            val totalRrf = (rrfBm25 + rrfVec + rrfGraph + rrfRec) * statusMultiplier * (0.85 + 0.15 * node.confidence)

            val normBm25 = if (bm > 0.0) (bm / maxBm25).coerceIn(0.0, 1.0) else 0.0
            val normVec = if (vec > 0.0) (vec / maxVector).coerceIn(0.0, 1.0) else 0.0

            val breakdown = ScoreBreakdown(
                bm25 = normBm25,
                vector = normVec,
                graph = gr,
                recency = rec,
                rrfCombined = totalRrf
            )
            val snippet = buildSnippet(node.content, trimmedQuery)
            val matchType = when {
                trimmedQuery.isEmpty() -> "recency"
                normBm25 >= 0.5 && normVec >= 0.5 -> "hybrid"
                normBm25 > normVec -> "lexical"
                else -> "semantic"
            }
            Triple(node, breakdown, snippet to matchType)
        }.sortedByDescending { it.second.rrfCombined }
            .take(limit)

        val topScore = max(1e-9, scored.firstOrNull()?.second?.rrfCombined ?: 1.0)
        return scored.mapIndexed { idx, (node, breakdown, meta) ->
            HybridSearchHit(
                memory = node,
                snippet = meta.first,
                rank = idx + 1,
                score = (breakdown.rrfCombined / topScore).coerceIn(0.0, 1.0),
                breakdown = breakdown,
                matchType = meta.second
            )
        }
    }

    /**
     * Extracts a centered readable snippet around the first matching query term.
     */
    fun buildSnippet(content: String, query: String, maxChars: Int = 180): String {
        val clean = content.replace(Regex("\\s+"), " ").trim()
        if (clean.length <= maxChars) return clean
        val terms = tokenize(query)
        val firstHitIdx = terms.mapNotNull { term ->
            val idx = clean.indexOf(term, ignoreCase = true)
            if (idx >= 0) idx else null
        }.minOrNull() ?: 0

        val start = max(0, firstHitIdx - maxChars / 3)
        val end = min(clean.length, start + maxChars)
        val prefix = if (start > 0) "..." else ""
        val suffix = if (end < clean.length) "..." else ""
        return prefix + clean.substring(start, end).trim() + suffix
    }

    /**
     * Deterministic force-directed + radial layout for Trove's Memory Graph.
     * Places Document nodes along an inner structured ring and Memory nodes around their connected
     * hubs, then runs Fruchterman-Reingold style repulsion & spring attraction so nodes never overlap.
     */
    fun computeGraphLayout(
        nodes: List<MemoryNode>,
        edges: List<MemoryEdge>,
        canvasSpan: Float = 920f,
        iterations: Int = 55
    ): Map<String, GraphNodePosition> {
        if (nodes.isEmpty()) return emptyMap()
        if (nodes.size == 1) {
            return mapOf(nodes[0].id to GraphNodePosition(nodes[0].id, 0f, 0f, 0))
        }

        val degree = HashMap<String, Int>()
        val validIds = nodes.mapTo(HashSet()) { it.id }
        val activeEdges = edges.filter { it.sourceId in validIds && it.targetId in validIds && it.sourceId != it.targetId }
        for (edge in activeEdges) {
            degree[edge.sourceId] = (degree[edge.sourceId] ?: 0) + 1
            degree[edge.targetId] = (degree[edge.targetId] ?: 0) + 1
        }

        // Deterministic initial placement: Documents inner ring, Memories outer golden-angle spiral
        val docs = nodes.filter { it.isDocument || it.memoryClass == MemoryClass.DOCUMENT }.sortedBy { it.id }
        val mems = nodes.filterNot { it.isDocument || it.memoryClass == MemoryClass.DOCUMENT }.sortedBy { it.id }

        val posX = HashMap<String, Float>(nodes.size)
        val posY = HashMap<String, Float>(nodes.size)

        val docRadius = if (docs.size <= 1) 0f else canvasSpan * 0.22f
        docs.forEachIndexed { idx, node ->
            val angle = (2.0 * PI * idx / max(1, docs.size)) - PI / 2.0
            posX[node.id] = (cos(angle) * docRadius).toFloat()
            posY[node.id] = (sin(angle) * docRadius).toFloat()
        }

        val goldenAngle = 2.399963229728653 // radians
        mems.forEachIndexed { idx, node ->
            val ringFrac = sqrt((idx + 1).toDouble() / max(1, mems.size).toDouble())
            val radius = canvasSpan * (0.28f + 0.34f * ringFrac.toFloat())
            val angle = idx * goldenAngle
            posX[node.id] = (cos(angle) * radius).toFloat()
            posY[node.id] = (sin(angle) * radius).toFloat()
        }

        val orderedIds = nodes.map { it.id }.sorted()
        val k = max(135f, canvasSpan / sqrt(nodes.size.toFloat() + 1f))
        val dispX = HashMap<String, Float>(nodes.size)
        val dispY = HashMap<String, Float>(nodes.size)

        var temperature = canvasSpan * 0.14f
        val cooling = temperature / (iterations + 1)

        repeat(iterations) {
            for (id in orderedIds) {
                dispX[id] = 0f
                dispY[id] = 0f
            }

            // Pairwise Coulomb repulsion to prevent node overlap
            for (i in orderedIds.indices) {
                val u = orderedIds[i]
                val ux = posX.getValue(u)
                val uy = posY.getValue(u)
                for (j in (i + 1) until orderedIds.size) {
                    val v = orderedIds[j]
                    val dx = ux - posX.getValue(v)
                    val dy = uy - posY.getValue(v)
                    val dist = max(12f, sqrt(dx * dx + dy * dy))
                    val repulse = (k * k) / dist
                    val fx = (dx / dist) * repulse
                    val fy = (dy / dist) * repulse
                    dispX[u] = dispX.getValue(u) + fx
                    dispY[u] = dispY.getValue(u) + fy
                    dispX[v] = dispX.getValue(v) - fx
                    dispY[v] = dispY.getValue(v) - fy
                }
            }

            // Spring attraction along edges
            for (edge in activeEdges) {
                val u = edge.sourceId
                val v = edge.targetId
                val dx = posX.getValue(u) - posX.getValue(v)
                val dy = posY.getValue(u) - posY.getValue(v)
                val dist = max(12f, sqrt(dx * dx + dy * dy))
                val idealLen = k * 0.92f
                val attract = ((dist - idealLen) * 0.45f) * (0.7f + 0.3f * edge.weight.toFloat())
                val fx = (dx / dist) * attract
                val fy = (dy / dist) * attract
                dispX[u] = dispX.getValue(u) - fx
                dispY[u] = dispY.getValue(u) - fy
                dispX[v] = dispX.getValue(v) + fx
                dispY[v] = dispY.getValue(v) + fy
            }

            // Gentle central gravity so disconnected components stay framed
            for (id in orderedIds) {
                val x = posX.getValue(id)
                val y = posY.getValue(id)
                val dx = dispX.getValue(id) - x * 0.08f
                val dy = dispY.getValue(id) - y * 0.08f
                val mag = max(0.001f, sqrt(dx * dx + dy * dy))
                val step = min(mag, temperature)
                posX[id] = x + (dx / mag) * step
                posY[id] = y + (dy / mag) * step
            }
            temperature = max(4f, temperature - cooling)
        }

        // Enforce strict minimum separation distance so hexagons & rounded rects never collide visually
        val minSep = 112f
        repeat(8) {
            for (i in orderedIds.indices) {
                val u = orderedIds[i]
                for (j in (i + 1) until orderedIds.size) {
                    val v = orderedIds[j]
                    val dx = posX.getValue(u) - posX.getValue(v)
                    val dy = posY.getValue(u) - posY.getValue(v)
                    val dist = sqrt(dx * dx + dy * dy)
                    if (dist < minSep) {
                        val safeDist = max(0.1f, dist)
                        val push = (minSep - dist) * 0.52f
                        val ux = if (dist < 0.1f) 1f else dx / safeDist
                        val uy = if (dist < 0.1f) 0f else dy / safeDist
                        posX[u] = posX.getValue(u) + ux * push
                        posY[u] = posY.getValue(u) + uy * push
                        posX[v] = posX.getValue(v) - ux * push
                        posY[v] = posY.getValue(v) - uy * push
                    }
                }
            }
        }

        // Re-center around (0, 0)
        val meanX = orderedIds.map { posX.getValue(it) }.average().toFloat()
        val meanY = orderedIds.map { posY.getValue(it) }.average().toFloat()

        return orderedIds.associateWith { id ->
            GraphNodePosition(
                nodeId = id,
                x = posX.getValue(id) - meanX,
                y = posY.getValue(id) - meanY,
                degree = degree[id] ?: 0
            )
        }
    }

    private fun rankMap(scores: Map<String, Double>): Map<String, Int> {
        val sorted = scores.entries.sortedWith(
            compareByDescending<Map.Entry<String, Double>> { it.value }.thenBy { it.key }
        )
        val ranks = HashMap<String, Int>(sorted.size)
        sorted.forEachIndexed { idx, entry ->
            ranks[entry.key] = idx + 1
        }
        return ranks
    }

    private data class Quad(val a: Double, val b: Double, val c: Double, val d: Double)
}

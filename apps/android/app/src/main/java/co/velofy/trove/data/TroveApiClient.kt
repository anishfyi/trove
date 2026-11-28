package co.velofy.trove.data

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.IOException
import java.net.URLEncoder
import java.nio.charset.StandardCharsets
import java.util.concurrent.TimeUnit

/**
 * Async OkHttp + Kotlinx Serialization client for `trove-server` v1 HTTP API.
 *
 * Defaults to `http://10.0.2.2:7370` (Android emulator loopback to host machine) and supports
 * self-hosted LAN, Tailscale, or HTTPS endpoints with optional Bearer token authentication.
 */
class TroveApiClient(
    private val httpClient: OkHttpClient = defaultHttpClient(),
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO
) {

    @Volatile
    private var config: SyncServerConfig = SyncServerConfig()

    fun updateConfig(newConfig: SyncServerConfig) {
        config = newConfig.copy(baseUrl = normalizeBaseUrl(newConfig.baseUrl))
    }

    fun currentConfig(): SyncServerConfig = config

    suspend fun health(): Result<HealthStatus> = executeGet("/api/v1/health") { body ->
        TroveJson.decodeFromString<HealthStatus>(body)
    }

    suspend fun listMemories(namespace: String, limit: Int = 200): Result<List<MemoryNode>> =
        executeGet("/api/v1/ns/${enc(namespace)}/memories?limit=$limit") { body ->
            TroveJson.decodeFromString<List<MemoryNode>>(body)
        }

    suspend fun remember(namespace: String, request: IngestRequest): Result<MemoryNode> =
        executePost(
            path = "/api/v1/ns/${enc(namespace)}/memories",
            bodyJson = TroveJson.encodeToString(request)
        ) { body ->
            TroveJson.decodeFromString<MemoryNode>(body)
        }

    suspend fun deleteMemory(namespace: String, nodeId: String): Result<Unit> =
        executeDelete("/api/v1/ns/${enc(namespace)}/memories/${enc(nodeId)}")

    suspend fun search(namespace: String, request: SearchRequest): Result<SearchResponse> =
        executePost(
            path = "/api/v1/ns/${enc(namespace)}/search",
            bodyJson = TroveJson.encodeToString(request)
        ) { body ->
            TroveJson.decodeFromString<SearchResponse>(body)
        }

    suspend fun recall(namespace: String, request: RecallRequest): Result<RecallPack> =
        executePost(
            path = "/api/v1/ns/${enc(namespace)}/recall",
            bodyJson = TroveJson.encodeToString(request)
        ) { body ->
            TroveJson.decodeFromString<RecallPack>(body)
        }

    suspend fun profile(namespace: String): Result<UserProfile> =
        executeGet("/api/v1/ns/${enc(namespace)}/profile") { body ->
            TroveJson.decodeFromString<UserProfile>(body)
        }

    suspend fun graph(namespace: String, limit: Int = 150): Result<GraphView> =
        executeGet("/api/v1/ns/${enc(namespace)}/graph?limit=$limit") { body ->
            TroveJson.decodeFromString<GraphView>(body)
        }

    suspend fun dream(namespace: String): Result<DreamReport> =
        executePost(
            path = "/api/v1/ns/${enc(namespace)}/dream",
            bodyJson = "{}"
        ) { body ->
            TroveJson.decodeFromString<DreamReport>(body)
        }

    suspend fun sync(namespace: String, outgoingDelta: SyncDelta): Result<SyncDelta> =
        executePost(
            path = "/api/v1/ns/${enc(namespace)}/sync",
            bodyJson = TroveJson.encodeToString(outgoingDelta)
        ) { body ->
            TroveJson.decodeFromString<SyncDelta>(body)
        }

    private suspend fun <T> executeGet(path: String, parser: (String) -> T): Result<T> =
        withContext(ioDispatcher) {
            try {
                val req = buildRequest(path).get().build()
                httpClient.newCall(req).execute().use { response ->
                    val raw = response.body?.string().orEmpty()
                    if (!response.isSuccessful) {
                        return@withContext Result.failure(
                            IOException("HTTP ${response.code} on GET $path: ${raw.take(240)}")
                        )
                    }
                    Result.success(parser(raw))
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                Result.failure(e)
            }
        }

    private suspend fun <T> executePost(
        path: String,
        bodyJson: String,
        parser: (String) -> T
    ): Result<T> = withContext(ioDispatcher) {
        try {
            val req = buildRequest(path)
                .post(bodyJson.toRequestBody(JSON_MEDIA_TYPE))
                .build()
            httpClient.newCall(req).execute().use { response ->
                val raw = response.body?.string().orEmpty()
                if (!response.isSuccessful) {
                    return@withContext Result.failure(
                        IOException("HTTP ${response.code} on POST $path: ${raw.take(240)}")
                    )
                }
                Result.success(parser(raw))
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            Result.failure(e)
        }
    }

    private suspend fun executeDelete(path: String): Result<Unit> = withContext(ioDispatcher) {
        try {
            val req = buildRequest(path).delete().build()
            httpClient.newCall(req).execute().use { response ->
                if (!response.isSuccessful) {
                    val raw = response.body?.string().orEmpty()
                    return@withContext Result.failure(
                        IOException("HTTP ${response.code} on DELETE $path: ${raw.take(240)}")
                    )
                }
                Result.success(Unit)
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            Result.failure(e)
        }
    }

    private fun buildRequest(path: String): Request.Builder {
        val cfg = config
        val url = "${normalizeBaseUrl(cfg.baseUrl)}$path"
        return Request.Builder()
            .url(url)
            .header("Accept", "application/json")
            .header("User-Agent", "TroveAndroid/0.1.0")
            .apply {
                val token = cfg.authToken.trim()
                if (token.isNotEmpty()) {
                    header("Authorization", "Bearer $token")
                }
            }
    }

    private fun enc(segment: String): String =
        URLEncoder.encode(segment.trim().ifEmpty { "default" }, StandardCharsets.UTF_8.name())

    private fun normalizeBaseUrl(raw: String): String {
        val trimmed = raw.trim().trimEnd('/')
        if (trimmed.isEmpty()) return "http://10.0.2.2:7370"
        return if (trimmed.startsWith("http://") || trimmed.startsWith("https://")) {
            trimmed
        } else {
            "http://$trimmed"
        }
    }

    companion object {
        private val JSON_MEDIA_TYPE = "application/json; charset=utf-8".toMediaType()

        fun defaultHttpClient(): OkHttpClient = OkHttpClient.Builder()
            .connectTimeout(8, TimeUnit.SECONDS)
            .readTimeout(20, TimeUnit.SECONDS)
            .writeTimeout(15, TimeUnit.SECONDS)
            .retryOnConnectionFailure(true)
            .build()
    }
}

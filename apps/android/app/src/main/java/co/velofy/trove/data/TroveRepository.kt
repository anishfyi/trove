package co.velofy.trove.data

import android.content.Context
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

/**
 * Local-first repository combining:
 * 1. Native Rust FFI (`TroveNativeBridge`) when `libtrove_ffi.so` is bundled
 * 2. Offline Android SQLite + FTS4 + RRF engine (`TroveLocalStore`) for 100% zero-cloud operation
 * 3. Optional bidirectional `SyncDelta` reconciliation with `trove-server` (`TroveApiClient`)
 */
class TroveRepository(
    private val localStore: TroveLocalStore,
    private val apiClient: TroveApiClient,
    private val nativeBridge: TroveNativeBridge,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO
) {

    init {
        apiClient.updateConfig(localStore.getSyncConfig())
    }

    val engineLabel: String
        get() = nativeBridge.engineLabel

    fun getSavedNamespace(): String = localStore.getSavedNamespace()

    fun saveActiveNamespace(namespace: String) = localStore.saveActiveNamespace(namespace)

    fun isDarkThemePreferred(): Boolean = localStore.isDarkThemePreferred()

    fun saveDarkThemePreferred(dark: Boolean) = localStore.saveDarkThemePreferred(dark)

    fun getSyncConfig(): SyncServerConfig = localStore.getSyncConfig()

    suspend fun updateSyncConfig(config: SyncServerConfig) = withContext(ioDispatcher) {
        localStore.saveSyncConfig(config)
        apiClient.updateConfig(config)
    }

    suspend fun listNamespaces(): List<String> = withContext(ioDispatcher) {
        localStore.listNamespaces()
    }

    suspend fun listMemories(
        namespace: String,
        includeSuperseded: Boolean = true
    ): List<MemoryNode> = withContext(ioDispatcher) {
        localStore.listMemories(namespace, includeSuperseded = includeSuperseded)
    }

    suspend fun remember(namespace: String, request: IngestRequest): MemoryNode =
        withContext(ioDispatcher) {
            // Try Rust FFI first when bundled; always mirror to local SQLite store for immediate offline UI
            nativeBridge.rememberOrNull(namespace, request)
            val saved = localStore.remember(namespace, request)
            if (localStore.getSyncConfig().autoSyncEnabled) {
                runCatching { syncNamespace(namespace) }
            }
            saved
        }

    suspend fun supersede(
        namespace: String,
        oldNodeId: String,
        newContent: String,
        newTitle: String? = null
    ): MemoryNode = withContext(ioDispatcher) {
        localStore.supersede(namespace, oldNodeId, newContent, newTitle)
    }

    suspend fun approveInferred(nodeId: String): MemoryNode? = withContext(ioDispatcher) {
        localStore.approveInferred(nodeId)
    }

    suspend fun deleteMemory(nodeId: String): Boolean = withContext(ioDispatcher) {
        localStore.deleteMemory(nodeId)
    }

    suspend fun search(
        namespace: String,
        query: String,
        mode: SearchMode = SearchMode.HYBRID,
        limit: Int = 25
    ): SearchResponse = withContext(ioDispatcher) {
        nativeBridge.searchOrNull(namespace, query, mode, limit)
            ?: localStore.search(namespace, query, mode = mode, limit = limit)
    }

    suspend fun recall(
        namespace: String,
        query: String,
        charBudget: Int = 2400,
        mode: SearchMode = SearchMode.HYBRID
    ): RecallPack = withContext(ioDispatcher) {
        nativeBridge.recallOrNull(namespace, query, charBudget)
            ?: localStore.recall(namespace, query, charBudget = charBudget, mode = mode)
    }

    suspend fun profile(namespace: String): UserProfile = withContext(ioDispatcher) {
        nativeBridge.profileOrNull(namespace)
            ?: localStore.buildProfile(namespace)
    }

    suspend fun graph(namespace: String, limit: Int = 120): GraphView = withContext(ioDispatcher) {
        val nativeGraph = nativeBridge.graphOrNull(namespace, limit)
        if (nativeGraph != null && nativeGraph.positions.isNotEmpty()) {
            nativeGraph
        } else {
            localStore.getGraph(namespace, limit = limit)
        }
    }

    suspend fun runDream(namespace: String): DreamReport = withContext(ioDispatcher) {
        nativeBridge.dreamOrNull(namespace)
            ?: localStore.runDream(namespace)
    }

    suspend fun checkServerHealth(): Result<HealthStatus> = apiClient.health()

    /**
     * Bidirectional conflict-free Lamport delta reconciliation with `trove-server`.
     */
    suspend fun syncNamespace(namespace: String): Result<SyncOutcome> = withContext(ioDispatcher) {
        try {
            val cfg = localStore.getSyncConfig()
            val outgoing = nativeBridge.syncExportOrNull(namespace, cfg.lastSyncedCursor)
                ?: localStore.exportSyncDelta(namespace, cfg.lastSyncedCursor)

            val remoteResult = apiClient.sync(namespace, outgoing)
            val remoteDelta = remoteResult.getOrElse { err ->
                return@withContext Result.failure(err)
            }

            nativeBridge.syncImportOrNull(namespace, remoteDelta)
            val applied = localStore.importSyncDelta(remoteDelta)
            val newCursor = maxOf(cfg.lastSyncedCursor, outgoing.newCursor, remoteDelta.newCursor)
            val updatedCfg = cfg.copy(
                lastSyncedCursor = newCursor,
                lastSyncedAtMs = System.currentTimeMillis()
            )
            localStore.saveSyncConfig(updatedCfg)
            apiClient.updateConfig(updatedCfg)

            Result.success(
                SyncOutcome(
                    pushedEntries = outgoing.entries.size,
                    pulledNodes = remoteDelta.nodes.size,
                    appliedChanges = applied,
                    newCursor = newCursor,
                    lamportClock = localStore.currentLamportClock()
                )
            )
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            Result.failure(e)
        }
    }

    data class SyncOutcome(
        val pushedEntries: Int,
        val pulledNodes: Int,
        val appliedChanges: Int,
        val newCursor: Long,
        val lamportClock: Long
    )

    companion object {
        @Volatile
        private var instance: TroveRepository? = null

        fun getInstance(context: Context): TroveRepository {
            return instance ?: synchronized(this) {
                instance ?: run {
                    val appCtx = context.applicationContext
                    val localStore = TroveLocalStore(appCtx)
                    val apiClient = TroveApiClient()
                    val nativeDbPath = File(appCtx.filesDir, "trove_native.db").absolutePath
                    val nativeBridge = TroveNativeBridge(nativeDbPath)
                    TroveRepository(
                        localStore = localStore,
                        apiClient = apiClient,
                        nativeBridge = nativeBridge
                    ).also { instance = it }
                }
            }
        }
    }
}

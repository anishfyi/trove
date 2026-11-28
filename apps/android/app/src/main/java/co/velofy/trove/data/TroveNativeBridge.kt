package co.velofy.trove.data

import kotlinx.serialization.encodeToString
import java.io.Closeable
import java.util.concurrent.atomic.AtomicLong

/**
 * JNI wrapper for Trove's native Rust core (`libtrove_ffi.so`).
 *
 * Gracefully degrades to the pure-Kotlin SQLite offline engine (`TroveLocalStore`) when the
 * native `.so` libraries have not yet been cross-compiled into `src/main/jniLibs/{arm64-v8a,x86_64}/`
 * during local debug builds.
 */
class TroveNativeBridge(
    private val dbPath: String
) : Closeable {

    private val handle = AtomicLong(0L)

    val isAvailable: Boolean
        get() = isNativeLoaded && handle.get() != 0L

    val engineLabel: String
        get() = if (isAvailable) "trove-ffi (Rust JNI)" else "trove-jvm (SQLite Offline)"

    init {
        if (isNativeLoaded) {
            try {
                val ptr = nativeOpen(dbPath)
                if (ptr != 0L) {
                    handle.set(ptr)
                }
            } catch (_: UnsatisfiedLinkError) {
                handle.set(0L)
            } catch (_: Throwable) {
                handle.set(0L)
            }
        }
    }

    // ---- JNI external declarations exported by libtrove_ffi.so ----

    external fun nativeOpen(dbPath: String): Long

    external fun nativeClose(handle: Long)

    external fun nativeRemember(
        handle: Long,
        namespace: String,
        requestJson: String
    ): String

    external fun nativeSearch(
        handle: Long,
        namespace: String,
        query: String,
        mode: String,
        limit: Int
    ): String

    external fun nativeRecall(
        handle: Long,
        namespace: String,
        query: String,
        charBudget: Int
    ): String

    external fun nativeProfile(
        handle: Long,
        namespace: String
    ): String

    external fun nativeGraph(
        handle: Long,
        namespace: String,
        limit: Int
    ): String

    external fun nativeDream(
        handle: Long,
        namespace: String
    ): String

    external fun nativeSyncExport(
        handle: Long,
        namespace: String,
        sinceCursor: Long
    ): String

    external fun nativeSyncImport(
        handle: Long,
        namespace: String,
        deltaJson: String
    ): String

    // ---- Typed Kotlin wrappers returning null when falling back to JVM engine ----

    fun rememberOrNull(namespace: String, request: IngestRequest): MemoryNode? =
        invokeJson { ptr ->
            val payload = TroveJson.encodeToString(request)
            val raw = nativeRemember(ptr, namespace, payload)
            TroveJson.decodeFromString<MemoryNode>(raw)
        }

    fun searchOrNull(
        namespace: String,
        query: String,
        mode: SearchMode,
        limit: Int
    ): SearchResponse? = invokeJson { ptr ->
        val raw = nativeSearch(ptr, namespace, query, mode.wireName, limit)
        TroveJson.decodeFromString<SearchResponse>(raw)
    }

    fun recallOrNull(
        namespace: String,
        query: String,
        charBudget: Int
    ): RecallPack? = invokeJson { ptr ->
        val raw = nativeRecall(ptr, namespace, query, charBudget)
        TroveJson.decodeFromString<RecallPack>(raw)
    }

    fun profileOrNull(namespace: String): UserProfile? = invokeJson { ptr ->
        val raw = nativeProfile(ptr, namespace)
        TroveJson.decodeFromString<UserProfile>(raw)
    }

    fun graphOrNull(namespace: String, limit: Int): GraphView? = invokeJson { ptr ->
        val raw = nativeGraph(ptr, namespace, limit)
        TroveJson.decodeFromString<GraphView>(raw)
    }

    fun dreamOrNull(namespace: String): DreamReport? = invokeJson { ptr ->
        val raw = nativeDream(ptr, namespace)
        TroveJson.decodeFromString<DreamReport>(raw)
    }

    fun syncExportOrNull(namespace: String, sinceCursor: Long): SyncDelta? = invokeJson { ptr ->
        val raw = nativeSyncExport(ptr, namespace, sinceCursor)
        TroveJson.decodeFromString<SyncDelta>(raw)
    }

    fun syncImportOrNull(namespace: String, delta: SyncDelta): SyncDelta? = invokeJson { ptr ->
        val payload = TroveJson.encodeToString(delta)
        val raw = nativeSyncImport(ptr, namespace, payload)
        TroveJson.decodeFromString<SyncDelta>(raw)
    }

    private inline fun <T> invokeJson(block: (Long) -> T): T? {
        val ptr = handle.get()
        if (!isNativeLoaded || ptr == 0L) return null
        return try {
            block(ptr)
        } catch (_: UnsatisfiedLinkError) {
            null
        } catch (_: Throwable) {
            null
        }
    }

    override fun close() {
        val ptr = handle.getAndSet(0L)
        if (isNativeLoaded && ptr != 0L) {
            try {
                nativeClose(ptr)
            } catch (_: Throwable) {
                // Ignore native teardown faults
            }
        }
    }

    companion object {
        @Volatile
        private var nativeLoaded: Boolean = false

        @Volatile
        private var loadAttempted: Boolean = false

        @JvmStatic
        val isNativeLoaded: Boolean
            get() {
                ensureLoaded()
                return nativeLoaded
            }

        private fun ensureLoaded() {
            if (loadAttempted) return
            synchronized(this) {
                if (loadAttempted) return
                loadAttempted = true
                nativeLoaded = try {
                    System.loadLibrary("trove_ffi")
                    true
                } catch (_: UnsatisfiedLinkError) {
                    false
                } catch (_: SecurityException) {
                    false
                }
            }
        }
    }
}

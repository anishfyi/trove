package co.velofy.trove.viewmodel

import androidx.compose.runtime.Immutable
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import co.velofy.trove.data.DreamReport
import co.velofy.trove.data.EdgeKind
import co.velofy.trove.data.GraphView
import co.velofy.trove.data.HealthStatus
import co.velofy.trove.data.HybridSearchHit
import co.velofy.trove.data.IngestRequest
import co.velofy.trove.data.MemoryClass
import co.velofy.trove.data.MemoryNode
import co.velofy.trove.data.RecallPack
import co.velofy.trove.data.SearchMode
import co.velofy.trove.data.SyncServerConfig
import co.velofy.trove.data.TroveRepository
import co.velofy.trove.data.UserProfile
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

@Immutable
sealed interface SyncStatus {
    data object OfflineReady : SyncStatus
    data object Syncing : SyncStatus
    data class Synced(val message: String, val cursor: Long) : SyncStatus
    data class Error(val message: String) : SyncStatus
}

@Immutable
data class TroveUiState(
    val activeNamespace: String = "default",
    val availableNamespaces: List<String> = listOf("default"),
    val isDarkMode: Boolean = false,
    val engineLabel: String = "trove-jvm (SQLite Offline)",
    val isLoading: Boolean = true,

    // Stream
    val memories: List<MemoryNode> = emptyList(),
    val selectedClassFilter: MemoryClass? = null,
    val showSuperseded: Boolean = false,

    // Graph
    val graphView: GraphView = GraphView(),
    val selectedGraphNodeId: String? = null,
    val graphConsoleMode: Boolean = true,
    val visibleEdgeKinds: Set<EdgeKind> = EdgeKind.entries.toSet(),

    // Profile Brain
    val userProfile: UserProfile = UserProfile(),

    // Hybrid Search & Recall Workbench
    val searchQuery: String = "",
    val searchMode: SearchMode = SearchMode.HYBRID,
    val searchResults: List<HybridSearchHit> = emptyList(),
    val searchTookMs: Long = 0L,
    val isSearching: Boolean = false,
    val recallCharBudget: Int = 2400,
    val recallPack: RecallPack = RecallPack(),

    // Dreaming & Consolidation Studio
    val isDreaming: Boolean = false,
    val lastDreamReport: DreamReport? = null,

    // Sync & Server Bridge
    val syncConfig: SyncServerConfig = SyncServerConfig(),
    val syncStatus: SyncStatus = SyncStatus.OfflineReady,
    val serverHealth: HealthStatus? = null,

    // Transient Feedback
    val snackbarMessage: String? = null
) {
    val filteredMemories: List<MemoryNode>
        get() = memories.filter { node ->
            (showSuperseded || !node.isSuperseded) &&
                (selectedClassFilter == null || node.memoryClass == selectedClassFilter)
        }

    val pendingInferredMemories: List<MemoryNode>
        get() = memories.filter { it.isInferred && !it.approved && !it.deleted }

    val selectedGraphNode: MemoryNode?
        get() = selectedGraphNodeId?.let { id -> graphView.nodes.firstOrNull { it.id == id } }
}

class TroveViewModel(
    private val repository: TroveRepository
) : ViewModel() {

    private val _uiState = MutableStateFlow(
        TroveUiState(
            activeNamespace = repository.getSavedNamespace(),
            isDarkMode = repository.isDarkThemePreferred(),
            engineLabel = repository.engineLabel,
            syncConfig = repository.getSyncConfig()
        )
    )
    val uiState: StateFlow<TroveUiState> = _uiState.asStateFlow()

    private var searchDebounceJob: Job? = null

    init {
        refreshAll()
    }

    fun refreshAll() {
        val ns = _uiState.value.activeNamespace
        viewModelScope.launch {
            _uiState.update { it.copy(isLoading = true) }
            try {
                val namespaces = repository.listNamespaces()
                val memories = repository.listMemories(ns, includeSuperseded = true)
                val graph = repository.graph(ns)
                val profile = repository.profile(ns)
                val query = _uiState.value.searchQuery
                val mode = _uiState.value.searchMode
                val budget = _uiState.value.recallCharBudget
                val searchResp = repository.search(ns, query, mode = mode)
                val recall = repository.recall(ns, query, charBudget = budget, mode = mode)

                _uiState.update { state ->
                    state.copy(
                        isLoading = false,
                        availableNamespaces = namespaces,
                        memories = memories,
                        graphView = graph,
                        userProfile = profile,
                        searchResults = searchResp.hits,
                        searchTookMs = searchResp.tookMs,
                        recallPack = recall,
                        syncConfig = repository.getSyncConfig(),
                        selectedGraphNodeId = state.selectedGraphNodeId?.takeIf { sel ->
                            graph.nodes.any { it.id == sel }
                        }
                    )
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                _uiState.update {
                    it.copy(
                        isLoading = false,
                        snackbarMessage = "Failed to load memory store: ${e.message}"
                    )
                }
            }
        }
    }

    // ---- Namespace & Theme ----

    fun switchNamespace(namespace: String) {
        val clean = namespace.trim().lowercase().replace(Regex("[^a-z0-9._-]"), "-")
            .ifEmpty { "default" }
        repository.saveActiveNamespace(clean)
        _uiState.update {
            it.copy(
                activeNamespace = clean,
                selectedGraphNodeId = null,
                selectedClassFilter = null,
                lastDreamReport = null
            )
        }
        refreshAll()
    }

    fun toggleTheme() {
        val next = !_uiState.value.isDarkMode
        repository.saveDarkThemePreferred(next)
        _uiState.update { it.copy(isDarkMode = next) }
    }

    // ---- Stream Filters & Memory Mutations ----

    fun setClassFilter(memoryClass: MemoryClass?) {
        _uiState.update { it.copy(selectedClassFilter = memoryClass) }
    }

    fun toggleShowSuperseded() {
        _uiState.update { it.copy(showSuperseded = !it.showSuperseded) }
    }

    fun rememberMemory(
        content: String,
        title: String? = null,
        memoryClass: MemoryClass = MemoryClass.FACT,
        isDocument: Boolean = false,
        sourceUrl: String? = null,
        tagsRaw: String = ""
    ) {
        val cleanContent = content.trim()
        if (cleanContent.isEmpty()) {
            showSnackbar("Memory content cannot be empty")
            return
        }
        val tags = tagsRaw.split(',', ' ')
            .map { it.trim().removePrefix("#") }
            .filter { it.isNotEmpty() }
            .distinct()

        val ns = _uiState.value.activeNamespace
        viewModelScope.launch {
            try {
                val saved = repository.remember(
                    namespace = ns,
                    request = IngestRequest(
                        content = cleanContent,
                        title = title?.trim()?.takeIf { it.isNotEmpty() },
                        memoryClass = if (isDocument) MemoryClass.DOCUMENT else memoryClass,
                        isDocument = isDocument || memoryClass == MemoryClass.DOCUMENT,
                        sourceUrl = sourceUrl?.trim()?.takeIf { it.isNotEmpty() },
                        tags = tags
                    )
                )
                refreshAll()
                showSnackbar("Saved \"${saved.displayTitle()}\" to $ns")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                showSnackbar("Could not save memory: ${e.message}")
            }
        }
    }

    fun supersedeMemory(oldNodeId: String, newContent: String, newTitle: String? = null) {
        val clean = newContent.trim()
        if (clean.isEmpty()) {
            showSnackbar("Replacement content cannot be empty")
            return
        }
        val ns = _uiState.value.activeNamespace
        viewModelScope.launch {
            try {
                val created = repository.supersede(ns, oldNodeId, clean, newTitle)
                _uiState.update { it.copy(selectedGraphNodeId = created.id) }
                refreshAll()
                showSnackbar("Superseded with \"${created.displayTitle()}\" (UPDATES edge created)")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                showSnackbar("Supersede failed: ${e.message}")
            }
        }
    }

    fun deleteMemory(nodeId: String) {
        viewModelScope.launch {
            try {
                val removed = repository.deleteMemory(nodeId)
                if (removed) {
                    if (_uiState.value.selectedGraphNodeId == nodeId) {
                        _uiState.update { it.copy(selectedGraphNodeId = null) }
                    }
                    refreshAll()
                    showSnackbar("Memory removed from local store")
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                showSnackbar("Delete failed: ${e.message}")
            }
        }
    }

    // ---- Graph Controls ----

    fun selectGraphNode(nodeId: String?) {
        _uiState.update { it.copy(selectedGraphNodeId = nodeId) }
    }

    fun toggleGraphConsoleMode() {
        _uiState.update { it.copy(graphConsoleMode = !it.graphConsoleMode) }
    }

    fun toggleEdgeKindFilter(kind: EdgeKind) {
        _uiState.update { state ->
            val current = state.visibleEdgeKinds
            val next = if (kind in current && current.size > 1) {
                current - kind
            } else {
                current + kind
            }
            state.copy(visibleEdgeKinds = next)
        }
    }

    // ---- Search & Budgeted Recall ----

    fun updateSearchQuery(query: String) {
        _uiState.update { it.copy(searchQuery = query) }
        scheduleSearchAndRecall(debounceMs = 140L)
    }

    fun setSearchMode(mode: SearchMode) {
        _uiState.update { it.copy(searchMode = mode) }
        scheduleSearchAndRecall(debounceMs = 0L)
    }

    fun setRecallCharBudget(budget: Int) {
        val clamped = budget.coerceIn(400, 8000)
        _uiState.update { it.copy(recallCharBudget = clamped) }
        scheduleSearchAndRecall(debounceMs = 80L)
    }

    fun runSearchAndRecallNow() {
        scheduleSearchAndRecall(debounceMs = 0L)
    }

    private fun scheduleSearchAndRecall(debounceMs: Long) {
        searchDebounceJob?.cancel()
        searchDebounceJob = viewModelScope.launch {
            if (debounceMs > 0L) delay(debounceMs)
            val snap = _uiState.value
            _uiState.update { it.copy(isSearching = true) }
            try {
                val resp = repository.search(snap.activeNamespace, snap.searchQuery, mode = snap.searchMode)
                val recall = repository.recall(
                    namespace = snap.activeNamespace,
                    query = snap.searchQuery,
                    charBudget = snap.recallCharBudget,
                    mode = snap.searchMode
                )
                _uiState.update {
                    it.copy(
                        isSearching = false,
                        searchResults = resp.hits,
                        searchTookMs = resp.tookMs,
                        recallPack = recall
                    )
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                _uiState.update {
                    it.copy(
                        isSearching = false,
                        snackbarMessage = "Search failed: ${e.message}"
                    )
                }
            }
        }
    }

    // ---- Profile Brain ----

    fun refreshProfile() {
        val ns = _uiState.value.activeNamespace
        viewModelScope.launch {
            try {
                val profile = repository.profile(ns)
                _uiState.update { it.copy(userProfile = profile) }
                showSnackbar("Profile brain refreshed for $ns")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                showSnackbar("Profile refresh error: ${e.message}")
            }
        }
    }

    // ---- Dream Consolidation Studio ----

    fun runDreamCycle() {
        if (_uiState.value.isDreaming) return
        val ns = _uiState.value.activeNamespace
        viewModelScope.launch {
            _uiState.update { it.copy(isDreaming = true) }
            try {
                val report = repository.runDream(ns)
                _uiState.update {
                    it.copy(
                        isDreaming = false,
                        lastDreamReport = report
                    )
                }
                refreshAll()
                showSnackbar(
                    "Dream complete: ${report.inferredMemories.size} inferred, ${report.contradictionsDetected} contradictions"
                )
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                _uiState.update { it.copy(isDreaming = false) }
                showSnackbar("Dream cycle failed: ${e.message}")
            }
        }
    }

    fun approveInferredMemory(nodeId: String) {
        viewModelScope.launch {
            try {
                val approved = repository.approveInferred(nodeId)
                refreshAll()
                if (approved != null) {
                    showSnackbar("Promoted \"${approved.displayTitle()}\" into durable memory")
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                showSnackbar("Approve failed: ${e.message}")
            }
        }
    }

    fun declineInferredMemory(nodeId: String) {
        viewModelScope.launch {
            try {
                repository.deleteMemory(nodeId)
                refreshAll()
                showSnackbar("Declined inferred memory candidate")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                showSnackbar("Decline failed: ${e.message}")
            }
        }
    }

    // ---- Sync & Server Settings ----

    fun updateSyncServerConfig(baseUrl: String, authToken: String, autoSync: Boolean) {
        val current = _uiState.value.syncConfig
        val updated = current.copy(
            baseUrl = baseUrl.trim().ifEmpty { "http://10.0.2.2:7370" },
            authToken = authToken.trim(),
            autoSyncEnabled = autoSync
        )
        viewModelScope.launch {
            repository.updateSyncConfig(updated)
            _uiState.update { it.copy(syncConfig = updated) }
            showSnackbar("Saved sync server configuration")
        }
    }

    fun testServerConnection() {
        viewModelScope.launch {
            _uiState.update { it.copy(syncStatus = SyncStatus.Syncing) }
            val result = repository.checkServerHealth()
            result.fold(
                onSuccess = { health ->
                    _uiState.update {
                        it.copy(
                            serverHealth = health,
                            syncStatus = SyncStatus.Synced(
                                message = "Connected (${health.engine} v${health.version})",
                                cursor = it.syncConfig.lastSyncedCursor
                            )
                        )
                    }
                    showSnackbar("Connected to ${health.engine} (${health.totalMemories} memories)")
                },
                onFailure = { err ->
                    _uiState.update {
                        it.copy(
                            serverHealth = null,
                            syncStatus = SyncStatus.Error(err.message ?: "Unreachable (running offline)")
                        )
                    }
                    showSnackbar("Server unreachable — continuing 100% offline")
                }
            )
        }
    }

    fun syncNow() {
        val ns = _uiState.value.activeNamespace
        viewModelScope.launch {
            _uiState.update { it.copy(syncStatus = SyncStatus.Syncing) }
            val result = repository.syncNamespace(ns)
            result.fold(
                onSuccess = { outcome ->
                    _uiState.update {
                        it.copy(
                            syncConfig = repository.getSyncConfig(),
                            syncStatus = SyncStatus.Synced(
                                message = "↑${outcome.pushedEntries} ↓${outcome.pulledNodes} · L${outcome.lamportClock}",
                                cursor = outcome.newCursor
                            )
                        )
                    }
                    refreshAll()
                    showSnackbar("Synced $ns: pushed ${outcome.pushedEntries}, applied ${outcome.appliedChanges}")
                },
                onFailure = { err ->
                    _uiState.update {
                        it.copy(
                            syncStatus = SyncStatus.Error(err.message ?: "Sync failed (offline)")
                        )
                    }
                    showSnackbar("Sync offline: ${err.message?.take(80) ?: "server unavailable"}")
                }
            )
        }
    }

    fun showSnackbar(message: String) {
        _uiState.update { it.copy(snackbarMessage = message) }
    }

    fun consumeSnackbar() {
        _uiState.update { it.copy(snackbarMessage = null) }
    }

    class Factory(private val repository: TroveRepository) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            require(modelClass.isAssignableFrom(TroveViewModel::class.java)) {
                "Unsupported ViewModel class: ${modelClass.name}"
            }
            return TroveViewModel(repository) as T
        }
    }
}

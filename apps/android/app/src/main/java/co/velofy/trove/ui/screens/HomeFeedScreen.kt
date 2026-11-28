package co.velofy.trove.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.DarkMode
import androidx.compose.material.icons.outlined.DeleteOutline
import androidx.compose.material.icons.outlined.History
import androidx.compose.material.icons.outlined.Hub
import androidx.compose.material.icons.outlined.LightMode
import androidx.compose.material.icons.outlined.Sync
import androidx.compose.material.icons.outlined.UnfoldMore
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import co.velofy.trove.data.MemoryClass
import co.velofy.trove.data.MemoryNode
import co.velofy.trove.ui.theme.TroveTheme
import co.velofy.trove.ui.theme.colorFor
import co.velofy.trove.ui.theme.formatRelativeTime
import co.velofy.trove.viewmodel.SyncStatus
import co.velofy.trove.viewmodel.TroveUiState

@Composable
fun HomeFeedScreen(
    state: TroveUiState,
    onSwitchNamespace: (String) -> Unit,
    onToggleTheme: () -> Unit,
    onSelectClassFilter: (MemoryClass?) -> Unit,
    onToggleShowSuperseded: () -> Unit,
    onRemember: (content: String, title: String?, memoryClass: MemoryClass, isDoc: Boolean, sourceUrl: String?, tags: String) -> Unit,
    onDeleteMemory: (String) -> Unit,
    onInspectInGraph: (String) -> Unit,
    onSyncNow: () -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = TroveTheme.palette
    var showNamespaceDialog by remember { mutableStateOf(false) }
    var showQuickCapture by remember { mutableStateOf(false) }

    val visibleMemories = state.filteredMemories

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(palette.bg)
    ) {
        Column(modifier = Modifier.fillMaxSize()) {
            // Editorial Masthead
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp, vertical = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Text(
                        text = "Trove",
                        style = MaterialTheme.typography.headlineLarge,
                        color = palette.ink
                    )
                    // Namespace selector pill
                    Surface(
                        color = palette.surface,
                        shape = RoundedCornerShape(20.dp),
                        border = BorderStroke(1.dp, palette.hairline),
                        modifier = Modifier.clickable { showNamespaceDialog = true }
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp)
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(
                                        when (state.syncStatus) {
                                            is SyncStatus.Synced -> palette.ok
                                            is SyncStatus.Syncing -> palette.cobalt
                                            is SyncStatus.Error -> palette.err
                                            SyncStatus.OfflineReady -> palette.cobalt
                                        }
                                    )
                            )
                            Text(
                                text = state.activeNamespace,
                                style = MaterialTheme.typography.labelMedium,
                                color = palette.ink
                            )
                            Icon(
                                imageVector = Icons.Outlined.UnfoldMore,
                                contentDescription = "Switch namespace",
                                tint = palette.inkMuted,
                                modifier = Modifier.size(14.dp)
                            )
                        }
                    }
                }

                Row(verticalAlignment = Alignment.CenterVertically) {
                    IconButton(onClick = onSyncNow) {
                        Icon(
                            imageVector = Icons.Outlined.Sync,
                            contentDescription = "Sync now",
                            tint = palette.inkSecondary,
                            modifier = Modifier.size(20.dp)
                        )
                    }
                    IconButton(onClick = onToggleShowSuperseded) {
                        Icon(
                            imageVector = Icons.Outlined.History,
                            contentDescription = "Toggle superseded memories",
                            tint = if (state.showSuperseded) palette.cobalt else palette.inkMuted,
                            modifier = Modifier.size(20.dp)
                        )
                    }
                    IconButton(onClick = onToggleTheme) {
                        Icon(
                            imageVector = if (state.isDarkMode) Icons.Outlined.LightMode else Icons.Outlined.DarkMode,
                            contentDescription = "Toggle Paper Light / Obsidian Night",
                            tint = palette.ink,
                            modifier = Modifier.size(20.dp)
                        )
                    }
                }
            }

            // Telemetry Sub-bar
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp)
                    .padding(bottom = 10.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = "${visibleMemories.size} memories · ${state.graphView.edges.size} links · ${state.engineLabel}",
                    style = MaterialTheme.typography.labelSmall,
                    color = palette.inkMuted
                )
                if (state.pendingInferredMemories.isNotEmpty()) {
                    Surface(
                        color = palette.dreamingVioletTint,
                        shape = RoundedCornerShape(12.dp)
                    ) {
                        Text(
                            text = "${state.pendingInferredMemories.size} dream pending",
                            style = MaterialTheme.typography.labelSmall,
                            color = palette.dreamingViolet,
                            modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp)
                        )
                    }
                }
            }

            // Class Filter Rail
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp, vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                FilterChip(
                    selected = state.selectedClassFilter == null,
                    onClick = { onSelectClassFilter(null) },
                    label = { Text("All", style = MaterialTheme.typography.labelMedium) },
                    colors = FilterChipDefaults.filterChipColors(
                        selectedContainerColor = palette.ink,
                        selectedLabelColor = palette.bg,
                        containerColor = palette.surface,
                        labelColor = palette.inkSecondary
                    ),
                    border = FilterChipDefaults.filterChipBorder(
                        enabled = true,
                        selected = state.selectedClassFilter == null,
                        borderColor = palette.hairline
                    )
                )
                MemoryClass.entries.forEach { cls ->
                    val selected = state.selectedClassFilter == cls
                    val tint = palette.colorFor(cls)
                    FilterChip(
                        selected = selected,
                        onClick = { onSelectClassFilter(if (selected) null else cls) },
                        label = { Text(cls.label, style = MaterialTheme.typography.labelMedium) },
                        colors = FilterChipDefaults.filterChipColors(
                            selectedContainerColor = tint.copy(alpha = 0.16f),
                            selectedLabelColor = tint,
                            containerColor = palette.surface,
                            labelColor = palette.inkSecondary
                        ),
                        border = FilterChipDefaults.filterChipBorder(
                            enabled = true,
                            selected = selected,
                            borderColor = palette.hairline,
                            selectedBorderColor = tint.copy(alpha = 0.5f)
                        )
                    )
                }
            }

            HorizontalDivider(color = palette.hairline, modifier = Modifier.padding(top = 6.dp))

            // Memory Stream List
            if (visibleMemories.isEmpty()) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(32.dp),
                    contentAlignment = Alignment.Center
                ) {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Text(
                            text = "Quiet namespace",
                            style = MaterialTheme.typography.headlineMedium,
                            color = palette.ink
                        )
                        Text(
                            text = "Capture a memory, paste a URL in Dream Studio, or share any quote from Chrome directly into Trove.",
                            style = MaterialTheme.typography.bodyMedium,
                            color = palette.inkMuted
                        )
                    }
                }
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 92.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    items(
                        items = visibleMemories,
                        key = { it.id },
                        contentType = { it.memoryClass.wireName }
                    ) { memory ->
                        SwipeableMemoryCard(
                            memory = memory,
                            onInspectInGraph = { onInspectInGraph(memory.id) },
                            onDelete = { onDeleteMemory(memory.id) }
                        )
                    }
                }
            }
        }

        // Quick Capture FAB
        FloatingActionButton(
            onClick = { showQuickCapture = true },
            containerColor = palette.cobalt,
            contentColor = Color.White,
            shape = RoundedCornerShape(16.dp),
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(18.dp)
        ) {
            Icon(Icons.Outlined.Add, contentDescription = "Capture memory")
        }

        if (showNamespaceDialog) {
            NamespaceSwitcherDialog(
                activeNamespace = state.activeNamespace,
                namespaces = state.availableNamespaces,
                onSelect = {
                    onSwitchNamespace(it)
                    showNamespaceDialog = false
                },
                onDismiss = { showNamespaceDialog = false }
            )
        }

        if (showQuickCapture) {
            val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
            ModalBottomSheet(
                onDismissRequest = { showQuickCapture = false },
                sheetState = sheetState,
                containerColor = palette.bg,
                contentColor = palette.ink
            ) {
                QuickCaptureSheetContent(
                    namespace = state.activeNamespace,
                    onSave = { content, title, cls, isDoc, url, tags ->
                        onRemember(content, title, cls, isDoc, url, tags)
                        showQuickCapture = false
                    },
                    onCancel = { showQuickCapture = false }
                )
            }
        }
    }
}

@Composable
private fun SwipeableMemoryCard(
    memory: MemoryNode,
    onInspectInGraph: () -> Unit,
    onDelete: () -> Unit
) {
    val palette = TroveTheme.palette
    val dismissState = rememberSwipeToDismissBoxState()

    LaunchedEffect(dismissState.currentValue) {
        when (dismissState.currentValue) {
            SwipeToDismissBoxValue.EndToStart -> {
                onDelete()
            }
            SwipeToDismissBoxValue.StartToEnd -> {
                onInspectInGraph()
                dismissState.reset()
            }
            SwipeToDismissBoxValue.Settled -> Unit
        }
    }

    SwipeToDismissBox(
        state = dismissState,
        backgroundContent = {
            val direction = dismissState.dismissDirection
            val bgColor = when (direction) {
                SwipeToDismissBoxValue.EndToStart -> palette.errTint
                SwipeToDismissBoxValue.StartToEnd -> palette.cobaltTint
                else -> Color.Transparent
            }
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .clip(RoundedCornerShape(14.dp))
                    .background(bgColor)
                    .padding(horizontal = 20.dp),
                contentAlignment = if (direction == SwipeToDismissBoxValue.EndToStart) {
                    Alignment.CenterEnd
                } else {
                    Alignment.CenterStart
                }
            ) {
                if (direction == SwipeToDismissBoxValue.EndToStart) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text("Delete", style = MaterialTheme.typography.labelMedium, color = palette.err)
                        Icon(Icons.Outlined.DeleteOutline, contentDescription = null, tint = palette.err)
                    }
                } else if (direction == SwipeToDismissBoxValue.StartToEnd) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        Icon(Icons.Outlined.Hub, contentDescription = null, tint = palette.cobalt)
                        Text("Open in Graph", style = MaterialTheme.typography.labelMedium, color = palette.cobalt)
                    }
                }
            }
        }
    ) {
        MemoryEditorialCard(
            memory = memory,
            onClick = onInspectInGraph
        )
    }
}

@Composable
private fun MemoryEditorialCard(
    memory: MemoryNode,
    onClick: () -> Unit
) {
    val palette = TroveTheme.palette
    val classColor = palette.colorFor(memory.memoryClass)
    val retentionPct = (memory.retentionAt() * 100).toInt()
    val confidencePct = (memory.confidence * 100).toInt()

    Surface(
        color = palette.surface,
        shape = RoundedCornerShape(14.dp),
        border = BorderStroke(
            width = 1.dp,
            color = if (memory.isInferred && !memory.approved) {
                palette.dreamingViolet.copy(alpha = 0.45f)
            } else {
                palette.hairline
            }
        ),
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Surface(
                        color = classColor.copy(alpha = 0.12f),
                        shape = RoundedCornerShape(6.dp)
                    ) {
                        Text(
                            text = if (memory.isDocument) "■ DOC" else "⬡ ${memory.memoryClass.label.uppercase()}",
                            style = MaterialTheme.typography.labelSmall,
                            color = classColor,
                            modifier = Modifier.padding(horizontal = 7.dp, vertical = 3.dp)
                        )
                    }
                    if (memory.isSuperseded) {
                        Surface(color = palette.errTint, shape = RoundedCornerShape(6.dp)) {
                            Text(
                                text = "SUPERSEDED",
                                style = MaterialTheme.typography.labelSmall,
                                color = palette.err,
                                modifier = Modifier.padding(horizontal = 6.dp, vertical = 3.dp)
                            )
                        }
                    }
                    if (memory.isInferred && !memory.approved) {
                        Surface(color = palette.dreamingVioletTint, shape = RoundedCornerShape(6.dp)) {
                            Text(
                                text = "DREAM",
                                style = MaterialTheme.typography.labelSmall,
                                color = palette.dreamingViolet,
                                modifier = Modifier.padding(horizontal = 6.dp, vertical = 3.dp)
                            )
                        }
                    }
                }
                Text(
                    text = formatRelativeTime(memory.updatedAtMs),
                    style = MaterialTheme.typography.labelSmall,
                    color = palette.inkMuted
                )
            }

            if (!memory.title.isNullOrBlank()) {
                Text(
                    text = memory.title,
                    style = MaterialTheme.typography.titleLarge,
                    color = palette.ink,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis
                )
            }

            Text(
                text = memory.content,
                style = MaterialTheme.typography.bodyMedium,
                color = palette.inkSecondary,
                maxLines = 4,
                overflow = TextOverflow.Ellipsis
            )

            // Monospace metadata footer: Confidence + Retention + Tags
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(
                        text = "CONF $confidencePct%",
                        style = MaterialTheme.typography.labelSmall,
                        color = palette.inkMuted
                    )
                    Text(
                        text = "RET $retentionPct%",
                        style = MaterialTheme.typography.labelSmall,
                        color = if (retentionPct >= 70) palette.ok else if (retentionPct >= 45) palette.amber else palette.err
                    )
                    Text(
                        text = "${memory.accessCount}×",
                        style = MaterialTheme.typography.labelSmall,
                        color = palette.inkMuted
                    )
                }

                if (memory.tags.isNotEmpty()) {
                    Text(
                        text = memory.tags.take(3).joinToString(" ") { "#$it" },
                        style = MaterialTheme.typography.labelSmall,
                        color = palette.cobalt,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }
        }
    }
}

@Composable
private fun NamespaceSwitcherDialog(
    activeNamespace: String,
    namespaces: List<String>,
    onSelect: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val palette = TroveTheme.palette
    var newNamespace by remember { mutableStateOf("") }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = palette.bg,
        title = {
            Text("Namespaces", style = MaterialTheme.typography.headlineMedium, color = palette.ink)
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                namespaces.forEach { ns ->
                    val active = ns == activeNamespace
                    Surface(
                        color = if (active) palette.cobaltTint else palette.surface,
                        shape = RoundedCornerShape(10.dp),
                        border = BorderStroke(1.dp, if (active) palette.cobalt else palette.hairline),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onSelect(ns) }
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text(
                                text = ns,
                                style = MaterialTheme.typography.labelMedium,
                                color = if (active) palette.cobalt else palette.ink
                            )
                            if (active) {
                                Text("ACTIVE", style = MaterialTheme.typography.labelSmall, color = palette.cobalt)
                            }
                        }
                    }
                }
                Spacer(Modifier.height(4.dp))
                OutlinedTextField(
                    value = newNamespace,
                    onValueChange = { newNamespace = it },
                    label = { Text("Create or jump to namespace") },
                    placeholder = { Text("work, research, ios-app") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
            }
        },
        confirmButton = {
            Button(
                onClick = { if (newNamespace.isNotBlank()) onSelect(newNamespace) else onDismiss() },
                colors = ButtonDefaults.buttonColors(containerColor = palette.cobalt)
            ) {
                Text(if (newNamespace.isNotBlank()) "Switch" else "Done")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Close", color = palette.inkMuted)
            }
        }
    )
}

@Composable
private fun QuickCaptureSheetContent(
    namespace: String,
    onSave: (content: String, title: String?, memoryClass: MemoryClass, isDoc: Boolean, sourceUrl: String?, tags: String) -> Unit,
    onCancel: () -> Unit
) {
    val palette = TroveTheme.palette
    var title by remember { mutableStateOf("") }
    var content by remember { mutableStateOf("") }
    var sourceUrl by remember { mutableStateOf("") }
    var tags by remember { mutableStateOf("") }
    var selectedClass by remember { mutableStateOf(MemoryClass.FACT) }
    var isDocument by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp)
            .padding(bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Text(
            text = "Capture to $namespace",
            style = MaterialTheme.typography.headlineMedium,
            color = palette.ink
        )

        OutlinedTextField(
            value = title,
            onValueChange = { title = it },
            label = { Text("Headline (optional)") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth()
        )

        OutlinedTextField(
            value = content,
            onValueChange = { content = it },
            label = { Text("Memory, insight, quote, or decision") },
            minLines = 3,
            maxLines = 6,
            modifier = Modifier.fillMaxWidth()
        )

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            listOf(
                MemoryClass.FACT,
                MemoryClass.DECISION,
                MemoryClass.PREFERENCE,
                MemoryClass.CONCEPT,
                MemoryClass.PROCEDURE,
                MemoryClass.EVENT,
                MemoryClass.DOCUMENT
            ).forEach { cls ->
                val selected = selectedClass == cls
                FilterChip(
                    selected = selected,
                    onClick = {
                        selectedClass = cls
                        isDocument = cls == MemoryClass.DOCUMENT
                    },
                    label = { Text(cls.label, style = MaterialTheme.typography.labelSmall) }
                )
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            OutlinedTextField(
                value = tags,
                onValueChange = { tags = it },
                label = { Text("Tags (comma separated)") },
                singleLine = true,
                modifier = Modifier.weight(1f)
            )
            OutlinedTextField(
                value = sourceUrl,
                onValueChange = { sourceUrl = it },
                label = { Text("Source URL") },
                singleLine = true,
                modifier = Modifier.weight(1f)
            )
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = "Store as Document node (■ rounded rect)",
                style = MaterialTheme.typography.bodySmall,
                color = palette.inkSecondary
            )
            Switch(
                checked = isDocument,
                onCheckedChange = {
                    isDocument = it
                    if (it) selectedClass = MemoryClass.DOCUMENT
                }
            )
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.End
        ) {
            TextButton(onClick = onCancel) {
                Text("Cancel", color = palette.inkMuted)
            }
            Spacer(Modifier.width(8.dp))
            Button(
                onClick = {
                    onSave(
                        content,
                        title.takeIf { it.isNotBlank() },
                        selectedClass,
                        isDocument,
                        sourceUrl.takeIf { it.isNotBlank() },
                        tags
                    )
                },
                enabled = content.isNotBlank(),
                colors = ButtonDefaults.buttonColors(containerColor = palette.cobalt)
            ) {
                Text("Remember")
            }
        }
    }
}

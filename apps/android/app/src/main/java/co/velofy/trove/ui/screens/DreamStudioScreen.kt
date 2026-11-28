package co.velofy.trove.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.AutoAwesome
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.CloudSync
import androidx.compose.material.icons.outlined.NetworkCheck
import androidx.compose.material.icons.outlined.UploadFile
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import co.velofy.trove.data.MemoryClass
import co.velofy.trove.data.MemoryNode
import co.velofy.trove.ui.theme.TroveTheme
import co.velofy.trove.ui.theme.formatRelativeTime
import co.velofy.trove.viewmodel.SyncStatus
import co.velofy.trove.viewmodel.TroveUiState

@Composable
fun DreamStudioScreen(
    state: TroveUiState,
    onIngest: (content: String, title: String?, memoryClass: MemoryClass, isDoc: Boolean, sourceUrl: String?, tags: String) -> Unit,
    onRunDream: () -> Unit,
    onApproveInferred: (String) -> Unit,
    onDeclineInferred: (String) -> Unit,
    onSaveSyncConfig: (baseUrl: String, authToken: String, autoSync: Boolean) -> Unit,
    onTestConnection: () -> Unit,
    onSyncNow: () -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = TroveTheme.palette

    // Ingestion Studio local inputs
    var ingestTitle by remember { mutableStateOf("") }
    var ingestContent by remember { mutableStateOf("") }
    var ingestUrl by remember { mutableStateOf("") }
    var ingestTags by remember { mutableStateOf("") }
    var ingestClass by remember { mutableStateOf(MemoryClass.FACT) }
    var ingestAsDoc by remember { mutableStateOf(false) }

    // Sync server config local inputs
    var serverUrl by remember(state.syncConfig.baseUrl) { mutableStateOf(state.syncConfig.baseUrl) }
    var authToken by remember(state.syncConfig.authToken) { mutableStateOf(state.syncConfig.authToken) }
    var autoSync by remember(state.syncConfig.autoSyncEnabled) { mutableStateOf(state.syncConfig.autoSyncEnabled) }

    val pendingInferred = state.pendingInferredMemories

    LazyColumn(
        modifier = modifier
            .fillMaxSize()
            .background(palette.bg),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp)
    ) {
        // Masthead
        item(key = "dream_header") {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = "Dream & Ingest Studio",
                    style = MaterialTheme.typography.headlineLarge,
                    color = palette.ink
                )
                Text(
                    text = "INGESTION · MEMORY CONSOLIDATION · SELF-HOSTED SYNC BRIDGE",
                    style = MaterialTheme.typography.labelSmall,
                    color = palette.inkMuted
                )
            }
        }

        // 1. Dream Consolidation Lab
        item(key = "dream_lab") {
            Surface(
                color = palette.dreamingVioletTint,
                shape = RoundedCornerShape(16.dp),
                border = BorderStroke(1.dp, palette.dreamingViolet.copy(alpha = 0.35f))
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "Dream Consolidation",
                                style = MaterialTheme.typography.titleLarge,
                                color = palette.ink
                            )
                            Text(
                                text = "Clusters overlapping memories, synthesizes DERIVES insights, and flags polarity contradictions offline.",
                                style = MaterialTheme.typography.bodySmall,
                                color = palette.inkSecondary
                            )
                        }
                    }

                    Button(
                        onClick = onRunDream,
                        enabled = !state.isDreaming,
                        colors = ButtonDefaults.buttonColors(
                            containerColor = palette.dreamingViolet,
                            contentColor = Color.White
                        ),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        if (state.isDreaming) {
                            CircularProgressIndicator(
                                color = Color.White,
                                strokeWidth = 2.dp,
                                modifier = Modifier.size(16.dp)
                            )
                            Spacer(Modifier.width(8.dp))
                            Text("Dreaming across ${state.activeNamespace}...")
                        } else {
                            Icon(Icons.Outlined.AutoAwesome, contentDescription = null, modifier = Modifier.size(18.dp))
                            Spacer(Modifier.width(8.dp))
                            Text("Run Dream Cycle")
                        }
                    }

                    state.lastDreamReport?.let { report ->
                        Surface(
                            color = palette.bg.copy(alpha = 0.85f),
                            shape = RoundedCornerShape(10.dp),
                            border = BorderStroke(1.dp, palette.hairline)
                        ) {
                            Column(
                                modifier = Modifier.padding(12.dp),
                                verticalArrangement = Arrangement.spacedBy(6.dp)
                            ) {
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.SpaceBetween
                                ) {
                                    DreamStat("SCANNED", "${report.memoriesScanned}")
                                    DreamStat("CLUSTERS", "${report.clustersFound}")
                                    DreamStat("INFERRED", "${report.inferredMemories.size}")
                                    DreamStat("CONFLICTS", "${report.contradictionsDetected}")
                                    DreamStat("DECAYED", "${report.decayedCount}")
                                }
                                Text(
                                    text = report.summary,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = palette.inkSecondary
                                )
                            }
                        }
                    }
                }
            }
        }

        // Pending Inferred DERIVES Review Queue
        if (pendingInferred.isNotEmpty()) {
            item(key = "pending_header") {
                Text(
                    text = "Review Inferred Memories (${pendingInferred.size})",
                    style = MaterialTheme.typography.titleLarge,
                    color = palette.ink
                )
            }
            items(pendingInferred, key = { "inf_${it.id}" }) { candidate ->
                InferredReviewCard(
                    node = candidate,
                    onApprove = { onApproveInferred(candidate.id) },
                    onDecline = { onDeclineInferred(candidate.id) }
                )
            }
        }

        // 2. Ingestion Workbench
        item(key = "ingest_workbench") {
            Surface(
                color = palette.surface,
                shape = RoundedCornerShape(16.dp),
                border = BorderStroke(1.dp, palette.hairline)
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Icon(Icons.Outlined.UploadFile, contentDescription = null, tint = palette.cobalt, modifier = Modifier.size(20.dp))
                        Text(
                            text = "Ingest Text or URL",
                            style = MaterialTheme.typography.titleLarge,
                            color = palette.ink
                        )
                    }

                    OutlinedTextField(
                        value = ingestTitle,
                        onValueChange = { ingestTitle = it },
                        label = { Text("Title (optional)") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth()
                    )

                    OutlinedTextField(
                        value = ingestContent,
                        onValueChange = { ingestContent = it },
                        label = { Text("Paste note, markdown excerpt, transcript, or summary") },
                        minLines = 3,
                        maxLines = 7,
                        modifier = Modifier.fillMaxWidth()
                    )

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        OutlinedTextField(
                            value = ingestUrl,
                            onValueChange = { ingestUrl = it },
                            label = { Text("URL (optional)") },
                            singleLine = true,
                            modifier = Modifier.weight(1f)
                        )
                        OutlinedTextField(
                            value = ingestTags,
                            onValueChange = { ingestTags = it },
                            label = { Text("Tags") },
                            placeholder = { Text("rust, notes") },
                            singleLine = true,
                            modifier = Modifier.weight(1f)
                        )
                    }

                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        listOf(
                            MemoryClass.FACT,
                            MemoryClass.DOCUMENT,
                            MemoryClass.DECISION,
                            MemoryClass.PREFERENCE,
                            MemoryClass.CONCEPT,
                            MemoryClass.PROCEDURE,
                            MemoryClass.EVENT
                        ).forEach { cls ->
                            FilterChip(
                                selected = ingestClass == cls,
                                onClick = {
                                    ingestClass = cls
                                    ingestAsDoc = cls == MemoryClass.DOCUMENT
                                },
                                label = { Text(cls.label, style = MaterialTheme.typography.labelSmall) }
                            )
                        }
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text(
                            text = "Ingest as Document Hub (■)",
                            style = MaterialTheme.typography.bodySmall,
                            color = palette.inkSecondary
                        )
                        Switch(
                            checked = ingestAsDoc,
                            onCheckedChange = {
                                ingestAsDoc = it
                                if (it) ingestClass = MemoryClass.DOCUMENT
                            }
                        )
                    }

                    Button(
                        onClick = {
                            onIngest(
                                ingestContent,
                                ingestTitle.takeIf { it.isNotBlank() },
                                ingestClass,
                                ingestAsDoc,
                                ingestUrl.takeIf { it.isNotBlank() },
                                ingestTags
                            )
                            ingestTitle = ""
                            ingestContent = ""
                            ingestUrl = ""
                            ingestTags = ""
                        },
                        enabled = ingestContent.isNotBlank(),
                        colors = ButtonDefaults.buttonColors(containerColor = palette.cobalt),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text("Ingest into ${state.activeNamespace}")
                    }
                }
            }
        }

        // 3. Sync Server Settings & Lamport Bridge
        item(key = "sync_settings") {
            Surface(
                color = palette.surface,
                shape = RoundedCornerShape(16.dp),
                border = BorderStroke(1.dp, palette.hairline)
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Icon(Icons.Outlined.CloudSync, contentDescription = null, tint = palette.cobalt, modifier = Modifier.size(20.dp))
                            Text(
                                text = "Sync Server Bridge",
                                style = MaterialTheme.typography.titleLarge,
                                color = palette.ink
                            )
                        }
                        Text(
                            text = "CURSOR #${state.syncConfig.lastSyncedCursor}",
                            style = MaterialTheme.typography.labelSmall,
                            color = palette.inkMuted
                        )
                    }

                    Text(
                        text = "Engine: ${state.engineLabel} · Syncs bidirectionally with trove-server via conflict-free Lamport deltas.",
                        style = MaterialTheme.typography.bodySmall,
                        color = palette.inkMuted
                    )

                    // Status pill
                    val (statusText, statusColor) = when (val st = state.syncStatus) {
                        SyncStatus.OfflineReady -> "100% Offline Ready (SQLite WAL)" to palette.ok
                        SyncStatus.Syncing -> "Synchronizing..." to palette.cobalt
                        is SyncStatus.Synced -> "Synced · ${st.message}" to palette.ok
                        is SyncStatus.Error -> "Offline Fallback · ${st.message}" to palette.err
                    }
                    Surface(
                        color = statusColor.copy(alpha = 0.12f),
                        shape = RoundedCornerShape(8.dp)
                    ) {
                        Text(
                            text = statusText,
                            style = MaterialTheme.typography.labelMedium,
                            color = statusColor,
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp)
                        )
                    }

                    OutlinedTextField(
                        value = serverUrl,
                        onValueChange = { serverUrl = it },
                        label = { Text("trove-server URL (Emulator: http://10.0.2.2:7370)") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth()
                    )

                    OutlinedTextField(
                        value = authToken,
                        onValueChange = { authToken = it },
                        label = { Text("Bearer Auth Token (optional)") },
                        visualTransformation = PasswordVisualTransformation(),
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth()
                    )

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text(
                            text = "Auto-sync after capturing memories",
                            style = MaterialTheme.typography.bodySmall,
                            color = palette.inkSecondary
                        )
                        Switch(checked = autoSync, onCheckedChange = { autoSync = it })
                    }

                    HorizontalDivider(color = palette.hairline)

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        OutlinedButton(
                            onClick = {
                                onSaveSyncConfig(serverUrl, authToken, autoSync)
                                onTestConnection()
                            },
                            modifier = Modifier.weight(1f)
                        ) {
                            Icon(Icons.Outlined.NetworkCheck, contentDescription = null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(6.dp))
                            Text("Test")
                        }
                        Button(
                            onClick = {
                                onSaveSyncConfig(serverUrl, authToken, autoSync)
                                onSyncNow()
                            },
                            colors = ButtonDefaults.buttonColors(containerColor = palette.cobalt),
                            modifier = Modifier.weight(1f)
                        ) {
                            Icon(Icons.Outlined.CloudSync, contentDescription = null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(6.dp))
                            Text("Sync Now")
                        }
                    }

                    if (state.syncConfig.lastSyncedAtMs > 0L) {
                        Text(
                            text = "Last synced ${formatRelativeTime(state.syncConfig.lastSyncedAtMs)}",
                            style = MaterialTheme.typography.labelSmall,
                            color = palette.inkMuted
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun DreamStat(label: String, value: String) {
    val palette = TroveTheme.palette
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Text(text = value, style = MaterialTheme.typography.titleMedium, color = palette.dreamingViolet)
        Text(text = label, style = MaterialTheme.typography.labelSmall, color = palette.inkMuted)
    }
}

@Composable
private fun InferredReviewCard(
    node: MemoryNode,
    onApprove: () -> Unit,
    onDecline: () -> Unit
) {
    val palette = TroveTheme.palette
    Surface(
        color = palette.surface,
        shape = RoundedCornerShape(14.dp),
        border = BorderStroke(1.dp, palette.dreamingViolet.copy(alpha = 0.45f))
    ) {
        Column(
            modifier = Modifier.padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Surface(
                    color = palette.dreamingVioletTint,
                    shape = RoundedCornerShape(6.dp)
                ) {
                    Text(
                        text = "DERIVES · INFERRED",
                        style = MaterialTheme.typography.labelSmall,
                        color = palette.dreamingViolet,
                        modifier = Modifier.padding(horizontal = 7.dp, vertical = 3.dp)
                    )
                }
                Text(
                    text = "CONF ${(node.confidence * 100).toInt()}%",
                    style = MaterialTheme.typography.labelSmall,
                    color = palette.inkMuted
                )
            }

            Text(
                text = node.displayTitle(),
                style = MaterialTheme.typography.titleMedium,
                color = palette.ink
            )

            Text(
                text = node.content,
                style = MaterialTheme.typography.bodySmall,
                color = palette.inkSecondary
            )

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Button(
                    onClick = onApprove,
                    colors = ButtonDefaults.buttonColors(containerColor = palette.ok),
                    modifier = Modifier.weight(1f)
                ) {
                    Icon(Icons.Outlined.Check, contentDescription = null, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Approve")
                }
                OutlinedButton(
                    onClick = onDecline,
                    border = BorderStroke(1.dp, palette.err),
                    modifier = Modifier.weight(1f)
                ) {
                    Icon(Icons.Outlined.Close, contentDescription = null, tint = palette.err, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Decline", color = palette.err)
                }
            }
        }
    }
}

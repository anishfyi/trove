package co.velofy.trove.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.AutoAwesome
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import co.velofy.trove.data.MemoryClass
import co.velofy.trove.data.ProfileItem
import co.velofy.trove.data.UserProfile
import co.velofy.trove.ui.theme.TroveTheme
import co.velofy.trove.ui.theme.colorFor
import co.velofy.trove.ui.theme.formatRelativeTime

@Composable
fun ProfileBrainScreen(
    profile: UserProfile,
    onRefreshProfile: () -> Unit,
    onInspectNode: (String) -> Unit,
    onQuickAddToBucket: (bucket: String, content: String, memoryClass: MemoryClass) -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = TroveTheme.palette
    val bucketOrder = listOf("preferences", "decisions", "conventions", "goals")
    var selectedBucket by remember { mutableStateOf("preferences") }
    var addDialogBucket by remember { mutableStateOf<String?>(null) }

    val activeBucketItems = profile.buckets[selectedBucket].orEmpty()

    LazyColumn(
        modifier = modifier
            .fillMaxSize()
            .background(palette.bg),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        // Editorial Masthead
        item(key = "brain_header") {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(
                        text = "Profile Brain",
                        style = MaterialTheme.typography.headlineLarge,
                        color = palette.ink
                    )
                    Text(
                        text = "ALWAYS-ON SYNTHESIS · ${profile.namespace} · UPDATED ${formatRelativeTime(profile.updatedAtMs).uppercase()}",
                        style = MaterialTheme.typography.labelSmall,
                        color = palette.inkMuted
                    )
                }
                IconButton(onClick = onRefreshProfile) {
                    Icon(
                        imageVector = Icons.Outlined.Refresh,
                        contentDescription = "Refresh profile brain",
                        tint = palette.cobalt
                    )
                }
            }
        }

        // Executive Snapshot Card
        if (profile.summary.isNotBlank()) {
            item(key = "brain_summary") {
                Surface(
                    color = palette.cobaltTint,
                    shape = RoundedCornerShape(14.dp),
                    border = BorderStroke(1.dp, palette.cobalt.copy(alpha = 0.28f))
                ) {
                    Column(
                        modifier = Modifier.padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            Icon(
                                imageVector = Icons.Outlined.AutoAwesome,
                                contentDescription = null,
                                tint = palette.cobalt,
                                modifier = Modifier.size(16.dp)
                            )
                            Text(
                                text = "WORKING IDENTITY DIGEST",
                                style = MaterialTheme.typography.labelMedium,
                                color = palette.cobalt
                            )
                        }
                        Text(
                            text = profile.summary,
                            style = MaterialTheme.typography.bodyMedium,
                            color = palette.ink
                        )
                    }
                }
            }
        }

        // Section 1: Static Facts
        item(key = "static_facts_header") {
            SectionTitleRow(
                title = "Static Facts",
                subtitle = "Durable evergreen knowledge & procedures",
                count = profile.staticFacts.size
            )
        }
        if (profile.staticFacts.isEmpty()) {
            item(key = "static_empty") {
                EmptyProfileHint("No static facts synthesized yet in this namespace.")
            }
        } else {
            items(profile.staticFacts, key = { "static_${it.id}" }) { item ->
                ProfileStatementCard(item = item, onClick = { onInspectNode(item.id) })
            }
        }

        // Section 2: Dynamic Context
        item(key = "dynamic_header") {
            HorizontalDivider(color = palette.hairline)
            Spacer(Modifier.height(6.dp))
            SectionTitleRow(
                title = "Dynamic Context",
                subtitle = "Recent events & active 7-day working memory",
                count = profile.dynamicContext.size
            )
        }
        if (profile.dynamicContext.isEmpty()) {
            item(key = "dynamic_empty") {
                EmptyProfileHint("No recent dynamic context events in the last 7 days.")
            }
        } else {
            items(profile.dynamicContext, key = { "dyn_${it.id}" }) { item ->
                ProfileStatementCard(item = item, onClick = { onInspectNode(item.id) })
            }
        }

        // Section 3: Topical Buckets (preferences, decisions, conventions, goals)
        item(key = "buckets_header") {
            HorizontalDivider(color = palette.hairline)
            Spacer(Modifier.height(6.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                SectionTitleRow(
                    title = "Topical Buckets",
                    subtitle = "Structured retrieval slices for agent recall",
                    count = activeBucketItems.size
                )
                Surface(
                    color = palette.surface,
                    shape = RoundedCornerShape(10.dp),
                    border = BorderStroke(1.dp, palette.hairline),
                    modifier = Modifier.clickable { addDialogBucket = selectedBucket }
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        Icon(
                            imageVector = Icons.Outlined.Add,
                            contentDescription = "Add to bucket",
                            tint = palette.cobalt,
                            modifier = Modifier.size(14.dp)
                        )
                        Text(
                            text = "Add",
                            style = MaterialTheme.typography.labelMedium,
                            color = palette.cobalt
                        )
                    }
                }
            }
        }

        item(key = "bucket_tabs") {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                bucketOrder.forEach { bucket ->
                    val selected = bucket == selectedBucket
                    val count = profile.buckets[bucket]?.size ?: 0
                    Surface(
                        color = if (selected) palette.ink else palette.surface,
                        shape = RoundedCornerShape(10.dp),
                        border = BorderStroke(1.dp, if (selected) palette.ink else palette.hairline),
                        modifier = Modifier
                            .weight(1f)
                            .clickable { selectedBucket = bucket }
                    ) {
                        Column(
                            modifier = Modifier.padding(vertical = 8.dp, horizontal = 4.dp),
                            horizontalAlignment = Alignment.CenterHorizontally
                        ) {
                            Text(
                                text = bucket.replaceFirstChar { it.uppercase() },
                                style = MaterialTheme.typography.labelSmall,
                                color = if (selected) palette.bg else palette.inkSecondary,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                            Text(
                                text = "$count",
                                style = MaterialTheme.typography.labelMedium,
                                color = if (selected) palette.bg else palette.cobalt
                            )
                        }
                    }
                }
            }
        }

        if (activeBucketItems.isEmpty()) {
            item(key = "bucket_empty") {
                EmptyProfileHint("No items in $selectedBucket yet. Tap + Add to seed this bucket.")
            }
        } else {
            items(activeBucketItems, key = { "b_${selectedBucket}_${it.id}" }) { item ->
                ProfileStatementCard(item = item, onClick = { onInspectNode(item.id) })
            }
        }
    }

    addDialogBucket?.let { bucket ->
        QuickBucketAddDialog(
            bucket = bucket,
            onDismiss = { addDialogBucket = null },
            onSave = { content ->
                val cls = when (bucket) {
                    "preferences" -> MemoryClass.PREFERENCE
                    "decisions" -> MemoryClass.DECISION
                    "conventions" -> MemoryClass.PROCEDURE
                    else -> MemoryClass.FACT
                }
                onQuickAddToBucket(bucket, content, cls)
                addDialogBucket = null
            }
        )
    }
}

@Composable
private fun SectionTitleRow(title: String, subtitle: String, count: Int) {
    val palette = TroveTheme.palette
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Text(text = title, style = MaterialTheme.typography.titleLarge, color = palette.ink)
            Surface(
                color = palette.surface,
                shape = RoundedCornerShape(8.dp),
                border = BorderStroke(1.dp, palette.hairline)
            ) {
                Text(
                    text = "$count",
                    style = MaterialTheme.typography.labelSmall,
                    color = palette.inkMuted,
                    modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp)
                )
            }
        }
        Text(text = subtitle, style = MaterialTheme.typography.bodySmall, color = palette.inkMuted)
    }
}

@Composable
private fun ProfileStatementCard(
    item: ProfileItem,
    onClick: () -> Unit
) {
    val palette = TroveTheme.palette
    val accent = palette.colorFor(item.memoryClass)
    val confPct = (item.confidence * 100).toInt()
    val retPct = (item.retention * 100).toInt()

    Surface(
        color = palette.surface,
        shape = RoundedCornerShape(12.dp),
        border = BorderStroke(1.dp, palette.hairline),
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
    ) {
        Column(
            modifier = Modifier.padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            Text(
                text = item.statement,
                style = MaterialTheme.typography.bodyMedium,
                color = palette.ink
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        text = item.memoryClass.label.uppercase(),
                        style = MaterialTheme.typography.labelSmall,
                        color = accent
                    )
                    Text(
                        text = "CONF $confPct%",
                        style = MaterialTheme.typography.labelSmall,
                        color = palette.inkMuted
                    )
                    Text(
                        text = "RET $retPct%",
                        style = MaterialTheme.typography.labelSmall,
                        color = if (retPct >= 65) palette.ok else palette.amber
                    )
                }
                Text(
                    text = formatRelativeTime(item.updatedAtMs),
                    style = MaterialTheme.typography.labelSmall,
                    color = palette.inkMuted
                )
            }
        }
    }
}

@Composable
private fun EmptyProfileHint(text: String) {
    val palette = TroveTheme.palette
    Surface(
        color = palette.surface,
        shape = RoundedCornerShape(12.dp),
        border = BorderStroke(1.dp, palette.hairline),
        modifier = Modifier.fillMaxWidth()
    ) {
        Text(
            text = text,
            style = MaterialTheme.typography.bodySmall,
            color = palette.inkMuted,
            modifier = Modifier.padding(14.dp)
        )
    }
}

@Composable
private fun QuickBucketAddDialog(
    bucket: String,
    onDismiss: () -> Unit,
    onSave: (String) -> Unit
) {
    val palette = TroveTheme.palette
    var text by remember { mutableStateOf("") }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = palette.bg,
        title = {
            Text(
                text = "Add to ${bucket.replaceFirstChar { it.uppercase() }}",
                style = MaterialTheme.typography.headlineMedium,
                color = palette.ink
            )
        },
        text = {
            OutlinedTextField(
                value = text,
                onValueChange = { text = it },
                label = { Text("Statement") },
                minLines = 2,
                maxLines = 5,
                modifier = Modifier.fillMaxWidth()
            )
        },
        confirmButton = {
            Button(
                onClick = { onSave(text) },
                enabled = text.isNotBlank(),
                colors = ButtonDefaults.buttonColors(containerColor = palette.cobalt)
            ) {
                Text("Save")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Cancel", color = palette.inkMuted)
            }
        }
    )
}

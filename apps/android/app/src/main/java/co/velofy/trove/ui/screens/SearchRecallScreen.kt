package co.velofy.trove.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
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
import androidx.compose.material.icons.outlined.Clear
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import co.velofy.trove.data.HybridSearchHit
import co.velofy.trove.data.SearchMode
import co.velofy.trove.ui.theme.TroveTheme
import co.velofy.trove.ui.theme.colorFor
import co.velofy.trove.viewmodel.TroveUiState
import java.util.Locale

@Composable
fun SearchRecallScreen(
    state: TroveUiState,
    onQueryChange: (String) -> Unit,
    onModeChange: (SearchMode) -> Unit,
    onBudgetChange: (Int) -> Unit,
    onInspectNode: (String) -> Unit,
    onCopiedContext: (String) -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = TroveTheme.palette
    val clipboard = LocalClipboardManager.current
    var expandPackPreview by remember { mutableStateOf(false) }

    LazyColumn(
        modifier = modifier
            .fillMaxSize()
            .background(palette.bg),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        // Editorial Header
        item(key = "header") {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(
                    text = "Hybrid Search & Recall",
                    style = MaterialTheme.typography.headlineLarge,
                    color = palette.ink
                )
                Text(
                    text = "4-signal Reciprocal Rank Fusion · BM25 + Trigram Vector + Graph + Ebbinghaus Decay",
                    style = MaterialTheme.typography.labelSmall,
                    color = palette.inkMuted
                )
            }
        }

        // Search Input + Mode Switcher
        item(key = "search_controls") {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(
                    value = state.searchQuery,
                    onValueChange = onQueryChange,
                    placeholder = { Text("Search architecture, preferences, decisions...") },
                    leadingIcon = {
                        Icon(Icons.Outlined.Search, contentDescription = null, tint = palette.inkMuted)
                    },
                    trailingIcon = {
                        if (state.searchQuery.isNotEmpty()) {
                            IconButton(onClick = { onQueryChange("") }) {
                                Icon(Icons.Outlined.Clear, contentDescription = "Clear", tint = palette.inkMuted)
                            }
                        }
                    },
                    singleLine = true,
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth()
                )

                // Mode Segmented Switcher
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(palette.surface)
                        .padding(4.dp),
                    horizontalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    SearchMode.entries.forEach { mode ->
                        val selected = state.searchMode == mode
                        Surface(
                            color = if (selected) palette.bg else Color.Transparent,
                            shape = RoundedCornerShape(8.dp),
                            border = if (selected) BorderStroke(1.dp, palette.hairline) else null,
                            modifier = Modifier
                                .weight(1f)
                                .clickable { onModeChange(mode) }
                        ) {
                            Box(
                                modifier = Modifier.padding(vertical = 8.dp),
                                contentAlignment = Alignment.Center
                            ) {
                                Text(
                                    text = mode.label,
                                    style = MaterialTheme.typography.labelMedium,
                                    color = if (selected) palette.cobalt else palette.inkMuted
                                )
                            }
                        }
                    }
                }
            }
        }

        // Budgeted Recall Context Pack Workbench
        item(key = "recall_workbench") {
            Surface(
                color = palette.surface,
                shape = RoundedCornerShape(14.dp),
                border = BorderStroke(1.dp, palette.hairline)
            ) {
                Column(
                    modifier = Modifier.padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column {
                            Text(
                                text = "Budgeted Context Pack",
                                style = MaterialTheme.typography.titleMedium,
                                color = palette.ink
                            )
                            Text(
                                text = "${state.recallPack.usedChars} / ${state.recallCharBudget} chars (~${state.recallPack.estimatedTokens} tokens)",
                                style = MaterialTheme.typography.labelSmall,
                                color = palette.cobalt
                            )
                        }
                        Button(
                            onClick = {
                                val text = state.recallPack.formattedContext
                                clipboard.setText(AnnotatedString(text))
                                onCopiedContext("Copied ${text.length}-char recall pack to clipboard")
                            },
                            enabled = state.recallPack.formattedContext.isNotBlank(),
                            colors = ButtonDefaults.buttonColors(containerColor = palette.cobalt),
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp)
                        ) {
                            Icon(
                                imageVector = Icons.Outlined.ContentCopy,
                                contentDescription = null,
                                modifier = Modifier.size(15.dp)
                            )
                            Spacer(Modifier.width(6.dp))
                            Text("Copy Pack", style = MaterialTheme.typography.labelMedium)
                        }
                    }

                    Slider(
                        value = state.recallCharBudget.toFloat(),
                        onValueChange = { onBudgetChange((it / 200f).toInt() * 200) },
                        valueRange = 400f..8000f,
                        colors = SliderDefaults.colors(
                            thumbColor = palette.cobalt,
                            activeTrackColor = palette.cobalt,
                            inactiveTrackColor = palette.hairline
                        )
                    )

                    Surface(
                        color = palette.bg,
                        shape = RoundedCornerShape(10.dp),
                        border = BorderStroke(1.dp, palette.hairline),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { expandPackPreview = !expandPackPreview }
                    ) {
                        Column(modifier = Modifier.padding(12.dp)) {
                            Text(
                                text = state.recallPack.formattedContext.ifBlank { "No memories packed yet." },
                                style = MaterialTheme.typography.labelSmall,
                                color = palette.inkSecondary,
                                maxLines = if (expandPackPreview) 30 else 6,
                                overflow = TextOverflow.Ellipsis
                            )
                            Spacer(Modifier.height(4.dp))
                            Text(
                                text = if (expandPackPreview) "Tap to collapse preview" else "Tap to expand full context pack",
                                style = MaterialTheme.typography.labelSmall,
                                color = palette.cobalt
                            )
                        }
                    }
                }
            }
        }

        // Results Section Header
        item(key = "results_header") {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = "Ranked Hits (${state.searchResults.size})",
                    style = MaterialTheme.typography.titleLarge,
                    color = palette.ink
                )
                Text(
                    text = "${state.searchTookMs}ms · ${state.searchMode.wireName}",
                    style = MaterialTheme.typography.labelSmall,
                    color = palette.inkMuted
                )
            }
        }

        // Ranked Hybrid Search Hit Cards with RRF 4-Signal Micro-Bars
        items(
            items = state.searchResults,
            key = { it.memory.id }
        ) { hit ->
            HybridSearchHitCard(
                hit = hit,
                onClick = { onInspectNode(hit.memory.id) }
            )
        }
    }
}

@Composable
private fun HybridSearchHitCard(
    hit: HybridSearchHit,
    onClick: () -> Unit
) {
    val palette = TroveTheme.palette
    val classColor = palette.colorFor(hit.memory.memoryClass)

    Surface(
        color = palette.surface,
        shape = RoundedCornerShape(14.dp),
        border = BorderStroke(1.dp, palette.hairline),
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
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
                Row(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Surface(
                        color = palette.cobaltTint,
                        shape = RoundedCornerShape(6.dp)
                    ) {
                        Text(
                            text = "#${hit.rank}",
                            style = MaterialTheme.typography.labelMedium,
                            color = palette.cobalt,
                            modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp)
                        )
                    }
                    Text(
                        text = hit.memory.memoryClass.label.uppercase(),
                        style = MaterialTheme.typography.labelSmall,
                        color = classColor
                    )
                    Text(
                        text = "· ${hit.matchType}",
                        style = MaterialTheme.typography.labelSmall,
                        color = palette.inkMuted
                    )
                }

                Text(
                    text = "RRF ${"%.3f".format(Locale.US, hit.breakdown.rrfCombined)}",
                    style = MaterialTheme.typography.labelMedium,
                    color = palette.ink
                )
            }

            Text(
                text = hit.memory.displayTitle(),
                style = MaterialTheme.typography.titleMedium,
                color = palette.ink,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis
            )

            Text(
                text = hit.snippet,
                style = MaterialTheme.typography.bodySmall,
                color = palette.inkSecondary,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis
            )

            HorizontalDivider(color = palette.hairline)

            // 4-Signal RRF Score Decomposition Micro-Bars
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                SignalMicroBar(
                    label = "BM25",
                    value = hit.breakdown.bm25.toFloat(),
                    color = palette.cobalt,
                    modifier = Modifier.weight(1f)
                )
                SignalMicroBar(
                    label = "VEC",
                    value = hit.breakdown.vector.toFloat(),
                    color = palette.dreamingViolet,
                    modifier = Modifier.weight(1f)
                )
                SignalMicroBar(
                    label = "GRAPH",
                    value = hit.breakdown.graph.toFloat(),
                    color = palette.ok,
                    modifier = Modifier.weight(1f)
                )
                SignalMicroBar(
                    label = "REC",
                    value = hit.breakdown.recency.toFloat(),
                    color = palette.amber,
                    modifier = Modifier.weight(1f)
                )
            }
        }
    }
}

@Composable
private fun SignalMicroBar(
    label: String,
    value: Float,
    color: Color,
    modifier: Modifier = Modifier
) {
    val palette = TroveTheme.palette
    val clamped = value.coerceIn(0f, 1f)
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Text(text = label, style = MaterialTheme.typography.labelSmall, color = palette.inkMuted)
            Text(
                text = "${(clamped * 100).toInt()}",
                style = MaterialTheme.typography.labelSmall,
                color = palette.ink
            )
        }
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(4.dp)
                .clip(RoundedCornerShape(2.dp))
                .background(palette.hairline)
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth(clamped)
                    .fillMaxHeight()
                    .clip(RoundedCornerShape(2.dp))
                    .background(color)
            )
        }
    }
}

package co.velofy.trove.ui.graph

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.CenterFocusStrong
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.DeleteOutline
import androidx.compose.material.icons.outlined.GridOn
import androidx.compose.material.icons.outlined.Remove
import androidx.compose.material.icons.outlined.SwapHoriz
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import co.velofy.trove.data.EdgeKind
import co.velofy.trove.data.GraphView
import co.velofy.trove.data.MemoryClass
import co.velofy.trove.data.MemoryEdge
import co.velofy.trove.data.MemoryNode
import co.velofy.trove.ui.theme.TroveTheme
import co.velofy.trove.ui.theme.colorFor
import co.velofy.trove.ui.theme.formatRelativeTime
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

private const val DOC_HALF_W = 50f
private const val DOC_HALF_H = 30f
private const val HEX_RADIUS = 33f

@Composable
fun MemoryGraphScreen(
    graphView: GraphView,
    selectedNodeId: String?,
    consoleMode: Boolean,
    visibleEdgeKinds: Set<EdgeKind>,
    onSelectNode: (String?) -> Unit,
    onToggleConsoleMode: () -> Unit,
    onToggleEdgeKind: (EdgeKind) -> Unit,
    onSupersedeNode: (oldId: String, newContent: String, newTitle: String?) -> Unit,
    onApproveInferred: (String) -> Unit,
    onDeclineInferred: (String) -> Unit,
    onDeleteNode: (String) -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = TroveTheme.palette
    val textMeasurer = rememberTextMeasurer()

    var zoom by remember { mutableFloatStateOf(0.85f) }
    var pan by remember { mutableStateOf(Offset.Zero) }
    var viewportSize by remember { mutableStateOf(IntSize.Zero) }
    var showSupersedeDialogFor by remember { mutableStateOf<MemoryNode?>(null) }

    val selectedNode = remember(graphView.nodes, selectedNodeId) {
        selectedNodeId?.let { id -> graphView.nodes.firstOrNull { it.id == id } }
    }

    val filteredEdges = remember(graphView.edges, visibleEdgeKinds) {
        graphView.edges.filter { it.kind in visibleEdgeKinds }
    }

    val connectedNodeIds = remember(selectedNodeId, filteredEdges) {
        if (selectedNodeId == null) emptySet()
        else buildSet {
            add(selectedNodeId)
            filteredEdges.forEach { edge ->
                if (edge.sourceId == selectedNodeId) add(edge.targetId)
                if (edge.targetId == selectedNodeId) add(edge.sourceId)
            }
        }
    }

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(palette.bg)
    ) {
        // Interactive Memory Graph Canvas
        Canvas(
            modifier = Modifier
                .fillMaxSize()
                .onSizeChanged { viewportSize = it }
                .pointerInput(graphView.nodes, graphView.positions) {
                    detectTransformGestures { centroid, gesturePan, gestureZoom, _ ->
                        val oldZoom = zoom
                        val newZoom = (oldZoom * gestureZoom).coerceIn(0.35f, 3.0f)
                        val center = Offset(viewportSize.width / 2f, viewportSize.height / 2f)
                        val focal = centroid - center
                        val zoomFactor = newZoom / oldZoom
                        pan = (pan - focal) * zoomFactor + focal + gesturePan
                        zoom = newZoom
                    }
                }
                .pointerInput(graphView.nodes, graphView.positions, zoom, pan, viewportSize) {
                    detectTapGestures(
                        onDoubleTap = {
                            zoom = 0.85f
                            pan = Offset.Zero
                        },
                        onTap = { tapOffset ->
                            val center = Offset(viewportSize.width / 2f, viewportSize.height / 2f)
                            val worldTap = (tapOffset - center - pan) / zoom

                            val hit = graphView.nodes.asReversed().firstOrNull { node ->
                                val pos = graphView.positions[node.id] ?: return@firstOrNull false
                                val dx = worldTap.x - pos.x
                                val dy = worldTap.y - pos.y
                                if (node.isDocument || node.memoryClass == MemoryClass.DOCUMENT) {
                                    abs(dx) <= DOC_HALF_W + 12f && abs(dy) <= DOC_HALF_H + 12f
                                } else {
                                    hypot(dx, dy) <= HEX_RADIUS + 14f
                                }
                            }
                            onSelectNode(hit?.id)
                        }
                    )
                }
        ) {
            val center = Offset(size.width / 2f, size.height / 2f)

            fun worldToScreen(wx: Float, wy: Float): Offset =
                Offset(center.x + pan.x + wx * zoom, center.y + pan.y + wy * zoom)

            // 1. Console dot-grid background
            if (consoleMode) {
                drawConsoleDotGrid(
                    pan = pan,
                    zoom = zoom,
                    center = center,
                    dotColor = palette.dotGrid
                )
            }

            // 2. Cubic Bezier edges styled by EdgeKind
            val dashEffect = PathEffect.dashPathEffect(floatArrayOf(14f * zoom.coerceAtLeast(0.7f), 9f * zoom.coerceAtLeast(0.7f)), 0f)
            for (edge in filteredEdges) {
                val p1 = graphView.positions[edge.sourceId] ?: continue
                val p2 = graphView.positions[edge.targetId] ?: continue
                val start = worldToScreen(p1.x, p1.y)
                val end = worldToScreen(p2.x, p2.y)

                val isHighlighted = selectedNodeId == null ||
                    edge.sourceId == selectedNodeId ||
                    edge.targetId == selectedNodeId
                val baseColor = palette.colorFor(edge.kind)
                val edgeColor = baseColor.copy(alpha = if (isHighlighted) 0.88f else 0.16f)
                val strokeWidth = (if (isHighlighted) 2.2f else 1.2f) * zoom.coerceIn(0.65f, 1.5f)
                val isDashed = edge.kind == EdgeKind.DERIVES || edge.kind == EdgeKind.CONTRADICTS

                drawBezierEdge(
                    start = start,
                    end = end,
                    color = edgeColor,
                    strokeWidth = strokeWidth,
                    pathEffect = if (isDashed) dashEffect else null,
                    zoom = zoom
                )

                // Midpoint edge kind micro-tag when zoomed in or selected
                if ((zoom >= 0.95f || (selectedNodeId != null && isHighlighted))) {
                    val mid = Offset((start.x + end.x) / 2f, (start.y + end.y) / 2f)
                    val dx = end.x - start.x
                    val dy = end.y - start.y
                    val len = max(1f, hypot(dx, dy))
                    val curveOffset = min(38f * zoom, len * 0.14f)
                    val labelPos = Offset(
                        mid.x - (dy / len) * curveOffset * 0.72f,
                        mid.y + (dx / len) * curveOffset * 0.72f
                    )
                    val layout = textMeasurer.measure(
                        text = edge.kind.label,
                        style = TextStyle(
                            fontFamily = FontFamily.Monospace,
                            fontSize = (9.5f * zoom.coerceIn(0.85f, 1.15f)).sp,
                            fontWeight = FontWeight.Medium,
                            color = edgeColor
                        )
                    )
                    val pillPadX = 6f
                    val pillPadY = 2.5f
                    drawRoundRect(
                        color = palette.bg.copy(alpha = 0.88f),
                        topLeft = Offset(
                            labelPos.x - layout.size.width / 2f - pillPadX,
                            labelPos.y - layout.size.height / 2f - pillPadY
                        ),
                        size = Size(layout.size.width + pillPadX * 2f, layout.size.height + pillPadY * 2f),
                        cornerRadius = CornerRadius(6f, 6f)
                    )
                    drawText(
                        textLayoutResult = layout,
                        topLeft = Offset(
                            labelPos.x - layout.size.width / 2f,
                            labelPos.y - layout.size.height / 2f
                        )
                    )
                }
            }

            // 3. Nodes: Document = Rounded Rectangle, Memory = Hexagon
            val nowMs = System.currentTimeMillis()
            for (node in graphView.nodes) {
                val pos = graphView.positions[node.id] ?: continue
                val screenPos = worldToScreen(pos.x, pos.y)
                val isSelected = node.id == selectedNodeId
                val isDimmed = selectedNodeId != null && node.id !in connectedNodeIds
                val alpha = when {
                    isDimmed -> 0.25f
                    node.isSuperseded -> 0.58f
                    else -> 1.0f
                }

                val accent = palette.colorFor(node.memoryClass)
                val fillColor = when {
                    isSelected -> if (node.isDocument) palette.cobaltTint else palette.surfaceElevated
                    node.isInferred && !node.approved -> palette.dreamingVioletTint
                    else -> palette.surface
                }.copy(alpha = alpha)

                val borderColor = when {
                    isSelected -> palette.cobalt
                    node.isInferred && !node.approved -> palette.dreamingViolet
                    node.isSuperseded -> palette.inkMuted
                    else -> accent.copy(alpha = 0.72f)
                }.copy(alpha = alpha)

                val isDoc = node.isDocument || node.memoryClass == MemoryClass.DOCUMENT
                if (isDoc) {
                    drawDocumentNode(
                        center = screenPos,
                        zoom = zoom,
                        fillColor = fillColor,
                        borderColor = borderColor,
                        accentColor = palette.cobalt.copy(alpha = alpha),
                        isSelected = isSelected
                    )
                } else {
                    val retention = node.retentionAt(nowMs).toFloat()
                    drawMemoryHexNode(
                        center = screenPos,
                        zoom = zoom,
                        fillColor = fillColor,
                        borderColor = borderColor,
                        accentColor = accent.copy(alpha = alpha),
                        retention = retention,
                        isSelected = isSelected,
                        isDashed = node.isInferred && !node.approved
                    )
                }

                // Node title label beneath shape
                val shortLabel = node.displayTitle().let {
                    if (it.length <= 22) it else it.take(20).trimEnd() + "…"
                }
                val labelStyle = TextStyle(
                    fontFamily = if (isDoc) FontFamily.Serif else FontFamily.SansSerif,
                    fontSize = (10.5f * zoom.coerceIn(0.8f, 1.2f)).sp,
                    fontWeight = if (isSelected || isDoc) FontWeight.SemiBold else FontWeight.Medium,
                    color = palette.ink.copy(alpha = alpha)
                )
                val measured = textMeasurer.measure(
                    text = shortLabel,
                    style = labelStyle,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                val verticalOffset = (if (isDoc) DOC_HALF_H + 10f else HEX_RADIUS + 10f) * zoom
                val labelTopLeft = Offset(
                    screenPos.x - measured.size.width / 2f,
                    screenPos.y + verticalOffset
                )
                // Soft backdrop pill for crisp readability over dot grid & edges
                drawRoundRect(
                    color = palette.bg.copy(alpha = 0.84f * alpha),
                    topLeft = Offset(labelTopLeft.x - 5f, labelTopLeft.y - 2f),
                    size = Size(measured.size.width + 10f, measured.size.height + 4f),
                    cornerRadius = CornerRadius(6f, 6f)
                )
                drawText(textLayoutResult = measured, topLeft = labelTopLeft)
            }
        }

        // Top Floating Editorial Bar & Edge Kind Legend
        Column(
            modifier = Modifier
                .align(Alignment.TopCenter)
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 12.dp)
        ) {
            Surface(
                color = palette.bg.copy(alpha = 0.94f),
                shape = RoundedCornerShape(14.dp),
                border = BorderStroke(1.dp, palette.hairline),
                shadowElevation = 2.dp
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 14.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Column {
                        Text(
                            text = "Memory Graph",
                            style = MaterialTheme.typography.titleLarge,
                            color = palette.ink
                        )
                        Text(
                            text = "${graphView.nodes.size} nodes · ${filteredEdges.size} edges · ${graphView.namespace}",
                            style = MaterialTheme.typography.labelMedium,
                            color = palette.inkMuted
                        )
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        IconButton(
                            onClick = onToggleConsoleMode,
                            modifier = Modifier
                                .size(36.dp)
                                .clip(RoundedCornerShape(8.dp))
                                .background(if (consoleMode) palette.cobaltTint else Color.Transparent)
                        ) {
                            Icon(
                                imageVector = Icons.Outlined.GridOn,
                                contentDescription = "Toggle console dot grid",
                                tint = if (consoleMode) palette.cobalt else palette.inkMuted,
                                modifier = Modifier.size(18.dp)
                            )
                        }
                        IconButton(
                            onClick = {
                                zoom = 0.85f
                                pan = Offset.Zero
                            },
                            modifier = Modifier.size(36.dp)
                        ) {
                            Icon(
                                imageVector = Icons.Outlined.CenterFocusStrong,
                                contentDescription = "Reset viewport",
                                tint = palette.inkSecondary,
                                modifier = Modifier.size(18.dp)
                            )
                        }
                    }
                }
            }

            Spacer(Modifier.height(8.dp))

            // Interactive Edge Kind Legend + Shape Key
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                ShapeLegendChip(label = "■ Doc", color = palette.ink)
                ShapeLegendChip(label = "⬡ Memory", color = palette.cobalt)
                EdgeKind.entries.forEach { kind ->
                    val active = kind in visibleEdgeKinds
                    val kindColor = palette.colorFor(kind)
                    val dashed = kind == EdgeKind.DERIVES || kind == EdgeKind.CONTRADICTS
                    Surface(
                        color = if (active) palette.bg.copy(alpha = 0.94f) else palette.surface.copy(alpha = 0.7f),
                        shape = RoundedCornerShape(20.dp),
                        border = BorderStroke(
                            1.dp,
                            if (active) kindColor.copy(alpha = 0.55f) else palette.hairline
                        ),
                        modifier = Modifier.clickable { onToggleEdgeKind(kind) }
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp)
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(if (active) kindColor else palette.inkMuted.copy(alpha = 0.4f))
                            )
                            Text(
                                text = if (dashed) "${kind.label} ┄" else kind.label,
                                style = MaterialTheme.typography.labelSmall,
                                color = if (active) palette.ink else palette.inkMuted
                            )
                        }
                    }
                }
            }
        }

        // Bottom-Right Zoom Controls
        Surface(
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(16.dp),
            color = palette.bg.copy(alpha = 0.94f),
            shape = RoundedCornerShape(12.dp),
            border = BorderStroke(1.dp, palette.hairline),
            shadowElevation = 2.dp
        ) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                IconButton(
                    onClick = { zoom = (zoom * 1.22f).coerceIn(0.35f, 3.0f) },
                    modifier = Modifier.size(38.dp)
                ) {
                    Icon(Icons.Outlined.Add, contentDescription = "Zoom in", tint = palette.ink, modifier = Modifier.size(18.dp))
                }
                HorizontalDivider(modifier = Modifier.width(24.dp), color = palette.hairline)
                Text(
                    text = "${(zoom * 100).toInt()}%",
                    style = MaterialTheme.typography.labelSmall,
                    color = palette.inkMuted,
                    modifier = Modifier.padding(vertical = 3.dp)
                )
                HorizontalDivider(modifier = Modifier.width(24.dp), color = palette.hairline)
                IconButton(
                    onClick = { zoom = (zoom / 1.22f).coerceIn(0.35f, 3.0f) },
                    modifier = Modifier.size(38.dp)
                ) {
                    Icon(Icons.Outlined.Remove, contentDescription = "Zoom out", tint = palette.ink, modifier = Modifier.size(18.dp))
                }
            }
        }

        // Node Detail Bottom Sheet
        if (selectedNode != null) {
            val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = false)
            val nodeEdges = remember(selectedNode.id, graphView.edges) {
                graphView.edges.filter { it.sourceId == selectedNode.id || it.targetId == selectedNode.id }
            }
            val nodesById = remember(graphView.nodes) { graphView.nodes.associateBy { it.id } }

            ModalBottomSheet(
                onDismissRequest = { onSelectNode(null) },
                sheetState = sheetState,
                containerColor = palette.bg,
                contentColor = palette.ink
            ) {
                NodeDetailSheetContent(
                    node = selectedNode,
                    edges = nodeEdges,
                    nodesById = nodesById,
                    onJumpToNode = { targetId -> onSelectNode(targetId) },
                    onSupersedeClick = { showSupersedeDialogFor = selectedNode },
                    onApproveInferred = { onApproveInferred(selectedNode.id) },
                    onDeclineInferred = {
                        onDeclineInferred(selectedNode.id)
                        onSelectNode(null)
                    },
                    onDelete = {
                        onDeleteNode(selectedNode.id)
                        onSelectNode(null)
                    }
                )
            }
        }

        // Supersede Dialog
        showSupersedeDialogFor?.let { targetNode ->
            SupersedeMemoryDialog(
                targetNode = targetNode,
                onDismiss = { showSupersedeDialogFor = null },
                onConfirm = { newTitle, newContent ->
                    onSupersedeNode(targetNode.id, newContent, newTitle)
                    showSupersedeDialogFor = null
                }
            )
        }
    }
}

@Composable
private fun ShapeLegendChip(label: String, color: Color) {
    val palette = TroveTheme.palette
    Surface(
        color = palette.bg.copy(alpha = 0.94f),
        shape = RoundedCornerShape(20.dp),
        border = BorderStroke(1.dp, palette.hairline)
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall,
            color = color,
            modifier = Modifier.padding(horizontal = 9.dp, vertical = 5.dp)
        )
    }
}

@Composable
private fun NodeDetailSheetContent(
    node: MemoryNode,
    edges: List<MemoryEdge>,
    nodesById: Map<String, MemoryNode>,
    onJumpToNode: (String) -> Unit,
    onSupersedeClick: () -> Unit,
    onApproveInferred: () -> Unit,
    onDeclineInferred: () -> Unit,
    onDelete: () -> Unit
) {
    val palette = TroveTheme.palette
    val retentionPct = (node.retentionAt() * 100).toInt()
    val confidencePct = (node.confidence * 100).toInt()

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp)
            .padding(bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        // Badges row
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            val classColor = palette.colorFor(node.memoryClass)
            Surface(
                color = classColor.copy(alpha = 0.12f),
                shape = RoundedCornerShape(6.dp)
            ) {
                Text(
                    text = if (node.isDocument) "■ DOCUMENT" else "⬡ ${node.memoryClass.label.uppercase()}",
                    style = MaterialTheme.typography.labelMedium,
                    color = classColor,
                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                )
            }
            if (node.isSuperseded) {
                Surface(color = palette.errTint, shape = RoundedCornerShape(6.dp)) {
                    Text(
                        text = "SUPERSEDED",
                        style = MaterialTheme.typography.labelMedium,
                        color = palette.err,
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                    )
                }
            }
            if (node.isInferred && !node.approved) {
                Surface(color = palette.dreamingVioletTint, shape = RoundedCornerShape(6.dp)) {
                    Text(
                        text = "PENDING DREAM",
                        style = MaterialTheme.typography.labelMedium,
                        color = palette.dreamingViolet,
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                    )
                }
            }
        }

        Text(
            text = node.displayTitle(),
            style = MaterialTheme.typography.headlineMedium,
            color = palette.ink
        )

        Text(
            text = node.content,
            style = MaterialTheme.typography.bodyLarge,
            color = palette.inkSecondary
        )

        if (!node.sourceUrl.isNullOrBlank()) {
            Text(
                text = node.sourceUrl,
                style = MaterialTheme.typography.labelMedium,
                color = palette.cobalt
            )
        }

        // Telemetry strip
        Surface(
            color = palette.surface,
            shape = RoundedCornerShape(10.dp),
            border = BorderStroke(1.dp, palette.hairline)
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 10.dp),
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                MetricCol("CONFIDENCE", "$confidencePct%")
                MetricCol("RETENTION", "$retentionPct%")
                MetricCol("ACCESSES", "${node.accessCount}x")
                MetricCol("UPDATED", formatRelativeTime(node.updatedAtMs))
            }
        }

        if (node.tags.isNotEmpty()) {
            Row(
                modifier = Modifier.horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                node.tags.forEach { tag ->
                    Surface(
                        color = palette.surface,
                        shape = RoundedCornerShape(20.dp),
                        border = BorderStroke(1.dp, palette.hairline)
                    ) {
                        Text(
                            text = "#$tag",
                            style = MaterialTheme.typography.labelSmall,
                            color = palette.inkMuted,
                            modifier = Modifier.padding(horizontal = 9.dp, vertical = 4.dp)
                        )
                    }
                }
            }
        }

        // Action Buttons
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            if (node.isInferred && !node.approved) {
                Button(
                    onClick = onApproveInferred,
                    colors = ButtonDefaults.buttonColors(containerColor = palette.ok),
                    modifier = Modifier.weight(1f)
                ) {
                    Icon(Icons.Outlined.Check, contentDescription = null, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Approve")
                }
                OutlinedButton(
                    onClick = onDeclineInferred,
                    border = BorderStroke(1.dp, palette.err),
                    modifier = Modifier.weight(1f)
                ) {
                    Icon(Icons.Outlined.Close, contentDescription = null, tint = palette.err, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Decline", color = palette.err)
                }
            } else {
                Button(
                    onClick = onSupersedeClick,
                    colors = ButtonDefaults.buttonColors(containerColor = palette.cobalt),
                    modifier = Modifier.weight(1f)
                ) {
                    Icon(Icons.Outlined.SwapHoriz, contentDescription = null, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Supersede")
                }
                OutlinedButton(
                    onClick = onDelete,
                    border = BorderStroke(1.dp, palette.hairline)
                ) {
                    Icon(Icons.Outlined.DeleteOutline, contentDescription = "Delete", tint = palette.err, modifier = Modifier.size(18.dp))
                }
            }
        }

        // Lineage section
        if (edges.isNotEmpty()) {
            HorizontalDivider(color = palette.hairline)
            Text(
                text = "Lineage & Connections (${edges.size})",
                style = MaterialTheme.typography.titleMedium,
                color = palette.ink
            )
            edges.forEach { edge ->
                val isOutgoing = edge.sourceId == node.id
                val otherId = if (isOutgoing) edge.targetId else edge.sourceId
                val other = nodesById[otherId]
                val edgeColor = palette.colorFor(edge.kind)
                Surface(
                    color = palette.surface,
                    shape = RoundedCornerShape(10.dp),
                    border = BorderStroke(1.dp, palette.hairline),
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { if (other != null) onJumpToNode(other.id) }
                ) {
                    Column(modifier = Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            Text(
                                text = if (isOutgoing) "→ ${edge.kind.label.uppercase()}" else "← ${edge.kind.label.uppercase()}",
                                style = MaterialTheme.typography.labelMedium,
                                color = edgeColor
                            )
                            Text(
                                text = other?.displayTitle() ?: otherId,
                                style = MaterialTheme.typography.titleSmall,
                                color = palette.ink,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                        if (!edge.rationale.isNullOrBlank()) {
                            Text(
                                text = edge.rationale,
                                style = MaterialTheme.typography.bodySmall,
                                color = palette.inkMuted
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun MetricCol(label: String, value: String) {
    val palette = TroveTheme.palette
    Column(horizontalAlignment = Alignment.Start) {
        Text(text = label, style = MaterialTheme.typography.labelSmall, color = palette.inkMuted)
        Text(text = value, style = MaterialTheme.typography.labelMedium, color = palette.ink)
    }
}

@Composable
private fun SupersedeMemoryDialog(
    targetNode: MemoryNode,
    onDismiss: () -> Unit,
    onConfirm: (title: String?, content: String) -> Unit
) {
    val palette = TroveTheme.palette
    var title by remember(targetNode.id) { mutableStateOf(targetNode.title.orEmpty()) }
    var content by remember(targetNode.id) { mutableStateOf(targetNode.content) }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = palette.bg,
        title = {
            Text(
                text = "Supersede Memory",
                style = MaterialTheme.typography.headlineMedium,
                color = palette.ink
            )
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    text = "Creates a new canonical memory and connects an UPDATES edge to the prior version while preserving full history.",
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.inkMuted
                )
                OutlinedTextField(
                    value = title,
                    onValueChange = { title = it },
                    label = { Text("Title (optional)") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                OutlinedTextField(
                    value = content,
                    onValueChange = { content = it },
                    label = { Text("Updated truth") },
                    minLines = 3,
                    maxLines = 6,
                    modifier = Modifier.fillMaxWidth()
                )
            }
        },
        confirmButton = {
            Button(
                onClick = { onConfirm(title.takeIf { it.isNotBlank() }, content) },
                enabled = content.isNotBlank(),
                colors = ButtonDefaults.buttonColors(containerColor = palette.cobalt)
            ) {
                Text("Supersede")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Cancel", color = palette.inkMuted)
            }
        }
    )
}

// ---- Custom Canvas Drawing Primitives ----

private fun DrawScope.drawConsoleDotGrid(
    pan: Offset,
    zoom: Float,
    center: Offset,
    dotColor: Color
) {
    val worldStep = 44f
    val screenStep = worldStep * zoom
    if (screenStep < 12f) return

    val originX = center.x + pan.x
    val originY = center.y + pan.y
    val startX = originX - floor(originX / screenStep) * screenStep
    val startY = originY - floor(originY / screenStep) * screenStep
    val dotRadius = (1.35f * zoom.coerceIn(0.7f, 1.4f))

    var x = startX
    while (x < size.width) {
        var y = startY
        while (y < size.height) {
            drawCircle(color = dotColor, radius = dotRadius, center = Offset(x, y))
            y += screenStep
        }
        x += screenStep
    }
}

private fun DrawScope.drawBezierEdge(
    start: Offset,
    end: Offset,
    color: Color,
    strokeWidth: Float,
    pathEffect: PathEffect?,
    zoom: Float
) {
    val dx = end.x - start.x
    val dy = end.y - start.y
    val dist = max(1f, hypot(dx, dy))
    val nx = -dy / dist
    val ny = dx / dist
    val bend = min(44f * zoom, dist * 0.16f)

    val ctrl1 = Offset(start.x + dx * 0.32f + nx * bend, start.y + dy * 0.32f + ny * bend)
    val ctrl2 = Offset(start.x + dx * 0.68f + nx * bend, start.y + dy * 0.68f + ny * bend)

    val path = Path().apply {
        moveTo(start.x, start.y)
        cubicTo(ctrl1.x, ctrl1.y, ctrl2.x, ctrl2.y, end.x, end.y)
    }

    drawPath(
        path = path,
        color = color,
        style = Stroke(width = strokeWidth, cap = StrokeCap.Round, pathEffect = pathEffect)
    )

    // Small directional arrowhead pulled back from target node border
    val pullback = 38f * zoom
    if (dist > pullback * 1.4f) {
        val t = ((dist - pullback) / dist).coerceIn(0.55f, 0.92f)
        val tip = cubicPoint(start, ctrl1, ctrl2, end, t)
        val prev = cubicPoint(start, ctrl1, ctrl2, end, (t - 0.04f).coerceAtLeast(0f))
        val angle = atan2((tip.y - prev.y).toDouble(), (tip.x - prev.x).toDouble())
        val arrowLen = 9f * zoom.coerceIn(0.75f, 1.35f)
        val spread = 0.45
        val left = Offset(
            tip.x - (cos(angle - spread) * arrowLen).toFloat(),
            tip.y - (sin(angle - spread) * arrowLen).toFloat()
        )
        val right = Offset(
            tip.x - (cos(angle + spread) * arrowLen).toFloat(),
            tip.y - (sin(angle + spread) * arrowLen).toFloat()
        )
        val arrowPath = Path().apply {
            moveTo(tip.x, tip.y)
            lineTo(left.x, left.y)
            lineTo(right.x, right.y)
            close()
        }
        drawPath(path = arrowPath, color = color)
    }
}

private fun cubicPoint(p0: Offset, p1: Offset, p2: Offset, p3: Offset, t: Float): Offset {
    val u = 1f - t
    val tt = t * t
    val uu = u * u
    val uuu = uu * u
    val ttt = tt * t
    return Offset(
        x = uuu * p0.x + 3f * uu * t * p1.x + 3f * u * tt * p2.x + ttt * p3.x,
        y = uuu * p0.y + 3f * uu * t * p1.y + 3f * u * tt * p2.y + ttt * p3.y
    )
}

private fun DrawScope.drawDocumentNode(
    center: Offset,
    zoom: Float,
    fillColor: Color,
    borderColor: Color,
    accentColor: Color,
    isSelected: Boolean
) {
    val hw = DOC_HALF_W * zoom
    val hh = DOC_HALF_H * zoom
    val topLeft = Offset(center.x - hw, center.y - hh)
    val rectSize = Size(hw * 2f, hh * 2f)
    val radius = CornerRadius(12f * zoom, 12f * zoom)

    if (isSelected) {
        drawRoundRect(
            color = accentColor.copy(alpha = 0.18f),
            topLeft = Offset(topLeft.x - 6f * zoom, topLeft.y - 6f * zoom),
            size = Size(rectSize.width + 12f * zoom, rectSize.height + 12f * zoom),
            cornerRadius = CornerRadius(16f * zoom, 16f * zoom)
        )
    }

    drawRoundRect(
        color = fillColor,
        topLeft = topLeft,
        size = rectSize,
        cornerRadius = radius
    )
    drawRoundRect(
        color = borderColor,
        topLeft = topLeft,
        size = rectSize,
        cornerRadius = radius,
        style = Stroke(width = (if (isSelected) 2.6f else 1.5f) * zoom.coerceIn(0.75f, 1.3f))
    )

    // Left editorial spine strip inside document card
    drawRoundRect(
        color = accentColor,
        topLeft = Offset(topLeft.x + 7f * zoom, topLeft.y + 8f * zoom),
        size = Size(4f * zoom, rectSize.height - 16f * zoom),
        cornerRadius = CornerRadius(2f * zoom, 2f * zoom)
    )

    // Subtle prose lines representing document chunks
    val lineColor = borderColor.copy(alpha = 0.45f)
    val lineX = topLeft.x + 19f * zoom
    val lineW = rectSize.width - 30f * zoom
    drawLine(
        color = lineColor,
        start = Offset(lineX, center.y - 7f * zoom),
        end = Offset(lineX + lineW, center.y - 7f * zoom),
        strokeWidth = 2f * zoom,
        cap = StrokeCap.Round
    )
    drawLine(
        color = lineColor,
        start = Offset(lineX, center.y + 2f * zoom),
        end = Offset(lineX + lineW * 0.78f, center.y + 2f * zoom),
        strokeWidth = 2f * zoom,
        cap = StrokeCap.Round
    )
    drawLine(
        color = lineColor,
        start = Offset(lineX, center.y + 11f * zoom),
        end = Offset(lineX + lineW * 0.52f, center.y + 11f * zoom),
        strokeWidth = 2f * zoom,
        cap = StrokeCap.Round
    )
}

private fun DrawScope.drawMemoryHexNode(
    center: Offset,
    zoom: Float,
    fillColor: Color,
    borderColor: Color,
    accentColor: Color,
    retention: Float,
    isSelected: Boolean,
    isDashed: Boolean
) {
    val r = HEX_RADIUS * zoom

    if (isSelected) {
        drawPath(
            path = hexagonPath(center, r + 7f * zoom),
            color = accentColor.copy(alpha = 0.18f)
        )
    }

    val hex = hexagonPath(center, r)
    drawPath(path = hex, color = fillColor)

    val strokeEffect = if (isDashed) {
        PathEffect.dashPathEffect(floatArrayOf(9f * zoom, 6f * zoom), 0f)
    } else {
        null
    }
    drawPath(
        path = hex,
        color = borderColor,
        style = Stroke(
            width = (if (isSelected) 2.6f else 1.5f) * zoom.coerceIn(0.75f, 1.3f),
            pathEffect = strokeEffect
        )
    )

    // Inner Ebbinghaus retention ring
    val innerR = r * 0.56f
    drawArc(
        color = accentColor.copy(alpha = 0.22f),
        startAngle = 0f,
        sweepAngle = 360f,
        useCenter = false,
        topLeft = Offset(center.x - innerR, center.y - innerR),
        size = Size(innerR * 2f, innerR * 2f),
        style = Stroke(width = 2.4f * zoom)
    )
    drawArc(
        color = accentColor,
        startAngle = -90f,
        sweepAngle = (retention.coerceIn(0.05f, 1f) * 360f),
        useCenter = false,
        topLeft = Offset(center.x - innerR, center.y - innerR),
        size = Size(innerR * 2f, innerR * 2f),
        style = Stroke(width = 2.6f * zoom, cap = StrokeCap.Round)
    )

    // Center core dot
    drawCircle(
        color = accentColor,
        radius = 4.2f * zoom,
        center = center
    )
}

private fun hexagonPath(center: Offset, radius: Float): Path {
    val path = Path()
    for (i in 0 until 6) {
        val angle = (PI / 3.0 * i) - (PI / 6.0) // pointy-top hexagon
        val px = center.x + (radius * cos(angle)).toFloat()
        val py = center.y + (radius * sin(angle)).toFloat()
        if (i == 0) path.moveTo(px, py) else path.lineTo(px, py)
    }
    path.close()
    return path
}

import SwiftUI
import TroveKit

/// Interactive SwiftUI Canvas rendering Document rectangles, Memory hexagons, typed cubic Bezier edges,
/// Console/Consumer dot-grid styling, pan/zoom gestures, and a right-side lineage + supersede inspector.
struct MemoryGraphView: View {
    @Bindable var store: TroveStoreModel

    @State private var selectedNodeId: String?
    @State private var includeSuperseded: Bool = true
    @State private var consoleGridMode: Bool = true
    @State private var selectedEdgeFilter: EdgeKind?
    @State private var panOffset: CGSize = .zero
    @State private var lastDragTranslation: CGSize = .zero
    @State private var zoomScale: CGFloat = 1.0
    @State private var lastMagnification: CGFloat = 1.0
    @State private var showSupersedeSheet: Bool = false
    @State private var supersedeText: String = ""
    @State private var supersedeReason: String = ""

    private var currentLayout: GraphLayoutResult {
        let filter = GraphScopeFilter(
            edgeKinds: selectedEdgeFilter.map { Set([$0]) },
            includeSuperseded: includeSuperseded,
            includeForgotten: false
        )
        return store.layoutEngine.layout(graph: store.graph, filter: filter)
    }

    var body: some View {
        let theme = store.theme
        let layout = currentLayout

        HStack(spacing: 0) {
            VStack(spacing: 0) {
                graphToolbar(theme: theme, layout: layout)

                Rectangle().fill(theme.hairline).frame(height: 1)

                GeometryReader { proxy in
                    let baseCamera = store.layoutEngine.fitCamera(
                        for: layout,
                        viewport: GraphSize(width: Double(proxy.size.width), height: Double(proxy.size.height)),
                        padding: 64
                    )

                    ZStack {
                        Canvas { context, size in
                            // 1. Optional Console dot-grid background
                            if consoleGridMode {
                                drawDotGrid(context: context, size: size, color: theme.dotGrid)
                            }

                            // 2. Transform helper combining fit-camera + user pan/zoom
                            func screenPoint(_ pt: GraphPoint) -> CGPoint {
                                let fitted = baseCamera.project(pt)
                                let cx = size.width / 2.0
                                let cy = size.height / 2.0
                                let sx = (CGFloat(fitted.x) - cx) * zoomScale + cx + panOffset.width
                                let sy = (CGFloat(fitted.y) - cy) * zoomScale + cy + panOffset.height
                                return CGPoint(x: sx, y: sy)
                            }

                            let effectiveScale = CGFloat(baseCamera.scale) * zoomScale

                            // 3. Draw typed cubic Bezier edges
                            for edge in layout.edges {
                                let p0 = screenPoint(edge.start)
                                let p3 = screenPoint(edge.end)
                                let c1 = screenPoint(edge.control1)
                                let c2 = screenPoint(edge.control2)

                                var path = Path()
                                path.move(to: p0)
                                path.addCurve(to: p3, control1: c1, control2: c2)

                                let isHighlighted = selectedNodeId == edge.edge.fromId || selectedNodeId == edge.edge.toId
                                let edgeColor = theme.color(for: edge.edge.kind)
                                let strokeStyle = StrokeStyle(
                                    lineWidth: isHighlighted ? 2.2 : 1.25,
                                    dash: edge.edge.kind == .contradicts || edge.edge.kind == .references ? [5, 4] : []
                                )
                                context.stroke(path, with: .color(edgeColor.opacity(isHighlighted ? 0.95 : 0.55)), style: strokeStyle)

                                // Edge kind badge near Bezier midpoint
                                if consoleGridMode && effectiveScale > 0.55 {
                                    let mid = CGPoint(x: (c1.x + c2.x) / 2.0, y: (c1.y + c2.y) / 2.0)
                                    let label = Text(edge.edge.kind.rawValue)
                                        .font(.system(size: 9, weight: .medium, design: .monospaced))
                                        .foregroundStyle(edgeColor)
                                    context.draw(label, at: mid)
                                }
                            }

                            // 4. Draw Document rectangles & Memory hexagons
                            for item in layout.nodes {
                                let center = screenPoint(item.center)
                                let isSelected = item.id == selectedNodeId
                                let accent = theme.color(for: item.node.memoryClass)

                                if item.shape == .documentRect {
                                    let w = CGFloat(item.width) * effectiveScale
                                    let h = CGFloat(item.height) * effectiveScale
                                    let rect = CGRect(x: center.x - w / 2, y: center.y - h / 2, width: w, height: h)
                                    let rounded = Path(roundedRect: rect, cornerRadius: 8)
                                    context.fill(rounded, with: .color(theme.surface))
                                    context.stroke(
                                        rounded,
                                        with: .color(isSelected ? theme.cobalt : theme.strongBorder),
                                        lineWidth: isSelected ? 2.2 : 1.2
                                    )
                                } else {
                                    let radius = CGFloat(item.width / 2.0) * effectiveScale
                                    let hexPts = MemoryGraphLayoutEngine.hexagonVertices(
                                        center: GraphPoint(x: Double(center.x), y: Double(center.y)),
                                        radius: Double(radius)
                                    )
                                    var hexPath = Path()
                                    if let first = hexPts.first {
                                        hexPath.move(to: CGPoint(x: first.x, y: first.y))
                                        for pt in hexPts.dropFirst() {
                                            hexPath.addLine(to: CGPoint(x: pt.x, y: pt.y))
                                        }
                                        hexPath.closeSubpath()
                                    }
                                    let fillColor = item.node.isSuperseded
                                        ? theme.surfaceMuted.opacity(0.65)
                                        : (isSelected ? theme.cobaltSoft : theme.canvas)
                                    context.fill(hexPath, with: .color(fillColor))
                                    context.stroke(
                                        hexPath,
                                        with: .color(isSelected ? theme.cobalt : accent),
                                        lineWidth: isSelected ? 2.4 : 1.5
                                    )
                                }

                                // Node Title Label
                                let titleText = Text(item.node.title)
                                    .font(.system(size: max(9, 11 * min(1.2, effectiveScale)), weight: .semibold))
                                    .foregroundStyle(item.node.isSuperseded ? theme.inkTertiary : theme.ink)
                                context.draw(titleText, at: CGPoint(x: center.x, y: center.y - 4))

                                let subText = Text(item.shape == .documentRect ? "DOCUMENT" : item.node.memoryClass.rawValue.uppercased())
                                    .font(.system(size: 8.5, weight: .medium, design: .monospaced))
                                    .foregroundStyle(accent)
                                context.draw(subText, at: CGPoint(x: center.x, y: center.y + 12))
                            }
                        }
                        .contentShape(Rectangle())
                        .gesture(
                            DragGesture(minimumDistance: 0)
                                .onChanged { value in
                                    let dx = value.translation.width - lastDragTranslation.width
                                    let dy = value.translation.height - lastDragTranslation.height
                                    panOffset.width += dx
                                    panOffset.height += dy
                                    lastDragTranslation = value.translation
                                }
                                .onEnded { value in
                                    lastDragTranslation = .zero
                                    if abs(value.translation.width) < 4 && abs(value.translation.height) < 4 {
                                        selectNode(at: value.location, layout: layout, baseCamera: baseCamera, size: proxy.size)
                                    }
                                }
                        )
                        .gesture(
                            MagnificationGesture()
                                .onChanged { mag in
                                    let delta = mag / lastMagnification
                                    zoomScale = max(0.35, min(3.0, zoomScale * delta))
                                    lastMagnification = mag
                                }
                                .onEnded { _ in
                                    lastMagnification = 1.0
                                }
                        )
                    }
                    .background(theme.canvas)
                }
            }

            // Right-Side Editorial Node Inspector
            if let nodeId = selectedNodeId, let node = store.graph.nodes.first(where: { $0.id == nodeId }) {
                Rectangle().fill(theme.hairline).frame(width: 1)
                inspectorPanel(node: node, theme: theme)
                    .frame(width: TroveLayoutMetrics.inspectorWidth)
                    .background(theme.surface)
            }
        }
        .sheet(isPresented: $showSupersedeSheet) {
            if let nodeId = selectedNodeId, let node = store.graph.nodes.first(where: { $0.id == nodeId }) {
                supersedeSheet(for: node, theme: theme)
            }
        }
    }

    private func graphToolbar(theme: TroveMacTheme, layout: GraphLayoutResult) -> some View {
        HStack(spacing: 10) {
            Toggle("Console Grid", isOn: $consoleGridMode)
                .toggleStyle(.checkbox)
                .font(theme.monoMeta(11))

            Toggle("Show Superseded", isOn: $includeSuperseded)
                .toggleStyle(.checkbox)
                .font(theme.monoMeta(11))

            Picker("Edge", selection: $selectedEdgeFilter) {
                Text("All Edges").tag(Optional<EdgeKind>.none)
                ForEach(EdgeKind.allCases, id: \.self) { kind in
                    Text(kind.displayName).tag(Optional(kind))
                }
            }
            .frame(width: 140)

            Spacer()

            Text("\(layout.nodes.count) nodes · \(layout.edges.count) edges · \(layout.layerCount) layers")
                .font(theme.monoMeta(11))
                .foregroundStyle(theme.inkTertiary)

            Button("Fit View") {
                panOffset = .zero
                zoomScale = 1.0
            }
            .buttonStyle(.bordered)
            .font(theme.monoMeta(11))
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(theme.surface)
    }

    private func inspectorPanel(node: MemoryNode, theme: TroveMacTheme) -> some View {
        let lineage = store.layoutEngine.lineage(for: node.id, in: store.graph)

        return ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                HStack {
                    EditorialPill(
                        text: node.kind == .document ? "DOCUMENT" : node.memoryClass.rawValue.uppercased(),
                        tint: theme.color(for: node.memoryClass),
                        background: theme.canvas
                    )
                    Spacer()
                    Button {
                        selectedNodeId = nil
                    } label: {
                        Image(systemName: "xmark")
                            .foregroundStyle(theme.inkTertiary)
                    }
                    .buttonStyle(.plain)
                }

                Text(node.title)
                    .font(theme.serifDisplay(20))
                    .foregroundStyle(theme.ink)

                Text(node.content)
                    .font(theme.sansBody(13))
                    .foregroundStyle(theme.inkSecondary)

                HStack(spacing: 12) {
                    VStack(alignment: .leading) {
                        Text("CONFIDENCE").font(theme.monoMeta(9.5)).foregroundStyle(theme.inkTertiary)
                        Text("\(Int(node.confidence * 100))%").font(theme.monoMeta(13)).foregroundStyle(theme.ink)
                    }
                    VStack(alignment: .leading) {
                        Text("SALIENCE").font(theme.monoMeta(9.5)).foregroundStyle(theme.inkTertiary)
                        Text("\(Int(node.salience * 100))%").font(theme.monoMeta(13)).foregroundStyle(theme.ink)
                    }
                    VStack(alignment: .leading) {
                        Text("REVISION").font(theme.monoMeta(9.5)).foregroundStyle(theme.inkTertiary)
                        Text("v\(node.revision)").font(theme.monoMeta(13)).foregroundStyle(theme.cobalt)
                    }
                }

                if !lineage.revisionChain.isEmpty {
                    Divider()
                    Text("REVISION HISTORY (\(lineage.revisionChain.count))")
                        .font(theme.monoMeta(10))
                        .foregroundStyle(theme.inkTertiary)
                    ForEach(lineage.revisionChain) { rev in
                        Button {
                            selectedNodeId = rev.id
                        } label: {
                            HStack {
                                Text("v\(rev.revision) · \(rev.title)")
                                    .font(theme.sansBody(12))
                                    .foregroundStyle(rev.id == node.id ? theme.cobalt : theme.ink)
                                Spacer()
                                Text(rev.status.rawValue)
                                    .font(theme.monoMeta(10))
                                    .foregroundStyle(theme.inkTertiary)
                            }
                            .padding(7)
                            .background(theme.canvas)
                            .clipShape(RoundedRectangle(cornerRadius: 6))
                        }
                        .buttonStyle(.plain)
                    }
                }

                if !lineage.parents.isEmpty || !lineage.children.isEmpty {
                    Divider()
                    Text("LINEAGE NEIGHBORHOOD")
                        .font(theme.monoMeta(10))
                        .foregroundStyle(theme.inkTertiary)
                    ForEach(lineage.parents) { parent in
                        Text("↑ \(parent.title)")
                            .font(theme.monoMeta(11))
                            .foregroundStyle(theme.inkSecondary)
                    }
                    ForEach(lineage.children) { child in
                        Text("↓ \(child.title)")
                            .font(theme.monoMeta(11))
                            .foregroundStyle(theme.inkSecondary)
                    }
                }

                Divider()

                HStack(spacing: 8) {
                    Button("Supersede…") {
                        supersedeText = node.content
                        supersedeReason = ""
                        showSupersedeSheet = true
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(theme.cobalt)

                    Button("Forget") {
                        Task {
                            await store.forget(nodeId: node.id)
                            selectedNodeId = nil
                        }
                    }
                    .buttonStyle(.bordered)
                    .foregroundStyle(theme.crimson)
                }
            }
            .padding(16)
        }
    }

    private func supersedeSheet(for node: MemoryNode, theme: TroveMacTheme) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Supersede Revision v\(node.revision)")
                .font(theme.serifDisplay(20))
                .foregroundStyle(theme.ink)
            Text("Creates immutable revision v\(node.revision + 1) linked via an `updates` edge.")
                .font(theme.sansBody(12.5))
                .foregroundStyle(theme.inkSecondary)

            TextEditor(text: $supersedeText)
                .font(theme.sansBody(13))
                .frame(height: 120)
                .padding(6)
                .background(theme.surface)
                .clipShape(RoundedRectangle(cornerRadius: 7))

            TextField("Reason for update (optional)", text: $supersedeReason)
                .textFieldStyle(.roundedBorder)

            HStack {
                Spacer()
                Button("Cancel") { showSupersedeSheet = false }
                Button("Commit Supersession") {
                    Task {
                        await store.supersede(
                            nodeId: node.id,
                            title: node.title,
                            newContent: supersedeText,
                            reason: supersedeReason.isEmpty ? nil : supersedeReason
                        )
                        showSupersedeSheet = false
                    }
                }
                .buttonStyle(.borderedProminent)
                .tint(theme.cobalt)
            }
        }
        .padding(20)
        .frame(width: 480)
        .background(theme.canvas)
    }

    private func drawDotGrid(context: GraphicsContext, size: CGSize, color: Color) {
        let step: CGFloat = 24
        var y: CGFloat = 12
        while y < size.height {
            var x: CGFloat = 12
            while x < size.width {
                let dot = Path(ellipseIn: CGRect(x: x - 0.8, y: y - 0.8, width: 1.6, height: 1.6))
                context.fill(dot, with: .color(color.opacity(0.65)))
                x += step
            }
            y += step
        }
    }

    private func selectNode(at location: CGPoint, layout: GraphLayoutResult, baseCamera: CameraTransform, size: CGSize) {
        let cx = size.width / 2.0
        let cy = size.height / 2.0
        let effectiveScale = CGFloat(baseCamera.scale) * zoomScale
        for item in layout.nodes.reversed() {
            let fitted = baseCamera.project(item.center)
            let sx = (CGFloat(fitted.x) - cx) * zoomScale + cx + panOffset.width
            let sy = (CGFloat(fitted.y) - cy) * zoomScale + cy + panOffset.height
            let hitRadius = max(28, CGFloat(max(item.width, item.height) / 2.0) * effectiveScale)
            if hypot(location.x - sx, location.y - sy) <= hitRadius {
                selectedNodeId = item.id
                return
            }
        }
        selectedNodeId = nil
    }
}

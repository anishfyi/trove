import SwiftUI
import TroveKit
import UIKit

// MARK: - 1. Memory Feed View (Pull-to-Sync, Filter Pills, Swipe-to-Supersede / Forget)

struct MemoryFeedView: View {
    @Bindable var store: IOSStoreModel
    @State private var selectedClass: MemoryClass?
    @State private var searchText: String = ""
    @State private var supersedingNode: MemoryNode?
    @State private var revisedContent: String = ""
    @State private var reviseReason: String = ""

    private var filteredNodes: [MemoryNode] {
        store.graph.nodes.filter { node in
            if node.isForgotten { return false }
            if let cls = selectedClass, node.memoryClass != cls { return false }
            let q = searchText.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            if !q.isEmpty {
                let hay = "\(node.title) \(node.content) \(node.tags.joined(separator: " "))".lowercased()
                return hay.contains(q)
            }
            return true
        }
    }

    var body: some View {
        let theme = store.theme

        List {
            // Filter Pills Section
            Section {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        filterPill(label: "All", active: selectedClass == nil, theme: theme) {
                            selectedClass = nil
                        }
                        ForEach(MemoryClass.allCases, id: \.self) { cls in
                            filterPill(label: cls.displayName, active: selectedClass == cls, theme: theme) {
                                selectedClass = selectedClass == cls ? nil : cls
                            }
                        }
                    }
                    .padding(.vertical, 4)
                }
                .listRowInsets(EdgeInsets(top: 4, leading: 16, bottom: 4, trailing: 16))
                .listRowBackground(theme.canvas)
            }

            if store.importedShareCount > 0 {
                Section {
                    HStack(spacing: 8) {
                        Image(systemName: "sparkles")
                            .foregroundStyle(theme.violet)
                        Text("Imported \(store.importedShareCount) capture(s) from iOS Share Sheet")
                            .font(.footnote)
                            .foregroundStyle(theme.ink)
                    }
                    .listRowBackground(theme.violetSoft)
                }
            }

            Section {
                ForEach(filteredNodes) { node in
                    VStack(alignment: .leading, spacing: 6) {
                        HStack {
                            Text(node.kind == .document ? "DOC" : node.memoryClass.rawValue.uppercased())
                                .font(theme.monoMeta(10))
                                .foregroundStyle(theme.color(for: node.memoryClass))
                                .padding(.horizontal, 7)
                                .padding(.vertical, 2)
                                .background(theme.surfaceMuted)
                                .clipShape(Capsule())

                            if node.isSuperseded {
                                Text("SUPERSEDED")
                                    .font(theme.monoMeta(9.5))
                                    .foregroundStyle(theme.amber)
                            }
                            Spacer()
                            Text("v\(node.revision)")
                                .font(theme.monoMeta(10.5))
                                .foregroundStyle(theme.inkTertiary)
                        }

                        Text(node.title)
                            .font(theme.serifTitle(17))
                            .foregroundStyle(theme.ink)

                        Text(node.content)
                            .font(.subheadline)
                            .foregroundStyle(theme.inkSecondary)
                            .lineLimit(3)

                        if !node.tags.isEmpty {
                            HStack(spacing: 6) {
                                ForEach(node.tags.prefix(4), id: \.self) { tag in
                                    Text("#\(tag)")
                                        .font(theme.monoMeta(10.5))
                                        .foregroundStyle(theme.cobalt)
                                }
                            }
                        }
                    }
                    .padding(.vertical, 6)
                    .listRowBackground(theme.surface)
                    .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                        Button(role: .destructive) {
                            Task { await store.forget(nodeId: node.id) }
                        } label: {
                            Label("Forget", systemImage: "trash")
                        }
                        Button {
                            revisedContent = node.content
                            reviseReason = ""
                            supersedingNode = node
                        } label: {
                            Label("Supersede", systemImage: "arrow.triangle.2.circlepath")
                        }
                        .tint(theme.cobalt)
                    }
                }
            } header: {
                Text("\(filteredNodes.count) MEMORIES · \(store.statusBanner)")
                    .font(theme.monoMeta(10))
            }
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .background(theme.canvas)
        .navigationTitle("Trove")
        .searchable(text: $searchText, prompt: "Filter memories…")
        .refreshable {
            await store.syncNow()
        }
        .sheet(item: $supersedingNode) { node in
            NavigationStack {
                Form {
                    Section("Revision v\(node.revision + 1) Content") {
                        TextEditor(text: $revisedContent)
                            .frame(minHeight: 120)
                    }
                    Section("Update Reason") {
                        TextField("Why is this replacing v\(node.revision)?", text: $reviseReason)
                    }
                }
                .navigationTitle("Supersede")
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Cancel") { supersedingNode = nil }
                    }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Commit") {
                            Task {
                                await store.supersede(
                                    nodeId: node.id,
                                    newContent: revisedContent,
                                    reason: reviseReason.isEmpty ? nil : reviseReason
                                )
                                supersedingNode = nil
                            }
                        }
                        .disabled(revisedContent.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    }
                }
            }
        }
    }

    private func filterPill(label: String, active: Bool, theme: TroveIOSTheme, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(label)
                .font(theme.monoMeta(11))
                .foregroundStyle(active ? Color.white : theme.inkSecondary)
                .padding(.horizontal, 11)
                .padding(.vertical, 6)
                .background(active ? theme.cobalt : theme.surface)
                .clipShape(Capsule())
                .overlay(Capsule().stroke(active ? theme.cobalt : theme.hairline, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }
}

// MARK: - 2. Interactive Touch Memory Graph Canvas + Bottom Sheet Inspector

struct IOSGraphView: View {
    @Bindable var store: IOSStoreModel
    @State private var selectedNode: MemoryNode?
    @State private var showSuperseded: Bool = true
    @State private var panOffset: CGSize = .zero
    @State private var lastDrag: CGSize = .zero
    @State private var zoomScale: CGFloat = 1.0
    @State private var lastPinch: CGFloat = 1.0

    private var layout: GraphLayoutResult {
        store.layoutEngine.layout(
            graph: store.graph,
            filter: GraphScopeFilter(includeSuperseded: showSuperseded, includeForgotten: false)
        )
    }

    var body: some View {
        let theme = store.theme
        let currentLayout = layout

        ZStack(alignment: .bottom) {
            GeometryReader { proxy in
                let baseCamera = store.layoutEngine.fitCamera(
                    for: currentLayout,
                    viewport: GraphSize(width: Double(proxy.size.width), height: Double(proxy.size.height)),
                    padding: 44
                )

                Canvas { context, size in
                    // Editorial dot-grid backdrop
                    let step: CGFloat = 24
                    var y: CGFloat = 12
                    while y < size.height {
                        var x: CGFloat = 12
                        while x < size.width {
                            let dot = Path(ellipseIn: CGRect(x: x - 0.7, y: y - 0.7, width: 1.4, height: 1.4))
                            context.fill(dot, with: .color(theme.dotGrid.opacity(0.6)))
                            x += step
                        }
                        y += step
                    }

                    func project(_ pt: GraphPoint) -> CGPoint {
                        let fitted = baseCamera.project(pt)
                        let cx = size.width / 2
                        let cy = size.height / 2
                        return CGPoint(
                            x: (CGFloat(fitted.x) - cx) * zoomScale + cx + panOffset.width,
                            y: (CGFloat(fitted.y) - cy) * zoomScale + cy + panOffset.height
                        )
                    }

                    let scale = CGFloat(baseCamera.scale) * zoomScale

                    // Typed Bezier Edges
                    for edge in currentLayout.edges {
                        var path = Path()
                        path.move(to: project(edge.start))
                        path.addCurve(to: project(edge.end), control1: project(edge.control1), control2: project(edge.control2))
                        let color = theme.color(for: edge.edge.kind)
                        context.stroke(path, with: .color(color.opacity(0.65)), lineWidth: 1.4)
                    }

                    // Document Rectangles & Memory Hexagons
                    for item in currentLayout.nodes {
                        let center = project(item.center)
                        let isSelected = selectedNode?.id == item.id
                        let accent = theme.color(for: item.node.memoryClass)

                        if item.shape == .documentRect {
                            let w = CGFloat(item.width) * scale
                            let h = CGFloat(item.height) * scale
                            let rect = CGRect(x: center.x - w / 2, y: center.y - h / 2, width: w, height: h)
                            let path = Path(roundedRect: rect, cornerRadius: 7)
                            context.fill(path, with: .color(theme.surface))
                            context.stroke(path, with: .color(isSelected ? theme.cobalt : theme.strongBorder), lineWidth: isSelected ? 2.2 : 1.2)
                        } else {
                            let radius = CGFloat(item.width / 2) * scale
                            let verts = MemoryGraphLayoutEngine.hexagonVertices(
                                center: GraphPoint(x: Double(center.x), y: Double(center.y)),
                                radius: Double(radius)
                            )
                            var hex = Path()
                            if let first = verts.first {
                                hex.move(to: CGPoint(x: first.x, y: first.y))
                                for v in verts.dropFirst() { hex.addLine(to: CGPoint(x: v.x, y: v.y)) }
                                hex.closeSubpath()
                            }
                            context.fill(hex, with: .color(isSelected ? theme.cobaltSoft : theme.canvas))
                            context.stroke(hex, with: .color(isSelected ? theme.cobalt : accent), lineWidth: isSelected ? 2.2 : 1.4)
                        }

                        let label = Text(item.node.title)
                            .font(.system(size: max(8.5, 10.5 * min(1.2, scale)), weight: .semibold))
                            .foregroundStyle(theme.ink)
                        context.draw(label, at: center)
                    }
                }
                .background(theme.canvas)
                .gesture(
                    DragGesture(minimumDistance: 0)
                        .onChanged { value in
                            panOffset.width += value.translation.width - lastDrag.width
                            panOffset.height += value.translation.height - lastDrag.height
                            lastDrag = value.translation
                        }
                        .onEnded { value in
                            lastDrag = .zero
                            if abs(value.translation.width) < 6 && abs(value.translation.height) < 6 {
                                hitTest(location: value.location, layout: currentLayout, baseCamera: baseCamera, size: proxy.size)
                            }
                        }
                )
                .gesture(
                    MagnificationGesture()
                        .onChanged { value in
                            zoomScale = max(0.4, min(3.2, zoomScale * (value / lastPinch)))
                            lastPinch = value
                        }
                        .onEnded { _ in lastPinch = 1.0 }
                )
            }

            // Floating HUD Bar
            HStack(spacing: 12) {
                Text("\(currentLayout.nodes.count) nodes · \(currentLayout.edges.count) edges")
                    .font(theme.monoMeta(11))
                    .foregroundStyle(theme.inkSecondary)
                Spacer()
                Button(showSuperseded ? "Hide Old" : "Show Old") {
                    showSuperseded.toggle()
                }
                .font(theme.monoMeta(11))
                Button("Fit") {
                    panOffset = .zero
                    zoomScale = 1.0
                }
                .font(theme.monoMeta(11))
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 9)
            .background(.ultraThinMaterial)
            .clipShape(Capsule())
            .overlay(Capsule().stroke(theme.hairline, lineWidth: 1))
            .padding(.horizontal, 16)
            .padding(.bottom, 12)
        }
        .navigationTitle("Memory Graph")
        .sheet(item: $selectedNode) { node in
            let lineage = store.layoutEngine.lineage(for: node.id, in: store.graph)
            NavigationStack {
                ScrollView {
                    VStack(alignment: .leading, spacing: 14) {
                        HStack {
                            Text(node.kind == .document ? "SOURCE DOCUMENT" : node.memoryClass.rawValue.uppercased())
                                .font(theme.monoMeta(11))
                                .foregroundStyle(theme.color(for: node.memoryClass))
                            Spacer()
                            Text("rev.\(node.revision) · \(Int(node.confidence * 100))%")
                                .font(theme.monoMeta(11))
                                .foregroundStyle(theme.inkTertiary)
                        }
                        Text(node.title)
                            .font(theme.serifTitle(22))
                            .foregroundStyle(theme.ink)
                        Text(node.content)
                            .font(.body)
                            .foregroundStyle(theme.inkSecondary)

                        if !lineage.parents.isEmpty || !lineage.children.isEmpty {
                            Divider()
                            Text("CONNECTED LINEAGE")
                                .font(theme.monoMeta(10.5))
                                .foregroundStyle(theme.inkTertiary)
                            ForEach(lineage.parents) { parent in
                                Text("↑ \(parent.title)").font(theme.monoMeta(11.5)).foregroundStyle(theme.ink)
                            }
                            ForEach(lineage.children) { child in
                                Text("↓ \(child.title)").font(theme.monoMeta(11.5)).foregroundStyle(theme.ink)
                            }
                        }
                    }
                    .padding(20)
                }
                .background(theme.canvas)
                .navigationTitle("Node Inspector")
                .navigationBarTitleDisplayMode(.inline)
            }
            .presentationDetents([.medium, .large])
        }
    }

    private func hitTest(location: CGPoint, layout: GraphLayoutResult, baseCamera: CameraTransform, size: CGSize) {
        let cx = size.width / 2
        let cy = size.height / 2
        let scale = CGFloat(baseCamera.scale) * zoomScale
        for item in layout.nodes.reversed() {
            let fitted = baseCamera.project(item.center)
            let sx = (CGFloat(fitted.x) - cx) * zoomScale + cx + panOffset.width
            let sy = (CGFloat(fitted.y) - cy) * zoomScale + cy + panOffset.height
            let hitR = max(28, CGFloat(max(item.width, item.height) / 2) * scale)
            if hypot(location.x - sx, location.y - sy) <= hitR {
                selectedNode = item.node
                return
            }
        }
    }
}

// MARK: - 3. Always-On Profile Brain View

struct IOSProfileView: View {
    @Bindable var store: IOSStoreModel

    var body: some View {
        let theme = store.theme

        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                profileSection(title: "STATIC DURABLE FACTS", accent: theme.cobalt, entries: store.profile.staticFacts, theme: theme)
                profileSection(title: "DYNAMIC WORKING CONTEXT", accent: theme.violet, entries: store.profile.dynamicContext, theme: theme)

                VStack(alignment: .leading, spacing: 10) {
                    Text("TOPICAL BUCKETS")
                        .font(theme.monoMeta(11))
                        .foregroundStyle(theme.inkTertiary)

                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 155), spacing: 10)], spacing: 10) {
                        ForEach(store.profile.buckets.keys.sorted(), id: \.self) { key in
                            let entries = store.profile.buckets[key] ?? []
                            VStack(alignment: .leading, spacing: 6) {
                                Text("#\(key)")
                                    .font(theme.monoMeta(12))
                                    .foregroundStyle(theme.cobalt)
                                Text("\(entries.count) memories")
                                    .font(.caption)
                                    .foregroundStyle(theme.inkSecondary)
                            }
                            .padding(12)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(theme.surface)
                            .clipShape(RoundedRectangle(cornerRadius: 10))
                            .overlay(RoundedRectangle(cornerRadius: 10).stroke(theme.hairline, lineWidth: 1))
                        }
                    }
                }
            }
            .padding(16)
        }
        .background(theme.canvas)
        .navigationTitle("Profile Brain")
    }

    private func profileSection(title: String, accent: Color, entries: [ProfileEntry], theme: TroveIOSTheme) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(title)
                    .font(theme.monoMeta(11))
                    .foregroundStyle(accent)
                Spacer()
                Text("\(entries.count)")
                    .font(theme.monoMeta(11))
                    .foregroundStyle(theme.inkTertiary)
            }
            ForEach(entries) { entry in
                VStack(alignment: .leading, spacing: 4) {
                    HStack {
                        Text(entry.label)
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(theme.ink)
                        Spacer()
                        Text("\(Int(entry.confidence * 100))%")
                            .font(theme.monoMeta(10.5))
                            .foregroundStyle(theme.inkTertiary)
                    }
                    Text(entry.value)
                        .font(.footnote)
                        .foregroundStyle(theme.inkSecondary)
                }
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(theme.surface)
                .clipShape(RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).stroke(theme.hairline, lineWidth: 1))
            }
        }
    }
}

// MARK: - 4. Hybrid RRF Recall View + Score Breakdown Bars

struct IOSRecallView: View {
    @Bindable var store: IOSStoreModel
    @State private var query: String = "hybrid retrieval"
    @State private var tokenBudget: Double = 1400
    @State private var copied: Bool = false

    var body: some View {
        let theme = store.theme

        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        TextField("Search memory graph…", text: $query)
                            .textFieldStyle(.roundedBorder)
                            .onSubmit {
                                Task { await store.runRecall(query: query, tokenBudget: Int(tokenBudget)) }
                            }
                        Button("Recall") {
                            Task { await store.runRecall(query: query, tokenBudget: Int(tokenBudget)) }
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(theme.cobalt)
                    }

                    HStack {
                        Text("Budget: \(Int(tokenBudget)) tok")
                            .font(theme.monoMeta(11))
                            .foregroundStyle(theme.inkSecondary)
                        Slider(value: $tokenBudget, in: 300...3200, step: 100)
                    }
                }
                .padding(14)
                .background(theme.surface)
                .clipShape(RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).stroke(theme.hairline, lineWidth: 1))

                if let pack = store.lastRecall {
                    HStack {
                        Text("PACKED \(pack.usedTokens)/\(pack.tokenBudget) TOKENS")
                            .font(theme.monoMeta(10.5))
                            .foregroundStyle(theme.cobalt)
                        Spacer()
                        Button(copied ? "Copied Pack" : "Copy Context Pack") {
                            UIPasteboard.general.string = pack.contextMarkdown
                            copied = true
                            Task {
                                try? await Task.sleep(for: .seconds(1.5))
                                copied = false
                            }
                        }
                        .font(theme.monoMeta(11))
                        .buttonStyle(.bordered)
                    }

                    ForEach(pack.hits) { hit in
                        VStack(alignment: .leading, spacing: 8) {
                            HStack {
                                Text(hit.node.title)
                                    .font(theme.serifTitle(16))
                                    .foregroundStyle(theme.ink)
                                Spacer()
                                Text(String(format: "RRF %.4f", hit.rrfScore))
                                    .font(theme.monoMeta(10.5))
                                    .foregroundStyle(theme.cobalt)
                            }
                            Text(hit.snippet)
                                .font(.footnote)
                                .foregroundStyle(theme.inkSecondary)

                            HStack(spacing: 8) {
                                mobileScoreBar("BM25", min(1.0, hit.bm25Score / 5.0), theme.cobalt, theme)
                                mobileScoreBar("VEC", hit.vectorScore, theme.violet, theme)
                                mobileScoreBar("GRAPH", hit.graphScore, theme.emerald, theme)
                                mobileScoreBar("REC", hit.recencyScore, theme.amber, theme)
                            }
                        }
                        .padding(12)
                        .background(theme.surface)
                        .clipShape(RoundedRectangle(cornerRadius: 10))
                        .overlay(RoundedRectangle(cornerRadius: 10).stroke(theme.hairline, lineWidth: 1))
                    }
                }
            }
            .padding(16)
        }
        .background(theme.canvas)
        .navigationTitle("Hybrid Recall")
        .onAppear {
            if store.lastRecall == nil {
                Task { await store.runRecall(query: query, tokenBudget: Int(tokenBudget)) }
            }
        }
    }

    private func mobileScoreBar(_ label: String, _ value: Double, _ color: Color, _ theme: TroveIOSTheme) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(label).font(theme.monoMeta(9)).foregroundStyle(theme.inkTertiary)
            GeometryReader { geo in
                ZStack(alignment: .leading) {
                    Capsule().fill(theme.surfaceMuted)
                    Capsule().fill(color).frame(width: geo.size.width * CGFloat(max(0.05, min(1.0, value))))
                }
            }
            .frame(height: 5)
        }
    }
}

// MARK: - 5. Quick Capture Sheet (Text / URL / Note)

struct QuickCaptureSheet: View {
    @Bindable var store: IOSStoreModel
    @Environment(\.dismiss) private var dismiss

    @State private var title: String = ""
    @State private var content: String = ""
    @State private var urlString: String = ""
    @State private var memoryClass: MemoryClass = .fact
    @State private var tagsText: String = ""

    var body: some View {
        NavigationStack {
            Form {
                Section("Capture") {
                    TextField("Headline", text: $title)
                    Picker("Class", selection: $memoryClass) {
                        ForEach(MemoryClass.allCases, id: \.self) { cls in
                            Text(cls.displayName).tag(cls)
                        }
                    }
                    TextEditor(text: $content)
                        .frame(minHeight: 120)
                }

                Section("Source URL & Tags (Optional)") {
                    TextField("https://…", text: $urlString)
                        .keyboardType(.URL)
                        .textInputAutocapitalization(.never)
                    TextField("architecture, ios, idea", text: $tagsText)
                        .textInputAutocapitalization(.never)
                }
            }
            .navigationTitle("Quick Capture")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Remember") {
                        let tags = tagsText.split(separator: ",").map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
                        Task {
                            await store.remember(
                                title: title.isEmpty ? String(content.prefix(44)) : title,
                                content: content,
                                urlString: urlString.isEmpty ? nil : urlString,
                                memoryClass: memoryClass,
                                tags: tags
                            )
                            dismiss()
                        }
                    }
                    .disabled(content.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
        }
    }
}

// MARK: - 6. Sync & Server Pairing Settings View

struct SyncSettingsView: View {
    @Bindable var store: IOSStoreModel

    var body: some View {
        let theme = store.theme

        Form {
            Section("Storage & Appearance") {
                Toggle("Offline-Only Local Mode", isOn: $store.offlineOnlyMode)
                Picker("Editorial Theme", selection: $store.appearanceMode) {
                    Text("Paper-Light").tag(TroveAppearanceMode.paperLight)
                    Text("Obsidian-Night").tag(TroveAppearanceMode.obsidianNight)
                }
            }

            Section("Self-Hosted / LAN / Tailscale Server") {
                TextField("http://mac-studio.tailnet:7370", text: $store.serverURLString)
                    .keyboardType(.URL)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                SecureField("Bearer Token (optional)", text: $store.bearerToken)
                Button {
                    Task { await store.syncNow() }
                } label: {
                    HStack {
                        Text(store.isSyncing ? "Syncing…" : "Sync Delta Now")
                        Spacer()
                        Text("Cursor #\(store.lastSyncCursor)")
                            .font(theme.monoMeta(11))
                            .foregroundStyle(theme.inkTertiary)
                    }
                }
                .disabled(store.isSyncing)
            }

            Section("Dreaming Consolidation") {
                Button("Run Local Dream Sweep") {
                    Task { await store.runDreamSweep() }
                }
                if let report = store.lastDreamReport {
                    Text("Scanned \(report.nodesScanned) · Merged \(report.duplicatesMerged) · Expired \(report.expiredCount) · Derivations \(report.derivations.count)")
                        .font(theme.monoMeta(11))
                        .foregroundStyle(theme.violet)
                }
            }

            Section("Status") {
                Text(store.statusBanner)
                    .font(theme.monoMeta(11.5))
                    .foregroundStyle(theme.inkSecondary)
            }
        }
        .navigationTitle("Sync & Settings")
    }
}

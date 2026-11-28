import SwiftUI
import TroveKit

struct MacWorkspaceView: View {
    @Bindable var store: TroveStoreModel
    @State private var streamFilterClass: MemoryClass?
    @State private var streamQuery: String = ""

    var body: some View {
        let theme = store.theme
        HStack(spacing: 0) {
            // Fixed Editorial Left Navigation Rail
            navigationRail(theme: theme)
                .frame(width: TroveLayoutMetrics.railWidth)
                .background(theme.surface)

            Rectangle()
                .fill(theme.hairline)
                .frame(width: 1)

            // Main Content Column
            VStack(spacing: 0) {
                topCommandBar(theme: theme)

                Rectangle()
                    .fill(theme.hairline)
                    .frame(height: 1)

                Group {
                    switch store.selection {
                    case .stream:
                        memoryStreamView(theme: theme)
                    case .graph:
                        MemoryGraphView(store: store)
                    case .profile:
                        ProfileBrainView(store: store)
                    case .recall:
                        RecallWorkbenchView(store: store)
                    case .dream:
                        DreamStudioView(store: store)
                    case .sync:
                        syncAndDaemonView(theme: theme)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(theme.canvas)
            }
        }
        .background(theme.canvas)
        .sheet(isPresented: $store.isSpotlightPresented) {
            SpotlightRecallSheet(store: store)
        }
        .sheet(isPresented: $store.isQuickCapturePresented) {
            MacQuickCaptureSheet(store: store)
        }
    }

    // MARK: - Editorial Navigation Rail

    private func navigationRail(theme: TroveMacTheme) -> some View {
        VStack(alignment: .leading, spacing: 18) {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 8) {
                    Image(systemName: "hexagon.fill")
                        .font(.system(size: 16, weight: .semibold))
                        .foregroundStyle(theme.cobalt)
                    Text("Trove")
                        .font(theme.serifDisplay(22))
                        .foregroundStyle(theme.ink)
                }
                Text("LOCAL-FIRST MEMORY HQ")
                    .font(theme.monoMeta(9.5))
                    .tracking(1.1)
                    .foregroundStyle(theme.inkTertiary)
            }
            .padding(.top, 18)
            .padding(.horizontal, 16)

            VStack(spacing: 3) {
                ForEach(TroveStoreModel.SidebarDestination.allCases) { item in
                    let isSelected = store.selection == item
                    Button {
                        store.selection = item
                    } label: {
                        HStack(spacing: 10) {
                            Image(systemName: item.icon)
                                .font(.system(size: 13.5, weight: .medium))
                                .foregroundStyle(isSelected ? theme.cobalt : theme.inkSecondary)
                                .frame(width: 18)
                            Text(item.rawValue)
                                .font(theme.sansBody(13.5))
                                .fontWeight(isSelected ? .semibold : .regular)
                                .foregroundStyle(isSelected ? theme.ink : theme.inkSecondary)
                            Spacer()
                        }
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        .background(isSelected ? theme.cobaltSoft : Color.clear)
                        .clipShape(RoundedRectangle(cornerRadius: 7, style: .continuous))
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 10)

            Divider()
                .overlay(theme.hairline)
                .padding(.horizontal, 14)

            // Namespace Selector
            VStack(alignment: .leading, spacing: 6) {
                Text("NAMESPACE")
                    .font(theme.monoMeta(10))
                    .tracking(0.9)
                    .foregroundStyle(theme.inkTertiary)
                Picker("Namespace", selection: $store.selectedNamespace) {
                    Text("all").tag("all")
                    ForEach(store.health.namespaces, id: \.self) { ns in
                        Text(ns).tag(ns)
                    }
                }
                .labelsHidden()
                .onChange(of: store.selectedNamespace) { _, _ in
                    Task { await store.refreshAll() }
                }
            }
            .padding(.horizontal, 16)

            Spacer()

            // Bottom Daemon Telemetry Plate
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 6) {
                    Circle()
                        .fill(store.daemon.state == .running || store.daemon.state == .external ? theme.emerald : theme.amber)
                        .frame(width: 7, height: 7)
                    Text(store.daemon.state.rawValue)
                        .font(theme.monoMeta(11))
                        .foregroundStyle(theme.ink)
                }
                Text(store.statusMessage)
                    .font(theme.monoMeta(10))
                    .foregroundStyle(theme.inkTertiary)
                    .lineLimit(2)
            }
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(theme.canvas)
            .clipShape(RoundedRectangle(cornerRadius: 8))
            .overlay(RoundedRectangle(cornerRadius: 8).stroke(theme.hairline, lineWidth: 1))
            .padding(12)
        }
    }

    // MARK: - Top Command Bar

    private func topCommandBar(theme: TroveMacTheme) -> some View {
        HStack(spacing: 12) {
            Text(store.selection.rawValue)
                .font(theme.serifDisplay(20))
                .foregroundStyle(theme.ink)

            Spacer()

            Button {
                store.isSpotlightPresented = true
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass")
                        .font(.system(size: 12))
                    Text("Search & Recall…")
                        .font(theme.sansBody(12.5))
                    Spacer(minLength: 28)
                    Text("⌘K")
                        .font(theme.monoMeta(10.5))
                        .padding(.horizontal, 5)
                        .padding(.vertical, 2)
                        .background(theme.surfaceMuted)
                        .clipShape(RoundedRectangle(cornerRadius: 4))
                }
                .foregroundStyle(theme.inkSecondary)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .frame(width: 240)
                .background(theme.surface)
                .clipShape(RoundedRectangle(cornerRadius: 7))
                .overlay(RoundedRectangle(cornerRadius: 7).stroke(theme.hairline, lineWidth: 1))
            }
            .buttonStyle(.plain)

            Button {
                store.isQuickCapturePresented = true
            } label: {
                Label("Remember", systemImage: "plus")
                    .font(theme.sansHeading(12.5))
            }
            .buttonStyle(.borderedProminent)
            .tint(theme.cobalt)

            Button {
                store.toggleAppearance()
            } label: {
                Image(systemName: store.appearanceMode == .paperLight ? "moon.fill" : "sun.max.fill")
                    .foregroundStyle(theme.inkSecondary)
                    .frame(width: 28, height: 28)
                    .background(theme.surface)
                    .clipShape(RoundedRectangle(cornerRadius: 7))
                    .overlay(RoundedRectangle(cornerRadius: 7).stroke(theme.hairline, lineWidth: 1))
            }
            .buttonStyle(.plain)
            .help("Toggle Paper-Light / Obsidian-Night")
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 12)
        .background(theme.canvas)
    }

    // MARK: - Memory Stream View

    private func memoryStreamView(theme: TroveMacTheme) -> some View {
        let filtered = store.graph.nodes.filter { node in
            if let cls = streamFilterClass, node.memoryClass != cls { return false }
            let q = streamQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            if !q.isEmpty {
                let hay = "\(node.title) \(node.content) \(node.tags.joined(separator: " "))".lowercased()
                return hay.contains(q)
            }
            return true
        }

        return VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 8) {
                TextField("Filter memories by title, tag, or content…", text: $streamQuery)
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 340)

                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        filterChip(title: "All", active: streamFilterClass == nil, theme: theme) {
                            streamFilterClass = nil
                        }
                        ForEach(MemoryClass.allCases, id: \.self) { cls in
                            filterChip(title: cls.displayName, active: streamFilterClass == cls, theme: theme) {
                                streamFilterClass = streamFilterClass == cls ? nil : cls
                            }
                        }
                    }
                }
            }
            .padding(.horizontal, 20)
            .padding(.top, 16)

            ScrollView {
                LazyVStack(spacing: 10) {
                    ForEach(filtered) { node in
                        EditorialCard(theme: theme, padding: 14) {
                            VStack(alignment: .leading, spacing: 8) {
                                HStack {
                                    EditorialPill(
                                        text: node.kind == .document ? "DOC" : node.memoryClass.rawValue.uppercased(),
                                        tint: theme.color(for: node.memoryClass),
                                        background: theme.surfaceMuted
                                    )
                                    Text(node.title)
                                        .font(theme.serifDisplay(17))
                                        .foregroundStyle(theme.ink)
                                    Spacer()
                                    if node.isSuperseded {
                                        EditorialPill(text: "SUPERSEDED", tint: theme.amber, background: theme.surfaceMuted)
                                    }
                                    Text("rev.\(node.revision)")
                                        .font(theme.monoMeta(11))
                                        .foregroundStyle(theme.inkTertiary)
                                }

                                Text(node.content)
                                    .font(theme.sansBody(13.5))
                                    .foregroundStyle(theme.inkSecondary)

                                HStack(spacing: 8) {
                                    ForEach(node.tags, id: \.self) { tag in
                                        Text("#\(tag)")
                                            .font(theme.monoMeta(11))
                                            .foregroundStyle(theme.cobalt)
                                    }
                                    Spacer()
                                    Text("conf \(Int(node.confidence * 100))% · \(node.namespace)")
                                        .font(theme.monoMeta(11))
                                        .foregroundStyle(theme.inkTertiary)
                                    Button("Forget") {
                                        Task { await store.forget(nodeId: node.id) }
                                    }
                                    .buttonStyle(.borderless)
                                    .font(theme.monoMeta(11))
                                    .foregroundStyle(theme.crimson)
                                }
                            }
                        }
                    }
                }
                .padding(.horizontal, 20)
                .padding(.bottom, 20)
            }
        }
    }

    private func filterChip(title: String, active: Bool, theme: TroveMacTheme, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(theme.monoMeta(11))
                .foregroundStyle(active ? Color.white : theme.inkSecondary)
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(active ? theme.cobalt : theme.surface)
                .clipShape(Capsule())
                .overlay(Capsule().stroke(active ? theme.cobalt : theme.hairline, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }

    // MARK: - Sync & Daemon View

    private func syncAndDaemonView(theme: TroveMacTheme) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                Text("Local Daemon & Remote Sync")
                    .font(theme.serifDisplay(26))
                    .foregroundStyle(theme.ink)

                EditorialCard(theme: theme) {
                    VStack(alignment: .leading, spacing: 12) {
                        HStack {
                            Text("EMBEDDED TROVE DAEMON")
                                .font(theme.monoMeta(11))
                                .foregroundStyle(theme.inkTertiary)
                            Spacer()
                            EditorialPill(text: store.daemon.state.rawValue, tint: theme.emerald, background: theme.surfaceMuted)
                        }
                        Text(store.daemon.lastLog)
                            .font(theme.sansBody(13))
                            .foregroundStyle(theme.inkSecondary)

                        HStack(spacing: 10) {
                            Button("Start / Reconnect :7370") {
                                Task { await store.daemon.startIfNeeded(client: store.client) }
                            }
                            .buttonStyle(.borderedProminent)
                            .tint(theme.cobalt)

                            Button("Stop Managed Daemon") {
                                store.daemon.stop()
                            }
                            .buttonStyle(.bordered)
                        }
                    }
                }

                EditorialCard(theme: theme) {
                    VStack(alignment: .leading, spacing: 12) {
                        Text("SERVER ENDPOINT & BEARER AUTH")
                            .font(theme.monoMeta(11))
                            .foregroundStyle(theme.inkTertiary)

                        TextField("http://127.0.0.1:7370", text: $store.serverURLString)
                            .textFieldStyle(.roundedBorder)
                            .font(theme.monoMeta(12.5))

                        SecureField("Optional Bearer token for LAN / Tailscale", text: $store.bearerToken)
                            .textFieldStyle(.roundedBorder)

                        HStack {
                            Button("Save & Sync Delta") {
                                Task { await store.applyServerConfiguration() }
                            }
                            .buttonStyle(.borderedProminent)
                            .tint(theme.cobalt)

                            Spacer()
                            Text("Sync Cursor #\(store.lastSyncCursor)")
                                .font(theme.monoMeta(11.5))
                                .foregroundStyle(theme.inkTertiary)
                        }
                    }
                }
            }
            .padding(24)
            .frame(maxWidth: 760, alignment: .leading)
        }
    }
}

// MARK: - Cmd+K Spotlight Recall Sheet

struct SpotlightRecallSheet: View {
    @Bindable var store: TroveStoreModel
    @Environment(\.dismiss) private var dismiss
    @State private var query: String = ""

    var body: some View {
        let theme = store.theme
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Image(systemName: "sparkle.magnifyingglass")
                    .foregroundStyle(theme.cobalt)
                TextField("Instant hybrid search across facts, decisions, code, and docs…", text: $query)
                    .textFieldStyle(.plain)
                    .font(theme.sansBody(15))
                    .onChange(of: query) { _, newValue in
                        Task { await store.runSearch(query: newValue) }
                    }
                Button("Esc") { dismiss() }
                    .keyboardShortcut(.cancelAction)
                    .buttonStyle(.borderless)
                    .font(theme.monoMeta(11))
            }
            .padding(16)
            .background(theme.surface)

            Divider()

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 8) {
                    ForEach(store.searchResults) { hit in
                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Text(hit.node.title)
                                    .font(theme.sansHeading(13.5))
                                    .foregroundStyle(theme.ink)
                                Spacer()
                                Text(String(format: "BM25 %.2f · VEC %.2f · RRF %.3f", hit.bm25Score, hit.vectorScore, hit.rrfScore))
                                    .font(theme.monoMeta(10.5))
                                    .foregroundStyle(theme.cobalt)
                            }
                            Text(hit.snippet)
                                .font(theme.sansBody(12.5))
                                .foregroundStyle(theme.inkSecondary)
                                .lineLimit(2)
                        }
                        .padding(10)
                        .background(theme.canvas)
                        .clipShape(RoundedRectangle(cornerRadius: 7))
                        .overlay(RoundedRectangle(cornerRadius: 7).stroke(theme.hairline, lineWidth: 1))
                    }
                }
                .padding(14)
            }
        }
        .frame(width: 620, height: 420)
        .background(theme.canvas)
        .onAppear {
            Task { await store.runSearch(query: query) }
        }
    }
}

// MARK: - Quick Capture Modal

struct MacQuickCaptureSheet: View {
    @Bindable var store: TroveStoreModel
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    @State private var content = ""
    @State private var memoryClass: MemoryClass = .fact
    @State private var nodeKind: NodeKind = .memory
    @State private var tagsText = ""

    var body: some View {
        let theme = store.theme
        VStack(alignment: .leading, spacing: 14) {
            Text("Remember New Knowledge")
                .font(theme.serifDisplay(22))
                .foregroundStyle(theme.ink)

            HStack {
                Picker("Kind", selection: $nodeKind) {
                    Text("Memory Hexagon").tag(NodeKind.memory)
                    Text("Source Document").tag(NodeKind.document)
                }
                .pickerStyle(.segmented)

                Picker("Class", selection: $memoryClass) {
                    ForEach(MemoryClass.allCases, id: \.self) { cls in
                        Text(cls.displayName).tag(cls)
                    }
                }
            }

            TextField("Title", text: $title)
                .textFieldStyle(.roundedBorder)

            TextEditor(text: $content)
                .font(theme.sansBody(13.5))
                .frame(height: 130)
                .padding(6)
                .background(theme.surface)
                .clipShape(RoundedRectangle(cornerRadius: 8))
                .overlay(RoundedRectangle(cornerRadius: 8).stroke(theme.hairline, lineWidth: 1))

            TextField("Tags (comma separated, e.g. architecture, swift)", text: $tagsText)
                .textFieldStyle(.roundedBorder)

            HStack {
                Spacer()
                Button("Cancel") { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button("Save Memory") {
                    let tags = tagsText.split(separator: ",").map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
                    Task {
                        await store.remember(
                            title: title.isEmpty ? String(content.prefix(44)) : title,
                            content: content,
                            memoryClass: memoryClass,
                            kind: nodeKind,
                            tags: tags
                        )
                        dismiss()
                    }
                }
                .buttonStyle(.borderedProminent)
                .tint(theme.cobalt)
                .disabled(content.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding(20)
        .frame(width: 520)
        .background(theme.canvas)
    }
}

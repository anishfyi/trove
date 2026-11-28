import AppKit
import SwiftUI
import TroveKit

struct RecallWorkbenchView: View {
    @Bindable var store: TroveStoreModel
    @State private var query: String = "hybrid retrieval architecture"
    @State private var tokenBudget: Double = 1600
    @State private var copiedBanner: Bool = false

    var body: some View {
        let theme = store.theme

        VStack(alignment: .leading, spacing: 16) {
            // Query & Token Budget Controls
            EditorialCard(theme: theme) {
                VStack(alignment: .leading, spacing: 12) {
                    HStack(spacing: 10) {
                        TextField("Enter a prompt or question to assemble budgeted context…", text: $query)
                            .textFieldStyle(.roundedBorder)
                            .onSubmit {
                                Task { await store.runRecall(query: query, tokenBudget: Int(tokenBudget)) }
                            }

                        Button("Assemble Recall Pack") {
                            Task { await store.runRecall(query: query, tokenBudget: Int(tokenBudget)) }
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(theme.cobalt)
                    }

                    HStack(spacing: 16) {
                        Text("TOKEN BUDGET: \(Int(tokenBudget))")
                            .font(theme.monoMeta(11))
                            .foregroundStyle(theme.inkSecondary)
                        Slider(value: $tokenBudget, in: 300...4000, step: 100)
                            .frame(maxWidth: 280)
                        Spacer()
                        if let pack = store.lastRecall {
                            Text("USED \(pack.usedTokens)/\(pack.tokenBudget) TOKENS · \(String(format: "%.1fms", pack.latencyMs))")
                                .font(theme.monoMeta(11))
                                .foregroundStyle(theme.cobalt)
                        }
                    }
                }
            }
            .padding(.horizontal, 20)
            .padding(.top, 18)

            // Split Results: Ranked Hits with Score Bars + Copyable Context Pack Markdown
            HStack(alignment: .top, spacing: 16) {
                ScrollView {
                    LazyVStack(spacing: 10) {
                        ForEach(store.lastRecall?.hits ?? []) { hit in
                            EditorialCard(theme: theme, padding: 12) {
                                VStack(alignment: .leading, spacing: 8) {
                                    HStack {
                                        Text(hit.node.title)
                                            .font(theme.serifDisplay(16))
                                            .foregroundStyle(theme.ink)
                                        Spacer()
                                        EditorialPill(
                                            text: String(format: "RRF %.4f", hit.rrfScore),
                                            tint: theme.cobalt,
                                            background: theme.cobaltSoft
                                        )
                                    }

                                    Text(hit.snippet)
                                        .font(theme.sansBody(12.5))
                                        .foregroundStyle(theme.inkSecondary)

                                    HStack(spacing: 10) {
                                        scoreBar(label: "BM25", value: min(1.0, hit.bm25Score / 5.0), color: theme.cobalt, theme: theme)
                                        scoreBar(label: "VEC", value: hit.vectorScore, color: theme.violet, theme: theme)
                                        scoreBar(label: "GRAPH", value: hit.graphScore, color: theme.emerald, theme: theme)
                                        scoreBar(label: "REC", value: hit.recencyScore, color: theme.amber, theme: theme)
                                    }
                                }
                            }
                        }
                    }
                }
                .frame(maxWidth: .infinity)

                // Context Pack Markdown Preview
                EditorialCard(theme: theme) {
                    VStack(alignment: .leading, spacing: 10) {
                        HStack {
                            Text("PACKED CONTEXT MARKDOWN")
                                .font(theme.monoMeta(10.5))
                                .foregroundStyle(theme.inkTertiary)
                            Spacer()
                            Button(copiedBanner ? "Copied!" : "Copy Pack") {
                                if let md = store.lastRecall?.contextMarkdown {
                                    NSPasteboard.general.clearContents()
                                    NSPasteboard.general.setString(md, forType: .string)
                                    copiedBanner = true
                                    Task {
                                        try? await Task.sleep(for: .seconds(1.5))
                                        copiedBanner = false
                                    }
                                }
                            }
                            .buttonStyle(.bordered)
                            .font(theme.monoMeta(11))
                        }

                        ScrollView {
                            Text(store.lastRecall?.contextMarkdown ?? "Run a recall query to inspect the token-budgeted context bundle.")
                                .font(theme.monoMeta(11.5))
                                .foregroundStyle(theme.inkSecondary)
                                .textSelection(.enabled)
                                .frame(maxWidth: .infinity, alignment: .leading)
                        }
                    }
                }
                .frame(width: 400)
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 20)
        }
        .onAppear {
            if store.lastRecall == nil {
                Task { await store.runRecall(query: query, tokenBudget: Int(tokenBudget)) }
            }
        }
    }

    private func scoreBar(label: String, value: Double, color: Color, theme: TroveMacTheme) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(label)
                .font(theme.monoMeta(9))
                .foregroundStyle(theme.inkTertiary)
            GeometryReader { geo in
                ZStack(alignment: .leading) {
                    Capsule().fill(theme.surfaceMuted)
                    Capsule().fill(color).frame(width: geo.size.width * CGFloat(max(0.04, min(1.0, value))))
                }
            }
            .frame(height: 5)
        }
    }
}

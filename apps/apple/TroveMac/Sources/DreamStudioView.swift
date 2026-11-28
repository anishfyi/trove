import SwiftUI
import TroveKit

struct DreamStudioView: View {
    @Bindable var store: TroveStoreModel
    @State private var dryRun: Bool = false

    var body: some View {
        let theme = store.theme

        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                HStack(alignment: .center) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Dreaming Consolidation Studio")
                            .font(theme.serifDisplay(28))
                            .foregroundStyle(theme.ink)
                        Text("Sweep Ebbinghaus decay, merge near-duplicates, expire stale records, and review synthesized derivations.")
                            .font(theme.sansBody(13.5))
                            .foregroundStyle(theme.inkSecondary)
                    }
                    Spacer()

                    Toggle("Dry Run", isOn: $dryRun)
                        .toggleStyle(.checkbox)
                        .font(theme.monoMeta(11.5))

                    Button {
                        Task { await store.runDream(dryRun: dryRun) }
                    } label: {
                        Label("Run Dream Sweep", systemImage: "moon.stars.fill")
                            .font(theme.sansHeading(13))
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(theme.violet)
                }

                if let report = store.lastDreamReport {
                    // Consolidation Telemetry Plate
                    HStack(spacing: 12) {
                        metricTile(title: "SCANNED", value: "\(report.nodesScanned)", tint: theme.ink, theme: theme)
                        metricTile(title: "DUPLICATES MERGED", value: "\(report.duplicatesMerged)", tint: theme.cobalt, theme: theme)
                        metricTile(title: "DECAYED", value: "\(report.decayedCount)", tint: theme.amber, theme: theme)
                        metricTile(title: "EXPIRED", value: "\(report.expiredCount)", tint: theme.crimson, theme: theme)
                        metricTile(title: "DERIVATIONS", value: "\(report.derivations.count)", tint: theme.violet, theme: theme)
                    }

                    Text("CANDIDATE DERIVATIONS")
                        .font(theme.monoMeta(11))
                        .foregroundStyle(theme.inkTertiary)

                    if report.derivations.isEmpty {
                        EditorialCard(theme: theme) {
                            Text("No new cluster derivations proposed in this sweep.")
                                .font(theme.sansBody(13))
                                .foregroundStyle(theme.inkSecondary)
                        }
                    } else {
                        ForEach(report.derivations) { item in
                            EditorialCard(theme: theme) {
                                VStack(alignment: .leading, spacing: 10) {
                                    HStack {
                                        EditorialPill(text: item.memoryClass.rawValue.uppercased(), tint: theme.violet, background: theme.violetSoft)
                                        Text(item.title)
                                            .font(theme.serifDisplay(17))
                                            .foregroundStyle(theme.ink)
                                        Spacer()
                                        EditorialPill(
                                            text: item.decision.rawValue.uppercased(),
                                            tint: item.decision == .approved ? theme.emerald : (item.decision == .declined ? theme.crimson : theme.amber),
                                            background: theme.surfaceMuted
                                        )
                                    }

                                    Text(item.content)
                                        .font(theme.sansBody(13))
                                        .foregroundStyle(theme.inkSecondary)

                                    HStack {
                                        Text("Derived from \(item.sourceNodeIds.count) nodes · confidence \(Int(item.confidence * 100))%")
                                            .font(theme.monoMeta(11))
                                            .foregroundStyle(theme.inkTertiary)
                                        Spacer()
                                        if item.decision == .pending {
                                            Button("Decline") {
                                                Task { await store.resolveDerivation(id: item.id, approve: false) }
                                            }
                                            .buttonStyle(.bordered)
                                            Button("Approve & Link") {
                                                Task { await store.resolveDerivation(id: item.id, approve: true) }
                                            }
                                            .buttonStyle(.borderedProminent)
                                            .tint(theme.violet)
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    EditorialCard(theme: theme) {
                        VStack(alignment: .leading, spacing: 8) {
                            Text("No Dream Sweep Run Yet")
                                .font(theme.serifDisplay(18))
                                .foregroundStyle(theme.ink)
                            Text("Click \"Run Dream Sweep\" to consolidate clusters, prune expired nodes, and generate new semantic derivations.")
                                .font(theme.sansBody(13))
                                .foregroundStyle(theme.inkSecondary)
                        }
                    }
                }
            }
            .padding(24)
        }
    }

    private func metricTile(title: String, value: String, tint: Color, theme: TroveMacTheme) -> some View {
        EditorialCard(theme: theme, padding: 14) {
            VStack(alignment: .leading, spacing: 6) {
                Text(title)
                    .font(theme.monoMeta(9.5))
                    .foregroundStyle(theme.inkTertiary)
                Text(value)
                    .font(theme.serifDisplay(26))
                    .foregroundStyle(tint)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

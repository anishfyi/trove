import SwiftUI
import TroveKit

struct ProfileBrainView: View {
    @Bindable var store: TroveStoreModel

    var body: some View {
        let theme = store.theme
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                HStack(alignment: .firstTextBaseline) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Always-On Profile Brain")
                            .font(theme.serifDisplay(28))
                            .foregroundStyle(theme.ink)
                        Text("Durable static facts, live working context, and topical memory buckets synthesized continuously.")
                            .font(theme.sansBody(13.5))
                            .foregroundStyle(theme.inkSecondary)
                    }
                    Spacer()
                    Button("Refresh Profile") {
                        Task { await store.refreshAll() }
                    }
                    .buttonStyle(.bordered)
                }

                // Asymmetric Editorial Bento Grid
                HStack(alignment: .top, spacing: 16) {
                    EditorialCard(theme: theme) {
                        VStack(alignment: .leading, spacing: 12) {
                            HStack {
                                Text("STATIC DURABLE FACTS")
                                    .font(theme.monoMeta(10.5))
                                    .foregroundStyle(theme.cobalt)
                                Spacer()
                                Text("\(store.profile.staticFacts.count)")
                                    .font(theme.monoMeta(11))
                                    .foregroundStyle(theme.inkTertiary)
                            }
                            ForEach(store.profile.staticFacts) { entry in
                                profileRow(entry: entry, theme: theme)
                            }
                        }
                    }
                    .frame(maxWidth: .infinity)

                    EditorialCard(theme: theme) {
                        VStack(alignment: .leading, spacing: 12) {
                            HStack {
                                Text("DYNAMIC WORKING CONTEXT")
                                    .font(theme.monoMeta(10.5))
                                    .foregroundStyle(theme.violet)
                                Spacer()
                                Text("\(store.profile.dynamicContext.count)")
                                    .font(theme.monoMeta(11))
                                    .foregroundStyle(theme.inkTertiary)
                            }
                            ForEach(store.profile.dynamicContext) { entry in
                                profileRow(entry: entry, theme: theme)
                            }
                        }
                    }
                    .frame(maxWidth: .infinity)
                }

                // Topical Buckets
                VStack(alignment: .leading, spacing: 10) {
                    Text("TOPICAL BUCKETS")
                        .font(theme.monoMeta(11))
                        .foregroundStyle(theme.inkTertiary)

                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 250), spacing: 14)], spacing: 14) {
                        ForEach(store.profile.buckets.keys.sorted(), id: \.self) { bucketKey in
                            let entries = store.profile.buckets[bucketKey] ?? []
                            EditorialCard(theme: theme, padding: 14) {
                                VStack(alignment: .leading, spacing: 8) {
                                    HStack {
                                        Text("#\(bucketKey)")
                                            .font(theme.monoMeta(12))
                                            .foregroundStyle(theme.cobalt)
                                        Spacer()
                                        EditorialPill(text: "\(entries.count)", tint: theme.inkSecondary, background: theme.surfaceMuted)
                                    }
                                    ForEach(entries.prefix(4)) { item in
                                        Text("• \(item.label)")
                                            .font(theme.sansBody(12.5))
                                            .foregroundStyle(theme.inkSecondary)
                                            .lineLimit(1)
                                    }
                                }
                            }
                        }
                    }
                }
            }
            .padding(24)
        }
    }

    private func profileRow(entry: ProfileEntry, theme: TroveMacTheme) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(entry.label)
                    .font(theme.sansHeading(13))
                    .foregroundStyle(theme.ink)
                Spacer()
                Text("\(Int(entry.confidence * 100))%")
                    .font(theme.monoMeta(10.5))
                    .foregroundStyle(theme.inkTertiary)
            }
            Text(entry.value)
                .font(theme.sansBody(12.5))
                .foregroundStyle(theme.inkSecondary)
                .lineLimit(3)
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(theme.canvas)
        .clipShape(RoundedRectangle(cornerRadius: 7))
        .overlay(RoundedRectangle(cornerRadius: 7).stroke(theme.hairline, lineWidth: 1))
    }
}

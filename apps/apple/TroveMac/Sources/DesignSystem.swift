import SwiftUI
import TroveKit

// MARK: - Color Hex Bridge

extension Color {
    init(troveHex: TroveColorHex) {
        self.init(
            .sRGB,
            red: troveHex.red,
            green: troveHex.green,
            blue: troveHex.blue,
            opacity: troveHex.alpha
        )
    }

    init(hex: String) {
        self.init(troveHex: TroveColorHex(hex))
    }
}

// MARK: - Editorial Paper-Light + Obsidian-Night SwiftUI Theme

struct TroveMacTheme: Sendable {
    let palette: TroveColorPalette

    init(mode: TroveAppearanceMode) {
        self.palette = TroveColorPalette.palette(for: mode)
    }

    var canvas: Color { Color(troveHex: palette.canvas) }
    var surface: Color { Color(troveHex: palette.surface) }
    var surfaceMuted: Color { Color(troveHex: palette.surfaceMuted) }
    var hairline: Color { Color(troveHex: palette.hairlineBorder) }
    var strongBorder: Color { Color(troveHex: palette.strongBorder) }
    var dotGrid: Color { Color(troveHex: palette.dotGrid) }
    var ink: Color { Color(troveHex: palette.ink) }
    var inkSecondary: Color { Color(troveHex: palette.inkSecondary) }
    var inkTertiary: Color { Color(troveHex: palette.inkTertiary) }
    var cobalt: Color { Color(troveHex: palette.cobalt) }
    var cobaltHover: Color { Color(troveHex: palette.cobaltHover) }
    var cobaltSoft: Color { Color(troveHex: palette.cobaltSoft) }
    var violet: Color { Color(troveHex: palette.dreamingViolet) }
    var violetSoft: Color { Color(troveHex: palette.dreamingVioletSoft) }
    var emerald: Color { Color(troveHex: palette.emerald) }
    var amber: Color { Color(troveHex: palette.amber) }
    var crimson: Color { Color(troveHex: palette.crimson) }

    func color(for memoryClass: MemoryClass) -> Color {
        Color(troveHex: palette.color(for: memoryClass))
    }

    func color(for edgeKind: EdgeKind) -> Color {
        Color(troveHex: palette.color(for: edgeKind))
    }

    // Editorial Typography Helpers (Newsreader/New York Serif + Geist/System Sans + Geist Mono)
    func serifDisplay(_ size: CGFloat = 28) -> Font {
        .system(size: size, weight: .medium, design: .serif)
    }

    func sansHeading(_ size: CGFloat = 15) -> Font {
        .system(size: size, weight: .semibold, design: .default)
    }

    func sansBody(_ size: CGFloat = 13.5) -> Font {
        .system(size: size, weight: .regular, design: .default)
    }

    func monoMeta(_ size: CGFloat = 11.5) -> Font {
        .system(size: size, weight: .medium, design: .monospaced)
    }
}

// MARK: - Editorial Components

struct EditorialCard<Content: View>: View {
    let theme: TroveMacTheme
    var padding: CGFloat = 16
    @ViewBuilder let content: () -> Content

    var body: some View {
        content()
            .padding(padding)
            .background(theme.surface)
            .clipShape(RoundedRectangle(cornerRadius: TroveLayoutMetrics.cornerRadiusCard, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: TroveLayoutMetrics.cornerRadiusCard, style: .continuous)
                    .strokeBorder(theme.hairline, lineWidth: TroveLayoutMetrics.hairlineWidth)
            )
    }
}

struct EditorialPill: View {
    let text: String
    let tint: Color
    let background: Color

    var body: some View {
        Text(text)
            .font(.system(size: 11, weight: .medium, design: .monospaced))
            .foregroundStyle(tint)
            .padding(.horizontal, 8)
            .padding(.vertical, 3)
            .background(background)
            .clipShape(Capsule())
    }
}

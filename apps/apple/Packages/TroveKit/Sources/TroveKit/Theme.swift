import Foundation

/// Cross-platform RGBA color token encoded as a canonical uppercase hex string (`#RRGGBB` or `#RRGGBBAA`).
public struct TroveColorHex: Codable, Sendable, Equatable, Hashable {
    public let hex: String
    public let red: Double
    public let green: Double
    public let blue: Double
    public let alpha: Double

    public init(_ hex: String) {
        let cleaned = hex.trimmingCharacters(in: .whitespacesAndNewlines)
            .replacingOccurrences(of: "#", with: "")
            .uppercased()
        var value: UInt64 = 0
        Scanner(string: cleaned).scanHexInt64(&value)

        if cleaned.count == 8 {
            self.hex = "#\(cleaned)"
            self.red = Double((value >> 24) & 0xFF) / 255.0
            self.green = Double((value >> 16) & 0xFF) / 255.0
            self.blue = Double((value >> 8) & 0xFF) / 255.0
            self.alpha = Double(value & 0xFF) / 255.0
        } else if cleaned.count == 6 {
            self.hex = "#\(cleaned)"
            self.red = Double((value >> 16) & 0xFF) / 255.0
            self.green = Double((value >> 8) & 0xFF) / 255.0
            self.blue = Double(value & 0xFF) / 255.0
            self.alpha = 1.0
        } else {
            self.hex = "#091120"
            self.red = 9.0 / 255.0
            self.green = 17.0 / 255.0
            self.blue = 32.0 / 255.0
            self.alpha = 1.0
        }
    }
}

/// Editorial Paper-Light and Obsidian-Night theme modes.
public enum TroveAppearanceMode: String, Codable, Sendable, CaseIterable {
    case paperLight = "paper_light"
    case obsidianNight = "obsidian_night"
}

/// Semantic color palette matching Trove's Supermemory.ai-inspired editorial visual system.
public struct TroveColorPalette: Sendable, Equatable {
    public let mode: TroveAppearanceMode

    // Canvas & surfaces
    public let canvas: TroveColorHex
    public let surface: TroveColorHex
    public let surfaceMuted: TroveColorHex
    public let hairlineBorder: TroveColorHex
    public let strongBorder: TroveColorHex
    public let dotGrid: TroveColorHex

    // Ink hierarchy
    public let ink: TroveColorHex
    public let inkSecondary: TroveColorHex
    public let inkTertiary: TroveColorHex

    // Signature accents
    public let cobalt: TroveColorHex
    public let cobaltHover: TroveColorHex
    public let cobaltSoft: TroveColorHex
    public let dreamingViolet: TroveColorHex
    public let dreamingVioletSoft: TroveColorHex

    // Status & graph semantics
    public let emerald: TroveColorHex
    public let amber: TroveColorHex
    public let crimson: TroveColorHex

    /// Editorial Paper-Light palette (`#FFFFFF` / `#F7F7F8`, ink `#091120`, cobalt `#175CD4`, violet `#734FDE`).
    public static let paperLight = TroveColorPalette(
        mode: .paperLight,
        canvas: TroveColorHex("#FFFFFF"),
        surface: TroveColorHex("#F7F7F8"),
        surfaceMuted: TroveColorHex("#EFF1F5"),
        hairlineBorder: TroveColorHex("#E5E7EE"),
        strongBorder: TroveColorHex("#CBD1DE"),
        dotGrid: TroveColorHex("#D5DBE7"),
        ink: TroveColorHex("#091120"),
        inkSecondary: TroveColorHex("#465168"),
        inkTertiary: TroveColorHex("#6E7A91"),
        cobalt: TroveColorHex("#175CD4"),
        cobaltHover: TroveColorHex("#1148F7"),
        cobaltSoft: TroveColorHex("#EAF1FF"),
        dreamingViolet: TroveColorHex("#734FDE"),
        dreamingVioletSoft: TroveColorHex("#F1ECFF"),
        emerald: TroveColorHex("#0F8A5F"),
        amber: TroveColorHex("#C47A08"),
        crimson: TroveColorHex("#C92A3E")
    )

    /// Obsidian-Night palette (`#050608` canvas, `#0D0F13` surface, luminous cobalt & dreaming violet).
    public static let obsidianNight = TroveColorPalette(
        mode: .obsidianNight,
        canvas: TroveColorHex("#050608"),
        surface: TroveColorHex("#0D0F13"),
        surfaceMuted: TroveColorHex("#141821"),
        hairlineBorder: TroveColorHex("#1F2430"),
        strongBorder: TroveColorHex("#2F3748"),
        dotGrid: TroveColorHex("#222836"),
        ink: TroveColorHex("#F5F7FB"),
        inkSecondary: TroveColorHex("#A3AEBF"),
        inkTertiary: TroveColorHex("#6C778D"),
        cobalt: TroveColorHex("#175CD4"),
        cobaltHover: TroveColorHex("#1148F7"),
        cobaltSoft: TroveColorHex("#132347"),
        dreamingViolet: TroveColorHex("#734FDE"),
        dreamingVioletSoft: TroveColorHex("#21193B"),
        emerald: TroveColorHex("#2CC58C"),
        amber: TroveColorHex("#F0B429"),
        crimson: TroveColorHex("#F05252")
    )

    public static func palette(for mode: TroveAppearanceMode) -> TroveColorPalette {
        switch mode {
        case .paperLight: return .paperLight
        case .obsidianNight: return .obsidianNight
        }
    }

    public func color(for memoryClass: MemoryClass) -> TroveColorHex {
        switch memoryClass {
        case .fact: return cobalt
        case .preference: return dreamingViolet
        case .episode: return emerald
        case .decision: return cobaltHover
        case .convention: return inkSecondary
        case .gotcha: return amber
        case .reference: return ink
        }
    }

    public func color(for edgeKind: EdgeKind) -> TroveColorHex {
        switch edgeKind {
        case .updates: return cobalt
        case .extends: return emerald
        case .derives: return dreamingViolet
        case .references: return inkTertiary
        case .contradicts: return crimson
        case .dependsOn: return amber
        case .contains: return strongBorder
        }
    }
}

/// Editorial typography family and scale tokens (Newsreader Serif + Geist Sans + Geist Mono).
public enum TroveFontFamily: String, Codable, Sendable {
    case serif = "Newsreader"
    case sans = "Geist"
    case mono = "Geist Mono"
}

public struct TroveTextStyle: Sendable, Equatable {
    public let family: TroveFontFamily
    public let size: Double
    public let lineHeight: Double
    public let tracking: Double
    public let weight: Int

    public init(family: TroveFontFamily, size: Double, lineHeight: Double, tracking: Double = 0, weight: Int = 400) {
        self.family = family
        self.size = size
        self.lineHeight = lineHeight
        self.tracking = tracking
        self.weight = weight
    }
}

public enum TroveTypography {
    public static let heroDisplay = TroveTextStyle(family: .serif, size: 40, lineHeight: 46, tracking: -0.8, weight: 500)
    public static let sectionTitle = TroveTextStyle(family: .serif, size: 28, lineHeight: 34, tracking: -0.4, weight: 500)
    public static let cardHeadline = TroveTextStyle(family: .serif, size: 20, lineHeight: 26, tracking: -0.2, weight: 500)
    public static let uiHeading = TroveTextStyle(family: .sans, size: 16, lineHeight: 22, tracking: -0.1, weight: 600)
    public static let body = TroveTextStyle(family: .sans, size: 14, lineHeight: 21, tracking: 0, weight: 400)
    public static let caption = TroveTextStyle(family: .sans, size: 12, lineHeight: 16, tracking: 0.1, weight: 500)
    public static let monoMetric = TroveTextStyle(family: .mono, size: 13, lineHeight: 18, tracking: 0.2, weight: 500)
    public static let monoEyebrow = TroveTextStyle(family: .mono, size: 11, lineHeight: 14, tracking: 0.9, weight: 600)
}

public enum TroveLayoutMetrics {
    public static let hairlineWidth: Double = 1.0
    public static let cornerRadiusCompact: Double = 6.0
    public static let cornerRadiusCard: Double = 10.0
    public static let railWidth: Double = 228.0
    public static let inspectorWidth: Double = 320.0
}

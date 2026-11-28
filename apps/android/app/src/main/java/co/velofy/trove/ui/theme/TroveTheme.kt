package co.velofy.trove.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import co.velofy.trove.data.EdgeKind
import co.velofy.trove.data.MemoryClass

@Immutable
data class TrovePalette(
    val isDark: Boolean,
    val bg: Color,
    val surface: Color,
    val surfaceElevated: Color,
    val ink: Color,
    val inkSecondary: Color,
    val inkMuted: Color,
    val hairline: Color,
    val cobalt: Color,
    val cobaltHover: Color,
    val cobaltTint: Color,
    val dreamingViolet: Color,
    val dreamingVioletTint: Color,
    val ok: Color,
    val okTint: Color,
    val err: Color,
    val errTint: Color,
    val slate: Color,
    val amber: Color,
    val dotGrid: Color
)

val PaperLightPalette = TrovePalette(
    isDark = false,
    bg = Color(0xFFFFFFFF),
    surface = Color(0xFFF7F7F8),
    surfaceElevated = Color(0xFFF0F1F4),
    ink = Color(0xFF091120),
    inkSecondary = Color(0xFF3E4859),
    inkMuted = Color(0xFF6B7280),
    hairline = Color(0xFFEDEDED),
    cobalt = Color(0xFF175CD4),
    cobaltHover = Color(0xFF1148F7),
    cobaltTint = Color(0xFFEAF1FE),
    dreamingViolet = Color(0xFF734FDE),
    dreamingVioletTint = Color(0xFFF2EEFC),
    ok = Color(0xFF187A44),
    okTint = Color(0xFFE8F6EE),
    err = Color(0xFFB82929),
    errTint = Color(0xFFFCECEC),
    slate = Color(0xFF64748B),
    amber = Color(0xFFB45309),
    dotGrid = Color(0xFFD6DBE4)
)

val ObsidianNightPalette = TrovePalette(
    isDark = true,
    bg = Color(0xFF050608),
    surface = Color(0xFF0D0F13),
    surfaceElevated = Color(0xFF151921),
    ink = Color(0xFFFFFFFF),
    inkSecondary = Color(0xFFCBD5E1),
    inkMuted = Color(0xFF8A94A6),
    hairline = Color(0xFF1F2430),
    cobalt = Color(0xFF8AB4FF),
    cobaltHover = Color(0xFFA8C7FF),
    cobaltTint = Color(0xFF13223D),
    dreamingViolet = Color(0xFFA78BFA),
    dreamingVioletTint = Color(0xFF211738),
    ok = Color(0xFF34D399),
    okTint = Color(0xFF0D2A20),
    err = Color(0xFFF87171),
    errTint = Color(0xFF331518),
    slate = Color(0xFF94A3B8),
    amber = Color(0xFFFBBF24),
    dotGrid = Color(0xFF232A38)
)

val LocalTrovePalette = staticCompositionLocalOf { PaperLightPalette }

private val TroveLightColorScheme = lightColorScheme(
    primary = PaperLightPalette.cobalt,
    onPrimary = Color.White,
    primaryContainer = PaperLightPalette.cobaltTint,
    onPrimaryContainer = PaperLightPalette.cobalt,
    secondary = PaperLightPalette.dreamingViolet,
    onSecondary = Color.White,
    secondaryContainer = PaperLightPalette.dreamingVioletTint,
    onSecondaryContainer = PaperLightPalette.dreamingViolet,
    tertiary = PaperLightPalette.ok,
    onTertiary = Color.White,
    background = PaperLightPalette.bg,
    onBackground = PaperLightPalette.ink,
    surface = PaperLightPalette.surface,
    onSurface = PaperLightPalette.ink,
    surfaceVariant = PaperLightPalette.surfaceElevated,
    onSurfaceVariant = PaperLightPalette.inkSecondary,
    outline = PaperLightPalette.hairline,
    outlineVariant = PaperLightPalette.hairline,
    error = PaperLightPalette.err,
    onError = Color.White,
    errorContainer = PaperLightPalette.errTint,
    onErrorContainer = PaperLightPalette.err
)

private val TroveDarkColorScheme = darkColorScheme(
    primary = ObsidianNightPalette.cobalt,
    onPrimary = Color(0xFF061530),
    primaryContainer = ObsidianNightPalette.cobaltTint,
    onPrimaryContainer = ObsidianNightPalette.cobalt,
    secondary = ObsidianNightPalette.dreamingViolet,
    onSecondary = Color(0xFF170B33),
    secondaryContainer = ObsidianNightPalette.dreamingVioletTint,
    onSecondaryContainer = ObsidianNightPalette.dreamingViolet,
    tertiary = ObsidianNightPalette.ok,
    onTertiary = Color(0xFF042218),
    background = ObsidianNightPalette.bg,
    onBackground = ObsidianNightPalette.ink,
    surface = ObsidianNightPalette.surface,
    onSurface = ObsidianNightPalette.ink,
    surfaceVariant = ObsidianNightPalette.surfaceElevated,
    onSurfaceVariant = ObsidianNightPalette.inkSecondary,
    outline = ObsidianNightPalette.hairline,
    outlineVariant = ObsidianNightPalette.hairline,
    error = ObsidianNightPalette.err,
    onError = Color(0xFF2D0707),
    errorContainer = ObsidianNightPalette.errTint,
    onErrorContainer = ObsidianNightPalette.err
)

/**
 * Supermemory.ai-inspired editorial typography:
 * - Serif for headlines & section titles
 * - Sans-serif for clean high-legibility prose & controls
 * - Monospace for RRF scores, badges, timestamps, and graph metadata
 */
val TroveTypography = Typography(
    displayLarge = TextStyle(
        fontFamily = FontFamily.Serif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 32.sp,
        lineHeight = 38.sp,
        letterSpacing = (-0.5).sp
    ),
    headlineLarge = TextStyle(
        fontFamily = FontFamily.Serif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 26.sp,
        lineHeight = 32.sp,
        letterSpacing = (-0.3).sp
    ),
    headlineMedium = TextStyle(
        fontFamily = FontFamily.Serif,
        fontWeight = FontWeight.Medium,
        fontSize = 21.sp,
        lineHeight = 27.sp,
        letterSpacing = (-0.2).sp
    ),
    titleLarge = TextStyle(
        fontFamily = FontFamily.Serif,
        fontWeight = FontWeight.Medium,
        fontSize = 18.sp,
        lineHeight = 24.sp
    ),
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 15.sp,
        lineHeight = 21.sp,
        letterSpacing = 0.sp
    ),
    titleSmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 13.sp,
        lineHeight = 18.sp
    ),
    bodyLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 15.sp,
        lineHeight = 22.sp
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 14.sp,
        lineHeight = 20.sp
    ),
    bodySmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 12.sp,
        lineHeight = 17.sp
    ),
    labelLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 13.sp,
        lineHeight = 18.sp,
        letterSpacing = 0.1.sp
    ),
    labelMedium = TextStyle(
        fontFamily = FontFamily.Monospace,
        fontWeight = FontWeight.Medium,
        fontSize = 11.sp,
        lineHeight = 15.sp,
        letterSpacing = 0.2.sp
    ),
    labelSmall = TextStyle(
        fontFamily = FontFamily.Monospace,
        fontWeight = FontWeight.Normal,
        fontSize = 10.sp,
        lineHeight = 14.sp,
        letterSpacing = 0.3.sp
    )
)

object TroveTheme {
    val palette: TrovePalette
        @Composable
        @ReadOnlyComposable
        get() = LocalTrovePalette.current
}

@Composable
fun TroveTheme(
    darkTheme: Boolean = false,
    content: @Composable () -> Unit
) {
    val palette = if (darkTheme) ObsidianNightPalette else PaperLightPalette
    val colorScheme = if (darkTheme) TroveDarkColorScheme else TroveLightColorScheme

    CompositionLocalProvider(LocalTrovePalette provides palette) {
        MaterialTheme(
            colorScheme = colorScheme,
            typography = TroveTypography,
            content = content
        )
    }
}

fun TrovePalette.colorFor(edgeKind: EdgeKind): Color = when (edgeKind) {
    EdgeKind.UPDATES -> cobalt
    EdgeKind.EXTENDS -> ok
    EdgeKind.DERIVES -> dreamingViolet
    EdgeKind.CONTRADICTS -> err
    EdgeKind.REFERENCES -> slate
}

fun TrovePalette.colorFor(memoryClass: MemoryClass): Color = when (memoryClass) {
    MemoryClass.FACT -> cobalt
    MemoryClass.PREFERENCE -> ok
    MemoryClass.DECISION -> cobaltHover
    MemoryClass.EVENT -> amber
    MemoryClass.CONCEPT -> slate
    MemoryClass.PROCEDURE -> ok
    MemoryClass.DOCUMENT -> ink
    MemoryClass.INFERRED -> dreamingViolet
}

fun formatRelativeTime(timestampMs: Long, nowMs: Long = System.currentTimeMillis()): String {
    val diffSec = ((nowMs - timestampMs).coerceAtLeast(0L)) / 1000L
    return when {
        diffSec < 60L -> "just now"
        diffSec < 3600L -> "${diffSec / 60L}m ago"
        diffSec < 86400L -> "${diffSec / 3600L}h ago"
        diffSec < 86400L * 30L -> "${diffSec / 86400L}d ago"
        else -> "${diffSec / (86400L * 30L)}mo ago"
    }
}

package com.cosmos.kt.ui.theme

import android.graphics.Bitmap
import android.graphics.Color as AndroidColor
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import com.cosmos.kt.R
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min

object CosmosColors {
    val BgBase = Color(0xFF090B10)
    val BgSurface = Color(0x10FFFFFF)       // 0xffffff10
    val BgSurfaceHover = Color(0x1EFFFFFF)  // 0xffffff1e
    val BgCard = Color(0x0AFFFFFF)          // 0xffffff0a
    val BgPill = Color(0x1AFFFFFF)          // 0xffffff1a
    val White = Color(0xFFFFFFFF)
    val TextPrimary = Color(0xFFF5F7FB)
    val TextSecondary = Color(0xFFC3C8D4)
    val TextMuted = Color(0xFF8D95A7)
    val TextDark = Color(0xFF0B0D11)
    val Heart = Color(0xFFFF4D6D)
    val Success = Color(0xFF4ADE80)
    val Danger = Color(0xFFF87171)
    val NavBg = Color(0xEB0A0B10)           // 0x0a0b10eb
    val MiniBg = Color(0xEB101219)          // 0x101219eb
    val IconTop = Color(0xD6EBF0F8)         // 0xebf0f8d6
    val PillText = Color(0xFFF7F9FC)
    val ModalBg = Color(0xF5141720)
}

val InterFont = FontFamily(
    Font(R.font.inter_regular, FontWeight.Normal),
    Font(R.font.inter_medium, FontWeight.Medium),
    Font(R.font.inter_semibold, FontWeight.SemiBold),
    Font(R.font.inter_bold, FontWeight.Bold),
    Font(R.font.inter_extrabold, FontWeight.ExtraBold),
)

data class VibePalette(
    // Royal indigo (#2b2593) & soft periwinkle (#aeaeff) matching PC `vibe.rs`
    val track: FloatArray = floatArrayOf(0.1686f, 0.1451f, 0.5765f),
    val lumen: FloatArray = floatArrayOf(0.6824f, 0.6824f, 1.0000f),
)

fun mixTint(rgb: FloatArray, mix: Float, baseR: Int, baseG: Int, baseB: Int, alpha: Int): Color {
    val r = (baseR * (1f - mix) + rgb[0] * 255f * mix).coerceIn(0f, 255f).toInt()
    val g = (baseG * (1f - mix) + rgb[1] * 255f * mix).coerceIn(0f, 255f).toInt()
    val b = (baseB * (1f - mix) + rgb[2] * 255f * mix).coerceIn(0f, 255f).toInt()
    return Color(red = r, green = g, blue = b, alpha = alpha)
}

fun extractPaletteFromBitmap(bmp: Bitmap): VibePalette {
    val scaled = Bitmap.createScaledBitmap(bmp, 24, 24, true)
    var sr = 0f; var sg = 0f; var sb = 0f; var sw = 0f
    var br = 0f; var bg = 0f; var bb = 0f; var bw = 0f
    for (y in 0 until 24) {
        for (x in 0 until 24) {
            val px = scaled.getPixel(x, y)
            val r = AndroidColor.red(px) / 255f
            val g = AndroidColor.green(px) / 255f
            val b = AndroidColor.blue(px) / 255f
            val mx = max(r, max(g, b))
            val mn = min(r, min(g, b))
            val sat = if (mx > 0.01f) (mx - mn) / mx else 0f
            val lum = 0.299f * r + 0.587f * g + 0.114f * b
            val w1 = (sat * sat + 0.04f) * (if (lum in 0.12f..0.92f) 1f else 0.25f)
            sr += r * w1; sg += g * w1; sb += b * w1; sw += w1
            val w2 = (1f - abs(lum - 0.55f)) * (sat + 0.1f)
            if (x >= 12) {
                br += r * w2; bg += g * w2; bb += b * w2; bw += w2
            }
        }
    }
    if (scaled !== bmp) scaled.recycle()
    fun boost(r: Float, g: Float, b: Float): FloatArray {
        val mx = max(r, max(g, b)).coerceAtLeast(0.001f)
        val mn = min(r, min(g, b))
        val avg = (r + g + b) / 3f
        var nr = avg + (r - avg) * 1.45f
        var ng = avg + (g - avg) * 1.45f
        var nb = avg + (b - avg) * 1.45f
        val lum = 0.299f * nr + 0.587f * ng + 0.114f * nb
        if (lum < 0.38f) {
            val s = 0.52f / lum.coerceAtLeast(0.12f)
            nr *= s; ng *= s; nb *= s
        }
        if (mx - mn < 0.08f) return floatArrayOf(0.22f, 0.72f, 0.98f)
        return floatArrayOf(nr.coerceIn(0.05f, 1f), ng.coerceIn(0.05f, 1f), nb.coerceIn(0.05f, 1f))
    }
    val track = if (sw > 0f) boost(sr / sw, sg / sw, sb / sw) else VibePalette().track
    val lumen = if (bw > 0f) boost(br / bw, bg / bw, bb / bw) else VibePalette().lumen
    return VibePalette(track = track, lumen = lumen)
}

fun formatTime(sec: Long): String {
    val s = sec.coerceAtLeast(0L)
    return "${s / 60}:${(s % 60).toString().padStart(2, '0')}"
}

fun formatTime(sec: Double): String =
    if (!sec.isFinite() || sec < 0.0) "0:00" else formatTime(floor(sec).toLong())

fun formatPlays(n: Long): String = when {
    n >= 1_000_000L -> String.format("%.1fM", n / 1_000_000.0)
    n >= 100_000L -> "${n / 1_000L}K"
    n >= 1_000L -> String.format("%.1fK", n / 1_000.0)
    else -> "$n"
}

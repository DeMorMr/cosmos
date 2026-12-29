package com.cosmos.kt.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.dp
import com.cosmos.kt.data.VibeStyle

private fun lucide(name: String, strokeWidth: Float = 2f, vararg paths: String): ImageVector {
    val b = ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f)
    paths.forEach { d ->
        b.addPath(
            pathData = PathParser().parsePathString(d).toNodes(),
            fill = null,
            stroke = SolidColor(Color.White),
            strokeLineWidth = strokeWidth,
            strokeLineCap = StrokeCap.Round,
            strokeLineJoin = StrokeJoin.Round,
        )
    }
    return b.build()
}

private fun lucideFilled(name: String, vararg paths: String): ImageVector {
    val b = ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f)
    paths.forEach { d ->
        b.addPath(
            pathData = PathParser().parsePathString(d).toNodes(),
            fill = SolidColor(Color.White),
            stroke = null,
        )
    }
    return b.build()
}

object CosmosIcons {
    val Home by lazy {
        lucide(
            "Home", 2f,
            "M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8",
            "M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
        )
    }
    val Search by lazy {
        lucide(
            "Search", 2f,
            "M11 3a8 8 0 1 0 0 16 8 8 0 1 0 0-16z",
            "M21 21l-4.3-4.3",
        )
    }
    val Heart by lazy {
        lucide(
            "Heart", 2f,
            "M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z",
        )
    }
    val HeartFilled by lazy {
        lucideFilled(
            "HeartFilled",
            "M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z",
        )
    }
    val Library by lazy {
        lucide("Library", 2f, "M16 6l4 14", "M12 6v14", "M8 8v12", "M4 4v16")
    }
    val Download by lazy {
        lucide(
            "Download", 2f,
            "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4",
            "M7 10l5 5 5-5",
            "M12 15V3",
        )
    }
    val Upload by lazy {
        lucide(
            "Upload", 2f,
            "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4",
            "M17 8l-5-5-5 5",
            "M12 3v12",
        )
    }
    val ImportIn by lazy {
        lucide(
            "ImportIn", 2f,
            "M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4",
            "M10 17l5-5-5-5",
            "M15 12H3",
        )
    }
    val Plus by lazy {
        lucide("Plus", 2.2f, "M5 12h14", "M12 5v14")
    }
    val CheckCircle by lazy {
        lucide(
            "CheckCircle", 2.2f,
            "M12 2a10 10 0 1 0 0 20 10 10 0 1 0 0-20z",
            "M9 12l2 2 4-4",
        )
    }
    val ExternalLink by lazy {
        lucide(
            "ExternalLink", 2f,
            "M15 3h6v6",
            "M10 14L21 3",
            "M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6",
        )
    }
    val Sliders by lazy {
        lucide(
            "Sliders", 2f,
            "M21 4h-7", "M10 4H3",
            "M21 12h-9", "M8 12H3",
            "M21 20h-5", "M12 20H3",
            "M14 2v4", "M8 10v4", "M16 18v4",
        )
    }
    val Settings by lazy {
        lucide(
            "Settings", 2f,
            "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z",
            "M12 9a3 3 0 1 0 0 6 3 3 0 1 0 0-6z",
        )
    }
    val History by lazy {
        lucide(
            "History", 2f,
            "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8",
            "M3 3v5h5",
            "M12 7v5l4 2",
        )
    }
    val Disc by lazy {
        lucide(
            "Disc", 2f,
            "M12 2a10 10 0 1 0 0 20 10 10 0 1 0 0-20z",
            "M6 12c0-1.7.7-3.2 1.8-4.2",
            "M12 10a2 2 0 1 0 0 4 2 2 0 1 0 0-4z",
            "M18 12c0 1.7-.7 3.2-1.8 4.2",
        )
    }
    val Radio by lazy {
        lucide(
            "Radio", 2f,
            "M4.9 19.1C1 15.2 1 8.8 4.9 4.9",
            "M7.8 16.2c-2.3-2.3-2.3-6.1 0-8.5",
            "M12 10a2 2 0 1 0 0 4 2 2 0 1 0 0-4z",
            "M16.2 7.8c2.3 2.3 2.3 6.1 0 8.5",
            "M19.1 4.9C23 8.8 23 15.1 19.1 19",
        )
    }
    val ArrowLeft by lazy {
        lucide("ArrowLeft", 2.2f, "M12 19l-7-7 7-7", "M19 12H5")
    }
    val Close by lazy {
        lucide("Close", 2.2f, "M18 6L6 18", "M6 6l12 12")
    }
    val RotateCcw by lazy {
        lucide(
            "RotateCcw", 2f,
            "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8",
            "M3 3v5h5",
        )
    }
    val SortDesc by lazy {
        lucide("SortDesc", 2f, "M3 16l4 4 4-4", "M7 20V4", "M11 4h10", "M11 8h7", "M11 12h4")
    }
    val Play by lazy { lucideFilled("Play", "M6 4l14 8-14 8V4z") }
    val Pause by lazy {
        lucideFilled(
            "Pause",
            "M6 4h4v16H6z",
            "M14 4h4v16h-4z",
        )
    }
    val SkipBack by lazy {
        lucide("SkipBack", 2f, "M19 20L9 12l10-8v16z", "M5 19V5")
    }
    val SkipForward by lazy {
        lucide("SkipForward", 2f, "M5 4l10 8-10 8V4z", "M19 5v14")
    }
    val Shuffle by lazy {
        lucide(
            "Shuffle", 2f,
            "M2 18h1.4c1.3 0 2.5-.6 3.3-1.7l6.1-8.6c.7-1.1 2-1.7 3.3-1.7H22",
            "M18 2l4 4-4 4",
            "M2 6h1.9c1.5 0 2.9.9 3.6 2.2",
            "M22 18h-5.9c-1.3 0-2.6-.7-3.3-1.8l-.5-.8",
            "M18 14l4 4-4 4",
        )
    }
    val Repeat by lazy {
        lucide(
            "Repeat", 2f,
            "M17 2l4 4-4 4",
            "M3 11v-1a4 4 0 0 1 4-4h14",
            "M7 22l-4-4 4-4",
            "M21 13v1a4 4 0 0 1-4 4H3",
        )
    }
    val Repeat1 by lazy {
        lucide(
            "Repeat1", 2f,
            "M17 2l4 4-4 4",
            "M3 11v-1a4 4 0 0 1 4-4h14",
            "M7 22l-4-4 4-4",
            "M21 13v1a4 4 0 0 1-4 4H3",
            "M11 10h1v4",
        )
    }
    // 6 Vibe Style Icons (exact order: Wind, Waves, Sparkles, Droplet, CloudFog, Infinity)
    val Wind by lazy {
        lucide(
            "Wind", 2f,
            "M17.7 7.7a2.5 2.5 0 1 1 1.8 4.3H2",
            "M9.6 4.6A2 2 0 1 1 11 8H2",
            "M12.6 19.4A2 2 0 1 0 14 16H2",
        )
    }
    val Waves by lazy {
        lucide(
            "Waves", 2f,
            "M2 6c.6.5 1.2 1 2.5 1C7 7 7 5 9.5 5c2.6 0 2.4 2 5 2 2.5 0 2.5-2 5-2 1.3 0 1.9.5 2.5 1",
            "M2 12c.6.5 1.2 1 2.5 1 2.5 0 2.5-2 5-2 2.6 0 2.4 2 5 2 2.5 0 2.5-2 5-2 1.3 0 1.9.5 2.5 1",
            "M2 18c.6.5 1.2 1 2.5 1 2.5 0 2.5-2 5-2 2.6 0 2.4 2 5 2 2.5 0 2.5-2 5-2 1.3 0 1.9.5 2.5 1",
        )
    }
    val Sparkles by lazy {
        lucide(
            "Sparkles", 2f,
            "M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z",
            "M20 3v4",
            "M22 5h-4",
        )
    }
    val Droplet by lazy {
        lucide(
            "Droplet", 2f,
            "M12 22a7 7 0 0 0 7-7c0-2-1-3.9-3-5.5s-3.5-4-4-6.5c-.5 2.5-2 4.9-4 6.5C6 11.1 5 13 5 15a7 7 0 0 0 7 7z",
        )
    }
    val CloudFog by lazy {
        lucide(
            "CloudFog", 2f,
            "M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242",
            "M16 17H7",
            "M17 21H9",
        )
    }
    val Infinity by lazy {
        lucide(
            "Infinity", 2f,
            "M12 12c-2-2.67-4-4-6-4a4 4 0 1 0 0 8c2 0 4-1.33 6-4Zm0 0c2 2.67 4 4 6 4a4 4 0 0 0 0-8c-2 0-4 1.33-6 4Z",
        )
    }

    fun forVibeStyle(style: VibeStyle): ImageVector = when (style) {
        VibeStyle.Silk -> Wind
        VibeStyle.Caustics -> Waves
        VibeStyle.Aurora -> Sparkles
        VibeStyle.Mercury -> Droplet
        VibeStyle.Nebula -> CloudFog
        VibeStyle.Drift -> Infinity
    }
}

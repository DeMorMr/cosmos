package com.cosmos.kt.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cosmos.kt.data.VibeStyle
import com.cosmos.kt.ui.components.ActionPill
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import com.cosmos.kt.ui.shader.VibeCardSurfaceOverlay
import com.cosmos.kt.ui.theme.CosmosColors
import com.cosmos.kt.ui.theme.CosmosIcons
import com.cosmos.kt.ui.theme.InterFont
import com.cosmos.kt.ui.theme.VibePalette

private val EQ_FREQS = listOf("32", "64", "125", "250", "500", "1K", "2K", "4K", "8K", "16K")

@Composable
fun EqualizerScreen(
    enabled: Boolean,
    bands: List<Float>,
    topPad: Dp,
    bottomPad: Dp,
    onToggleEnabled: () -> Unit,
    onBandChange: (Int, Float) -> Unit,
    onPanelBoundsChanged: (Rect) -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(start = 14.dp, end = 14.dp, top = topPad, bottom = bottomPad),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = "Эквалайзер",
                color = CosmosColors.White,
                fontFamily = InterFont,
                fontWeight = FontWeight.ExtraBold,
                fontSize = 28.sp,
            )
            ActionPill(
                label = if (enabled) "Вкл" else "Выкл",
                icon = CosmosIcons.Sliders,
                primary = enabled,
                onClick = onToggleEnabled,
            )
        }

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(18.dp))
                .onGloballyPositioned { coords ->
                    onPanelBoundsChanged(coords.boundsInRoot())
                },
        ) {
            VibeCardSurfaceOverlay(modifier = Modifier.matchParentSize())
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(Color(0x6B090B10))
                    .padding(16.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                EQ_FREQS.forEachIndexed { idx, freq ->
                    val v = bands.getOrElse(idx) { 0f }
                    val pct = ((v + 12f) / 24f).coerceIn(0f, 1f)
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Text(
                            text = if (v >= 0f) "+${v.toInt()}" else "${v.toInt()}",
                            color = CosmosColors.TextMuted,
                            fontFamily = InterFont,
                            fontSize = 10.sp,
                        )
                        Box(
                            modifier = Modifier
                                .width(24.dp)
                                .height(120.dp)
                                .pointerInput(idx) {
                                    detectTapGestures { offset ->
                                        val frac = (1f - offset.y / size.height).coerceIn(0f, 1f)
                                        onBandChange(idx, frac * 24f - 12f)
                                    }
                                }
                                .pointerInput(idx) {
                                    detectVerticalDragGestures { change, _ ->
                                        change.consume()
                                        val frac = (1f - change.position.y / size.height).coerceIn(0f, 1f)
                                        onBandChange(idx, frac * 24f - 12f)
                                    }
                                },
                            contentAlignment = Alignment.BottomCenter,
                        ) {
                            Box(
                                modifier = Modifier
                                    .width(6.dp)
                                    .fillMaxHeight()
                                    .clip(CircleShape)
                                    .background(Color(0x1FFFFFFF)),
                                contentAlignment = Alignment.BottomCenter,
                            ) {
                                Box(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .fillMaxHeight(pct)
                                        .clip(CircleShape)
                                        .background(if (enabled) CosmosColors.White else Color(0x66FFFFFF)),
                                )
                            }
                        }
                        Text(
                            text = freq,
                            color = CosmosColors.TextSecondary,
                            fontFamily = InterFont,
                            fontSize = 10.sp,
                        )
                    }
                }
            }
        }
    }
}

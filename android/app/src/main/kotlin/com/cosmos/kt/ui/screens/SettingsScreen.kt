package com.cosmos.kt.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cosmos.kt.data.VibeStyle
import com.cosmos.kt.ui.theme.CosmosColors
import com.cosmos.kt.ui.theme.InterFont

@Composable
fun SettingsScreen(
    vibeStyle: VibeStyle,
    quality: String,
    topPad: Dp,
    bottomPad: Dp,
    onQualityChange: (String) -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(start = 14.dp, end = 14.dp, top = topPad, bottom = bottomPad),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        Text(
            text = "Настройки",
            color = CosmosColors.White,
            fontFamily = InterFont,
            fontWeight = FontWeight.ExtraBold,
            fontSize = 28.sp,
        )

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(16.dp))
                .background(CosmosColors.BgSurface)
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(
                text = "Cosmos v1.0.0 · Android (Kotlin)",
                color = CosmosColors.White,
                fontFamily = InterFont,
                fontWeight = FontWeight.Bold,
                fontSize = 14.sp,
            )
            Text(
                text = "Jetpack Compose + Media3 + Rust core · GLES SurfaceView шейдеры",
                color = CosmosColors.TextSecondary,
                fontFamily = InterFont,
                fontSize = 12.5.sp,
            )
            Text(
                text = "Стиль: ${vibeStyle.key} · Качество: ${quality}k",
                color = CosmosColors.TextMuted,
                fontFamily = InterFont,
                fontSize = 12.sp,
            )
        }

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(16.dp))
                .background(CosmosColors.BgSurface)
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(
                text = "Качество загрузки MP3",
                color = CosmosColors.White,
                fontFamily = InterFont,
                fontWeight = FontWeight.SemiBold,
                fontSize = 13.5.sp,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf("128", "192", "320").forEach { q ->
                    val active = quality == q
                    Text(
                        text = "${q}k",
                        color = if (active) CosmosColors.TextDark else CosmosColors.White,
                        fontFamily = InterFont,
                        fontWeight = if (active) FontWeight.Bold else FontWeight.Medium,
                        fontSize = 12.5.sp,
                        modifier = Modifier
                            .clip(CircleShape)
                            .background(if (active) CosmosColors.White else CosmosColors.BgPill)
                            .clickable { onQualityChange(q) }
                            .padding(horizontal = 16.dp, vertical = 7.dp),
                    )
                }
            }
        }
    }
}

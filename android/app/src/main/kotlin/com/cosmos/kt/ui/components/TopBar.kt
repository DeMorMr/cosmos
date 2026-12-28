package com.cosmos.kt.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cosmos.kt.data.AppRoute
import com.cosmos.kt.ui.shader.CosmosStarAnimated
import com.cosmos.kt.ui.theme.*

@Composable
fun MobileTopBar(
    route: AppRoute,
    showBack: Boolean,
    safeTop: Dp,
    palette: VibePalette,
    isPlaying: Boolean,
    starVisible: Boolean = true,
    onSearch: () -> Unit,
    onHome: () -> Unit,
    onBack: () -> Unit,
    onEq: () -> Unit,
    onSettings: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val maskTop = mixTint(palette.track, 0.14f, 8, 9, 13, 240)
    val floatBg = mixTint(palette.track, 0.16f, 15, 17, 24, 224)
    val floatActive = mixTint(palette.track, 0.32f, 30, 34, 48, 240)
    val pillBg = mixTint(palette.track, 0.18f, 15, 17, 24, 230)

    val searchActive = route == AppRoute.Search
    val eqActive = route == AppRoute.Equalizer
    val settingsActive = route == AppRoute.Settings

    Box(modifier = modifier.fillMaxWidth()) {
        // Gradient mask extending 14dp past the topbar
        Box(
            modifier = Modifier
                .matchParentSize()
                .offset(y = 0.dp)
                .background(
                    Brush.verticalGradient(
                        colors = listOf(maskTop, maskTop.copy(alpha = 0.45f), Color.Transparent),
                    )
                )
        )
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 10.dp + safeTop, bottom = 12.dp, start = 14.dp, end = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            // Left: 36x36 Search circle
            Box(modifier = Modifier.width(78.dp), contentAlignment = Alignment.CenterStart) {
                Box(
                    modifier = Modifier
                        .size(36.dp)
                        .clip(CircleShape)
                        .background(if (searchActive) floatActive else floatBg)
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                            onClick = onSearch,
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = CosmosIcons.Search,
                        contentDescription = "Поиск",
                        tint = if (searchActive) CosmosColors.White else CosmosColors.IconTop,
                        modifier = Modifier.size(17.dp),
                    )
                }
            }

            // Center: Dynamic Island pill (cosmos OR Back)
            Row(
                modifier = Modifier
                    .height(36.dp)
                    .clip(CircleShape)
                    .background(pillBg)
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = if (showBack) onBack else onHome,
                    )
                    .padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(if (showBack) 7.dp else 8.dp),
            ) {
                if (showBack) {
                    Icon(
                        imageVector = CosmosIcons.ArrowLeft,
                        contentDescription = "Назад",
                        tint = CosmosColors.PillText,
                        modifier = Modifier.size(15.dp),
                    )
                    Text(
                        text = "Назад",
                        color = CosmosColors.PillText,
                        fontFamily = InterFont,
                        fontWeight = FontWeight.Bold,
                        fontSize = 14.sp,
                    )
                } else {
                    if (starVisible) {
                        CosmosStarAnimated(
                            isPlaying = isPlaying,
                            modifier = Modifier.size(18.dp),
                            color = CosmosColors.White,
                        )
                    } else {
                        Spacer(modifier = Modifier.size(18.dp))
                    }
                    Text(
                        text = "cosmos",
                        color = CosmosColors.PillText,
                        fontFamily = InterFont,
                        fontWeight = FontWeight.Bold,
                        fontSize = 14.sp,
                    )
                }
            }

            // Right: Equalizer + Settings (gap 6dp)
            Row(
                modifier = Modifier.width(78.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.End),
            ) {
                Box(
                    modifier = Modifier
                        .size(36.dp)
                        .clip(CircleShape)
                        .background(if (eqActive) floatActive else floatBg)
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                            onClick = onEq,
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = CosmosIcons.Sliders,
                        contentDescription = "Эквалайзер",
                        tint = if (eqActive) CosmosColors.White else CosmosColors.IconTop,
                        modifier = Modifier.size(17.dp),
                    )
                }
                Box(
                    modifier = Modifier
                        .size(36.dp)
                        .clip(CircleShape)
                        .background(if (settingsActive) floatActive else floatBg)
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                            onClick = onSettings,
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = CosmosIcons.Settings,
                        contentDescription = "Настройки",
                        tint = if (settingsActive) CosmosColors.White else CosmosColors.IconTop,
                        modifier = Modifier.size(17.dp),
                    )
                }
            }
        }
    }
}

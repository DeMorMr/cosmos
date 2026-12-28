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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cosmos.kt.data.AppRoute
import com.cosmos.kt.ui.theme.CosmosColors
import com.cosmos.kt.ui.theme.CosmosIcons
import com.cosmos.kt.ui.theme.InterFont

@Composable
fun MobileBottomNav(
    route: AppRoute,
    downloadCount: Int,
    safeBottom: Dp,
    onNavigate: (AppRoute) -> Unit,
    modifier: Modifier = Modifier,
) {
    val libActive = route == AppRoute.Library || route is AppRoute.Playlist || route == AppRoute.History

    Row(
        modifier = modifier
            .fillMaxWidth()
            .background(CosmosColors.NavBg)
            .padding(start = 6.dp, end = 6.dp, top = 6.dp, bottom = 10.dp + safeBottom),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        NavTabItem(
            label = "Главная",
            icon = CosmosIcons.Home,
            active = route == AppRoute.Home,
            badge = 0,
            onClick = { onNavigate(AppRoute.Home) },
            modifier = Modifier.weight(1f),
        )
        NavTabItem(
            label = "Любимые",
            icon = CosmosIcons.Heart,
            active = route == AppRoute.Likes,
            badge = 0,
            onClick = { onNavigate(AppRoute.Likes) },
            modifier = Modifier.weight(1f),
        )
        NavTabItem(
            label = "Загрузки",
            icon = CosmosIcons.Download,
            active = route == AppRoute.Downloads,
            badge = downloadCount,
            onClick = { onNavigate(AppRoute.Downloads) },
            modifier = Modifier.weight(1f),
        )
        NavTabItem(
            label = "Медиатека",
            icon = CosmosIcons.Library,
            active = libActive,
            badge = 0,
            onClick = { onNavigate(AppRoute.Library) },
            modifier = Modifier.weight(1f),
        )
    }
}

@Composable
private fun NavTabItem(
    label: String,
    icon: ImageVector,
    active: Boolean,
    badge: Int,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val tint = if (active) CosmosColors.White else CosmosColors.TextMuted
    Column(
        modifier = modifier
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = onClick,
            )
            .padding(vertical = 4.dp, horizontal = 2.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Box {
            Icon(
                imageVector = icon,
                contentDescription = label,
                tint = tint,
                modifier = Modifier.size(20.dp),
            )
            if (badge > 0) {
                Box(
                    modifier = Modifier
                        .align(Alignment.TopEnd)
                        .offset(x = 10.dp, y = (-4).dp)
                        .defaultMinSize(minWidth = 15.dp)
                        .height(15.dp)
                        .clip(CircleShape)
                        .background(Color(0x33FFFFFF))
                        .padding(horizontal = 4.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = "$badge",
                        color = CosmosColors.White,
                        fontFamily = InterFont,
                        fontWeight = FontWeight.Bold,
                        fontSize = 9.5.sp,
                    )
                }
            }
        }
        Text(
            text = label,
            color = tint,
            fontFamily = InterFont,
            fontWeight = FontWeight.SemiBold,
            fontSize = 10.sp,
            lineHeight = 12.sp,
            maxLines = 1,
        )
    }
}

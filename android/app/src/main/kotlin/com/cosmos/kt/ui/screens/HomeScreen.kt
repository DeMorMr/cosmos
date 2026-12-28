package com.cosmos.kt.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import com.cosmos.kt.data.HomeCollection
import com.cosmos.kt.data.HomeFeed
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

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(
    feed: HomeFeed?,
    loading: Boolean,
    error: String?,
    vibeStyle: VibeStyle,
    wavePlaying: Boolean,
    waveLoading: Boolean,
    topPad: Dp,
    bottomPad: Dp,
    onRefresh: () -> Unit,
    onToggleWave: () -> Unit,
    onSelectStyle: (VibeStyle) -> Unit,
    onOpenCollection: (Int) -> Unit,
    onHeroBoundsChanged: (Rect) -> Unit,
) {
    PullToRefreshBox(
        isRefreshing = loading && feed != null,
        onRefresh = onRefresh,
        modifier = Modifier.fillMaxSize(),
    ) {
        LazyVerticalGrid(
            columns = GridCells.Fixed(2),
            contentPadding = PaddingValues(
                start = 14.dp,
                end = 14.dp,
                top = topPad,
                bottom = bottomPad,
            ),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            // Hero card: exact min_h 174dp, rounded 20dp, 2x3 circular style grid
            item(span = { GridItemSpan(2) }, key = "hero") {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 174.dp)
                        .clip(RoundedCornerShape(20.dp))
                        .onGloballyPositioned { coords ->
                            onHeroBoundsChanged(coords.boundsInRoot())
                        },
                ) {
                    VibeCardSurfaceOverlay(modifier = Modifier.matchParentSize())
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(start = 18.dp, end = 14.dp, top = 20.dp, bottom = 20.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Column(
                            modifier = Modifier.weight(1f),
                            verticalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            Text(
                                text = "Моя волна",
                                color = CosmosColors.White,
                                fontFamily = InterFont,
                                fontWeight = FontWeight.ExtraBold,
                                fontSize = 32.sp,
                                lineHeight = 34.sp,
                            )
                            Row(
                                modifier = Modifier
                                    .clip(CircleShape)
                                    .background(CosmosColors.White)
                                    .clickable(onClick = onToggleWave)
                                    .padding(horizontal = 20.dp, vertical = 9.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(7.dp),
                            ) {
                                Icon(
                                    imageVector = if (wavePlaying) CosmosIcons.Pause else CosmosIcons.Play,
                                    contentDescription = null,
                                    tint = CosmosColors.TextDark,
                                    modifier = Modifier.size(12.dp),
                                )
                                Text(
                                    text = when {
                                        waveLoading -> "Загрузка..."
                                        wavePlaying -> "Пауза"
                                        else -> "Слушать"
                                    },
                                    color = CosmosColors.TextDark,
                                    fontFamily = InterFont,
                                    fontWeight = FontWeight.Bold,
                                    fontSize = 13.5.sp,
                                )
                            }
                        }

                        // 2x3 circular vibe style grid
                        Column(
                            modifier = Modifier.offset(y = 3.dp),
                            verticalArrangement = Arrangement.spacedBy(7.dp),
                        ) {
                            val styles = VibeStyle.ALL
                            for (row in 0 until 3) {
                                Row(horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                                    for (col in 0 until 2) {
                                        val st = styles[row * 2 + col]
                                        val active = vibeStyle == st
                                        Box(
                                            modifier = Modifier
                                                .size(34.dp)
                                                .clip(CircleShape)
                                                .background(if (active) Color(0x38FFFFFF) else Color(0x5C000000))
                                                .then(
                                                    if (active) Modifier.border(1.dp, Color(0xEBFFFFFF), CircleShape)
                                                    else Modifier
                                                )
                                                .clickable(
                                                    interactionSource = remember { MutableInteractionSource() },
                                                    indication = null,
                                                    onClick = { onSelectStyle(st) },
                                                ),
                                            contentAlignment = Alignment.Center,
                                        ) {
                                            Icon(
                                                imageVector = CosmosIcons.forVibeStyle(st),
                                                contentDescription = st.key,
                                                tint = if (active) CosmosColors.White else Color(0xB8FFFFFF),
                                                modifier = Modifier.size(15.dp),
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Section header: "Собрано для тебя" + 30dp refresh circle
            item(span = { GridItemSpan(2) }, key = "sec-hdr") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = "Собрано для тебя",
                        color = CosmosColors.White,
                        fontFamily = InterFont,
                        fontWeight = FontWeight.Bold,
                        fontSize = 18.sp,
                    )
                    Box(
                        modifier = Modifier
                            .size(30.dp)
                            .clip(CircleShape)
                            .background(Color(0x14FFFFFF))
                            .clickable(onClick = onRefresh),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = CosmosIcons.RotateCcw,
                            contentDescription = "Обновить",
                            tint = if (loading) CosmosColors.TextMuted else CosmosColors.White,
                            modifier = Modifier.size(13.5.dp),
                        )
                    }
                }
            }

            if (loading && feed == null) {
                item(span = { GridItemSpan(2) }, key = "loading") {
                    Text(
                        text = "Загружаем подборки...",
                        color = CosmosColors.TextMuted,
                        fontFamily = InterFont,
                        fontSize = 13.sp,
                        modifier = Modifier.padding(vertical = 18.dp),
                    )
                }
            } else if (error != null && feed == null) {
                item(span = { GridItemSpan(2) }, key = "error") {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(16.dp))
                            .background(Color(0x0FFFFFFF))
                            .padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Text(
                            text = error,
                            color = CosmosColors.TextSecondary,
                            fontFamily = InterFont,
                            fontSize = 13.sp,
                        )
                        ActionPill(
                            label = "Обновить",
                            icon = CosmosIcons.RotateCcw,
                            primary = true,
                            onClick = onRefresh,
                        )
                    }
                }
            } else if (feed != null) {
                itemsIndexed(feed.collections, key = { idx, c -> "${c.id}_$idx" }) { idx, col ->
                    CollectionCard(col = col, onClick = { onOpenCollection(idx) })
                }
            }
        }
    }
}

@Composable
private fun CollectionCard(col: HomeCollection, onClick: () -> Unit) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(CosmosColors.BgCard)
            .clickable(onClick = onClick)
            .padding(9.dp),
        verticalArrangement = Arrangement.spacedBy(7.dp),
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(1f)
                .clip(RoundedCornerShape(12.dp))
                .background(CosmosColors.BgSurface),
        ) {
            val url = col.bestCoverUrl()
            if (url != null) {
                AsyncImage(
                    model = url,
                    contentDescription = col.title,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            }
        }
        Text(
            text = col.title,
            color = CosmosColors.TextPrimary,
            fontFamily = InterFont,
            fontWeight = FontWeight.Bold,
            fontSize = 13.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = col.subtitle,
            color = CosmosColors.TextMuted,
            fontFamily = InterFont,
            fontSize = 11.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

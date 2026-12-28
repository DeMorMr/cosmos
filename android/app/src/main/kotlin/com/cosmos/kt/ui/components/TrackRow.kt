package com.cosmos.kt.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import com.cosmos.kt.data.Track
import com.cosmos.kt.data.thumbUrl
import com.cosmos.kt.ui.theme.CosmosColors
import com.cosmos.kt.ui.theme.CosmosIcons
import com.cosmos.kt.ui.theme.InterFont
import com.cosmos.kt.ui.theme.formatTime

@Composable
fun TrackRow(
    track: Track,
    index: Int,
    active: Boolean,
    liked: Boolean,
    onPlay: () -> Unit,
    onToggleLike: () -> Unit,
    onArtistClick: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(if (active) Color(0x14FFFFFF) else Color.Transparent)
            .clickable(onClick = onPlay)
            .padding(vertical = 8.dp, horizontal = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text(
            text = "${index + 1}",
            color = if (active) CosmosColors.White else CosmosColors.TextMuted,
            fontFamily = InterFont,
            fontSize = 12.sp,
            modifier = Modifier.width(18.dp),
        )
        Box(
            modifier = Modifier
                .size(42.dp)
                .clip(RoundedCornerShape(9.dp))
                .background(CosmosColors.BgSurface),
            contentAlignment = Alignment.Center,
        ) {
            val url = track.coverUrl?.takeIf(String::isNotBlank)?.let(::thumbUrl)
            if (url != null) {
                AsyncImage(
                    model = url,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            } else {
                Icon(
                    imageVector = CosmosIcons.Disc,
                    contentDescription = null,
                    tint = CosmosColors.TextMuted,
                    modifier = Modifier.size(16.dp),
                )
            }
        }
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(1.dp),
        ) {
            Text(
                text = track.title,
                color = if (active) CosmosColors.White else CosmosColors.TextPrimary,
                fontFamily = InterFont,
                fontWeight = if (active) FontWeight.Bold else FontWeight.SemiBold,
                fontSize = 13.5.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = track.artist,
                color = CosmosColors.TextMuted,
                fontFamily = InterFont,
                fontSize = 11.5.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = if (onArtistClick != null) {
                    Modifier.clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = onArtistClick,
                    )
                } else Modifier,
            )
        }
        Box(
            modifier = Modifier
                .size(32.dp)
                .clip(CircleShape)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = onToggleLike,
                ),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = if (liked) CosmosIcons.HeartFilled else CosmosIcons.Heart,
                contentDescription = "Нравится",
                tint = if (liked) CosmosColors.Heart else CosmosColors.TextMuted,
                modifier = Modifier.size(16.dp),
            )
        }
        Text(
            text = formatTime(track.durationSec),
            color = CosmosColors.TextMuted,
            fontFamily = InterFont,
            fontSize = 11.sp,
        )
    }
}

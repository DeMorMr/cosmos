package com.cosmos.kt.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cosmos.kt.data.RichSearchResponse
import com.cosmos.kt.data.Track
import com.cosmos.kt.ui.components.TrackRow
import com.cosmos.kt.ui.theme.CosmosColors
import com.cosmos.kt.ui.theme.CosmosIcons
import com.cosmos.kt.ui.theme.InterFont

private val QUICK_TAGS = listOf(
    "темный принц", "madk1d", "og buda", "slayr", "osamason", "glaive", "ovine hall",
)

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SearchScreen(
    query: String,
    loading: Boolean,
    results: RichSearchResponse?,
    currentTrackId: String?,
    likedIds: Set<String>,
    topPad: Dp,
    bottomPad: Dp,
    onQueryChange: (String) -> Unit,
    onSearch: (String) -> Unit,
    onPlayTrack: (Track, List<Track>) -> Unit,
    onToggleLike: (Track) -> Unit,
    onOpenArtist: (String) -> Unit,
) {
    val keyboard = LocalSoftwareKeyboardController.current

    LazyColumn(
        contentPadding = PaddingValues(start = 14.dp, end = 14.dp, top = topPad, bottom = bottomPad),
        verticalArrangement = Arrangement.spacedBy(16.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        item(key = "hdr") {
            Text(
                text = "Поиск",
                color = CosmosColors.White,
                fontFamily = InterFont,
                fontWeight = FontWeight.ExtraBold,
                fontSize = 28.sp,
            )
        }
        item(key = "bar") {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(CircleShape)
                    .background(CosmosColors.BgSurfaceHover)
                    .padding(horizontal = 14.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Icon(
                    imageVector = CosmosIcons.Search,
                    contentDescription = null,
                    tint = CosmosColors.TextMuted,
                    modifier = Modifier.size(16.dp),
                )
                Box(modifier = Modifier.weight(1f)) {
                    if (query.isEmpty()) {
                        Text(
                            text = "Поиск треков, артистов и альбомов",
                            color = CosmosColors.TextMuted,
                            fontFamily = InterFont,
                            fontSize = 13.5.sp,
                        )
                    }
                    BasicTextField(
                        value = query,
                        onValueChange = onQueryChange,
                        singleLine = true,
                        textStyle = TextStyle(
                            color = CosmosColors.White,
                            fontFamily = InterFont,
                            fontSize = 13.5.sp,
                        ),
                        cursorBrush = SolidColor(CosmosColors.White),
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                        keyboardActions = KeyboardActions(
                            onSearch = {
                                keyboard?.hide()
                                onSearch(query)
                            },
                        ),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                if (query.isNotEmpty()) {
                    Icon(
                        imageVector = CosmosIcons.Close,
                        contentDescription = "Очистить",
                        tint = CosmosColors.TextMuted,
                        modifier = Modifier
                            .size(16.dp)
                            .clickable { onQueryChange("") },
                    )
                }
            }
        }
        item(key = "tags") {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(7.dp),
                verticalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                QUICK_TAGS.forEach { tag ->
                    Text(
                        text = tag,
                        color = CosmosColors.TextSecondary,
                        fontFamily = InterFont,
                        fontSize = 12.5.sp,
                        modifier = Modifier
                            .clip(CircleShape)
                            .background(CosmosColors.BgPill)
                            .clickable {
                                keyboard?.hide()
                                onSearch(tag)
                            }
                            .padding(horizontal = 12.dp, vertical = 6.dp),
                    )
                }
            }
        }

        if (loading) {
            item(key = "loading") {
                Text(
                    text = "Ищем...",
                    color = CosmosColors.TextMuted,
                    fontFamily = InterFont,
                    fontSize = 13.sp,
                )
            }
        } else if (results != null) {
            itemsIndexed(results.tracks, key = { i, t -> "sr_${t.id}_$i" }) { idx, track ->
                TrackRow(
                    track = track,
                    index = idx,
                    active = track.id == currentTrackId,
                    liked = track.id in likedIds,
                    onPlay = { onPlayTrack(track, results.tracks) },
                    onToggleLike = { onToggleLike(track) },
                    onArtistClick = track.artistId?.let { id -> { onOpenArtist(id) } },
                )
            }
        }
    }
}

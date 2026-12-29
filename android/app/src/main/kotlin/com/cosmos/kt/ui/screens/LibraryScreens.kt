package com.cosmos.kt.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import com.cosmos.kt.data.*
import com.cosmos.kt.ui.components.ActionPill
import com.cosmos.kt.ui.components.TrackRow
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import com.cosmos.kt.ui.shader.VibeCardSurfaceOverlay
import com.cosmos.kt.ui.theme.*

@Composable
fun LikesScreen(
    likes: List<Track>,
    currentTrackId: String?,
    likedIds: Set<String>,
    topPad: Dp,
    bottomPad: Dp,
    onPlayTrack: (Track, List<Track>) -> Unit,
    onToggleLike: (Track) -> Unit,
    onOpenArtist: (String) -> Unit,
    onExport: () -> Unit,
    onImport: () -> Unit,
) {
    // Keep unliked tracks visible in place until leaving and re-entering Likes
    val displayLikes = remember { mutableStateOf(likes) }
    LaunchedEffect(likes.isNotEmpty()) {
        if (displayLikes.value.isEmpty() && likes.isNotEmpty()) {
            displayLikes.value = likes
        }
    }
    val visibleLikes = displayLikes.value

    LazyColumn(
        contentPadding = PaddingValues(start = 14.dp, end = 14.dp, top = topPad, bottom = bottomPad),
        verticalArrangement = Arrangement.spacedBy(2.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        item(key = "hdr") {
            Column(
                modifier = Modifier.padding(bottom = 12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = "Любимые",
                    color = CosmosColors.White,
                    fontFamily = InterFont,
                    fontWeight = FontWeight.ExtraBold,
                    fontSize = 28.sp,
                )
                Text(
                    text = "${likes.size} треков",
                    color = CosmosColors.TextMuted,
                    fontFamily = InterFont,
                    fontSize = 12.5.sp,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                    ActionPill(
                        label = "Слушать",
                        icon = CosmosIcons.Play,
                        primary = true,
                        onClick = { visibleLikes.firstOrNull()?.let { onPlayTrack(it, visibleLikes) } },
                    )
                    ActionPill(
                        label = "Экспорт",
                        icon = CosmosIcons.Upload,
                        primary = false,
                        onClick = onExport,
                    )
                    ActionPill(
                        label = "Импорт",
                        icon = CosmosIcons.ImportIn,
                        primary = false,
                        onClick = onImport,
                    )
                }
            }
        }
        itemsIndexed(visibleLikes, key = { i, t -> "lk_${t.id}_$i" }, contentType = { _, _ -> "track" }) { idx, t ->
            TrackRow(
                track = t,
                index = idx,
                active = t.id == currentTrackId,
                liked = t.id in likedIds,
                onPlay = { onPlayTrack(t, visibleLikes) },
                onToggleLike = { onToggleLike(t) },
                onArtistClick = t.artistId?.let { id -> { onOpenArtist(id) } },
            )
        }
    }
}

@Composable
fun DownloadsScreen(
    downloads: List<DownloadRecord>,
    sortNewest: Boolean,
    topPad: Dp,
    bottomPad: Dp,
    onToggleSort: () -> Unit,
) {
    val list = if (sortNewest) downloads else downloads.reversed()
    LazyColumn(
        contentPadding = PaddingValues(start = 14.dp, end = 14.dp, top = topPad, bottom = bottomPad),
        verticalArrangement = Arrangement.spacedBy(6.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        item(key = "hdr") {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = "Загрузки",
                    color = CosmosColors.White,
                    fontFamily = InterFont,
                    fontWeight = FontWeight.ExtraBold,
                    fontSize = 28.sp,
                )
                ActionPill(
                    label = if (sortNewest) "Новые" else "Старые",
                    icon = CosmosIcons.SortDesc,
                    primary = false,
                    onClick = onToggleSort,
                )
            }
        }
        if (list.isEmpty()) {
            item(key = "empty") {
                Text(
                    text = "Пока нет скачанных треков",
                    color = CosmosColors.TextMuted,
                    fontFamily = InterFont,
                    fontSize = 13.sp,
                )
            }
        } else {
            itemsIndexed(list, key = { _, d -> d.id }) { _, d ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(CosmosColors.BgSurface)
                        .padding(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = d.title,
                            color = CosmosColors.TextPrimary,
                            fontFamily = InterFont,
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 13.5.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = d.artist,
                            color = CosmosColors.TextMuted,
                            fontFamily = InterFont,
                            fontSize = 11.5.sp,
                            maxLines = 1,
                        )
                    }
                    Text(
                        text = formatTime(d.durationSec),
                        color = CosmosColors.TextMuted,
                        fontFamily = InterFont,
                        fontSize = 11.sp,
                    )
                }
            }
        }
    }
}

@Composable
fun LibraryScreen(
    likesCount: Int,
    historyCount: Int,
    playlists: List<PlaylistModel>,
    importMenuSeen: Boolean,
    importBorderColor: Color,
    topPad: Dp,
    bottomPad: Dp,
    onOpenLikes: () -> Unit,
    onOpenHistory: () -> Unit,
    onOpenImport: () -> Unit,
    onOpenPlaylist: (String) -> Unit,
    onExport: () -> Unit,
    onImport: () -> Unit,
) {
    LazyVerticalGrid(
        columns = GridCells.Fixed(2),
        contentPadding = PaddingValues(start = 14.dp, end = 14.dp, top = topPad, bottom = bottomPad),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        item(span = { GridItemSpan(2) }, key = "hdr") {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "Медиатека",
                    color = CosmosColors.White,
                    fontFamily = InterFont,
                    fontWeight = FontWeight.ExtraBold,
                    fontSize = 28.sp,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                    ActionPill(
                        label = "Экспорт",
                        icon = CosmosIcons.Upload,
                        primary = false,
                        onClick = onExport,
                    )
                    ActionPill(
                        label = "Ссылка cosmos://",
                        icon = CosmosIcons.ImportIn,
                        primary = false,
                        onClick = onImport,
                    )
                }
            }
        }
        item(key = "likes") {
            LibraryCard(
                title = "Любимые",
                subtitle = "$likesCount треков",
                icon = CosmosIcons.HeartFilled,
                tint = CosmosColors.Heart,
                onClick = onOpenLikes,
            )
        }
        item(key = "history") {
            LibraryCard(
                title = "История",
                subtitle = "$historyCount треков",
                icon = CosmosIcons.History,
                tint = CosmosColors.TextSecondary,
                onClick = onOpenHistory,
            )
        }
        item(span = { GridItemSpan(2) }, key = "import") {
            LibraryCard(
                title = "Импорт",
                subtitle = "SoundCloud, Яндекс Музыка и Spotify",
                icon = CosmosIcons.ImportIn,
                tint = CosmosColors.White,
                borderColor = if (!importMenuSeen) importBorderColor else null,
                onClick = onOpenImport,
            )
        }
        items(playlists, key = { it.id }) { pl ->
            LibraryCard(
                title = pl.name,
                subtitle = "${pl.trackCount} треков",
                icon = CosmosIcons.Disc,
                tint = CosmosColors.TextSecondary,
                onClick = { onOpenPlaylist(pl.id) },
            )
        }
    }
}

@Composable
private fun LibraryCard(
    title: String,
    subtitle: String,
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    tint: Color,
    borderColor: Color? = null,
    onClick: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(CosmosColors.BgSurface)
            .then(
                if (borderColor != null) Modifier.border(1.dp, borderColor, RoundedCornerShape(16.dp))
                else Modifier
            )
            .clickable(onClick = onClick)
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Icon(imageVector = icon, contentDescription = null, tint = tint, modifier = Modifier.size(22.dp))
        Text(
            text = title,
            color = CosmosColors.White,
            fontFamily = InterFont,
            fontWeight = FontWeight.Bold,
            fontSize = 15.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = subtitle,
            color = CosmosColors.TextMuted,
            fontFamily = InterFont,
            fontSize = 12.sp,
        )
    }
}

@Composable
fun TrackListDetailScreen(
    title: String,
    subtitle: String?,
    coverUrl: String?,
    tracks: List<Track>,
    currentTrackId: String?,
    likedIds: Set<String>,
    topPad: Dp,
    bottomPad: Dp,
    onPlayTrack: (Track, List<Track>) -> Unit,
    onToggleLike: (Track) -> Unit,
    onOpenArtist: (String) -> Unit,
    onClone: (() -> Unit)? = null,
    cloned: Boolean = false,
) {
    LazyColumn(
        contentPadding = PaddingValues(start = 14.dp, end = 14.dp, top = topPad, bottom = bottomPad),
        verticalArrangement = Arrangement.spacedBy(2.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        item(key = "hdr") {
            if (coverUrl != null || subtitle != null) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(bottom = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(112.dp)
                            .clip(RoundedCornerShape(14.dp))
                            .background(CosmosColors.BgSurface),
                    ) {
                        if (coverUrl != null) {
                            AsyncImage(
                                model = coverUrl,
                                contentDescription = title,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.fillMaxSize(),
                            )
                        }
                    }
                    Column(
                        modifier = Modifier.weight(1f),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Text(
                            text = title,
                            color = CosmosColors.White,
                            fontFamily = InterFont,
                            fontWeight = FontWeight.ExtraBold,
                            fontSize = 19.sp,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        if (subtitle != null) {
                            Text(
                                text = subtitle,
                                color = CosmosColors.TextMuted,
                                fontFamily = InterFont,
                                fontSize = 12.sp,
                            )
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                            ActionPill(
                                label = "Слушать",
                                icon = CosmosIcons.Play,
                                primary = true,
                                onClick = { tracks.firstOrNull()?.let { onPlayTrack(it, tracks) } },
                            )
                            if (onClone != null && tracks.isNotEmpty()) {
                                ActionPill(
                                    label = if (cloned) "Сохранено" else "Сохранить",
                                    icon = if (cloned) CosmosIcons.CheckCircle else CosmosIcons.Plus,
                                    primary = false,
                                    onClick = onClone,
                                )
                            }
                        }
                    }
                }
            } else {
                Column(
                    modifier = Modifier.padding(bottom = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = title,
                        color = CosmosColors.White,
                        fontFamily = InterFont,
                        fontWeight = FontWeight.ExtraBold,
                        fontSize = 26.sp,
                    )
                    if (tracks.isNotEmpty()) {
                        Row(horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                            ActionPill(
                                label = "Слушать",
                                icon = CosmosIcons.Play,
                                primary = true,
                                onClick = { tracks.firstOrNull()?.let { onPlayTrack(it, tracks) } },
                            )
                            if (onClone != null && tracks.isNotEmpty()) {
                                ActionPill(
                                    label = if (cloned) "Сохранено" else "Сохранить",
                                    icon = if (cloned) CosmosIcons.CheckCircle else CosmosIcons.Plus,
                                    primary = false,
                                    onClick = onClone,
                                )
                            }
                        }
                    }
                }
            }
        }
        itemsIndexed(tracks, key = { i, t -> "dt_${t.id}_$i" }, contentType = { _, _ -> "track" }) { idx, t ->
            TrackRow(
                track = t,
                index = idx,
                active = t.id == currentTrackId,
                liked = t.id in likedIds,
                onPlay = { onPlayTrack(t, tracks) },
                onToggleLike = { onToggleLike(t) },
                onArtistClick = t.artistId?.let { id -> { onOpenArtist(id) } },
            )
        }
    }
}

@Composable
fun ArtistScreen(
    loading: Boolean,
    profile: ArtistProfile?,
    currentTrackId: String?,
    likedIds: Set<String>,
    topPad: Dp,
    bottomPad: Dp,
    onPlayTrack: (Track, List<Track>) -> Unit,
    onToggleLike: (Track) -> Unit,
    onStartWave: (String) -> Unit,
    onHeroBoundsChanged: (Rect) -> Unit,
) {
    if (loading || profile == null) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(top = topPad, start = 14.dp),
        ) {
            Text(
                text = if (loading) "Загружаем..." else "Профиль не найден",
                color = CosmosColors.TextMuted,
                fontFamily = InterFont,
                fontSize = 13.sp,
            )
        }
        return
    }
    val tracks = profile.topTracks.ifEmpty { profile.tracks }
    LazyColumn(
        contentPadding = PaddingValues(start = 14.dp, end = 14.dp, top = topPad, bottom = bottomPad),
        verticalArrangement = Arrangement.spacedBy(2.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        item(key = "hero") {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 12.dp)
                    .clip(RoundedCornerShape(20.dp))
                    .onGloballyPositioned { coords ->
                        onHeroBoundsChanged(coords.boundsInRoot())
                    },
            ) {
                VibeCardSurfaceOverlay(modifier = Modifier.matchParentSize())
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(
                            Brush.verticalGradient(listOf(Color(0x28000000), Color(0x66000000)))
                        )
                        .padding(horizontal = 16.dp, vertical = 18.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(96.dp)
                            .clip(CircleShape)
                            .background(CosmosColors.BgSurface),
                    ) {
                        val av = profile.artist.avatarUrl?.let(::heroUrl)
                        if (av != null) {
                            AsyncImage(
                                model = av,
                                contentDescription = profile.artist.name,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.fillMaxSize(),
                            )
                        }
                    }
                    Text(
                        text = profile.artist.name,
                        color = CosmosColors.White,
                        fontFamily = InterFont,
                        fontWeight = FontWeight.ExtraBold,
                        fontSize = 28.sp,
                    )
                    Text(
                        text = "${formatPlays(profile.artist.followersCount)} подписчиков · ${profile.artist.trackCount} треков",
                        color = Color(0xC0FFFFFF),
                        fontFamily = InterFont,
                        fontSize = 12.5.sp,
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        ActionPill(
                            label = "Слушать",
                            icon = CosmosIcons.Play,
                            primary = true,
                            onClick = { tracks.firstOrNull()?.let { onPlayTrack(it, tracks) } },
                        )
                        ActionPill(
                            label = "Волна",
                            icon = CosmosIcons.Radio,
                            primary = false,
                            onClick = { onStartWave(profile.artist.id) },
                        )
                    }
                }
            }
        }
        itemsIndexed(tracks, key = { i, t -> "art_${t.id}_$i" }, contentType = { _, _ -> "track" }) { idx, t ->
            TrackRow(
                track = t,
                index = idx,
                active = t.id == currentTrackId,
                liked = t.id in likedIds,
                onPlay = { onPlayTrack(t, tracks) },
                onToggleLike = { onToggleLike(t) },
            )
        }
    }
}

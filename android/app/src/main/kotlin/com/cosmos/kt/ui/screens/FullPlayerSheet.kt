package com.cosmos.kt.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import com.cosmos.kt.audio.AudioUiState
import com.cosmos.kt.data.*
import com.cosmos.kt.ui.components.TrackRow
import com.cosmos.kt.ui.theme.*

@Composable
fun FullPlayerSheet(
    track: Track,
    audio: AudioUiState,
    liked: Boolean,
    likedIds: Set<String>,
    shuffle: Boolean,
    repeatMode: RepeatMode,
    sheetTab: SheetTab,
    lyricsLoading: Boolean,
    lyricsResult: LyricsResult?,
    similarTracks: List<Track>,
    safeTop: Dp,
    safeBottom: Dp,
    onClose: () -> Unit,
    onSelectTab: (SheetTab) -> Unit,
    onSeek: (Double) -> Unit,
    onTogglePlay: () -> Unit,
    onNext: () -> Unit,
    onPrev: () -> Unit,
    onToggleShuffle: () -> Unit,
    onCycleRepeat: () -> Unit,
    onToggleLike: (Track) -> Unit,
    onPlaySimilar: (Track, List<Track>) -> Unit,
    onOpenArtist: (String) -> Unit,
) {
    val dur = audio.durationSec.coerceAtLeast(track.durationSec.toDouble()).coerceAtLeast(1.0)
    val pct = (audio.positionSec / dur).coerceIn(0.0, 1.0).toFloat()

    Box(
        modifier = Modifier
            .fillMaxSize()
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = {},
            ),
    ) {
        // Live SurfaceView shines directly through this vertical dark gradient!
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(listOf(Color(0x9908090D), Color(0xDD08090D)))
                ),
        )

        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(top = 12.dp + safeTop, bottom = 16.dp + safeBottom, start = 18.dp, end = 18.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            // Top bar: tabs + close X
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    SheetTabPill("Плеер", sheetTab == SheetTab.Player) { onSelectTab(SheetTab.Player) }
                    SheetTabPill("Текст", sheetTab == SheetTab.Lyrics) { onSelectTab(SheetTab.Lyrics) }
                    SheetTabPill("Похожие", sheetTab == SheetTab.Similar) { onSelectTab(SheetTab.Similar) }
                }
                Box(
                    modifier = Modifier
                        .size(34.dp)
                        .clip(CircleShape)
                        .background(Color(0x1FFFFFFF))
                        .clickable(onClick = onClose),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = CosmosIcons.Close,
                        contentDescription = "Закрыть",
                        tint = CosmosColors.White,
                        modifier = Modifier.size(16.dp),
                    )
                }
            }

            Spacer(modifier = Modifier.height(14.dp))

            when (sheetTab) {
                SheetTab.Player -> {
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxWidth(),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(22.dp, Alignment.CenterVertically),
                    ) {
                        Box(
                            modifier = Modifier
                                .size(296.dp)
                                .clip(RoundedCornerShape(24.dp))
                                .background(CosmosColors.BgSurface),
                            contentAlignment = Alignment.Center,
                        ) {
                            val cov = track.coverUrl?.takeIf(String::isNotBlank)?.let(::heroUrl)
                            if (cov != null) {
                                AsyncImage(
                                    model = cov,
                                    contentDescription = track.title,
                                    contentScale = ContentScale.Crop,
                                    modifier = Modifier.fillMaxSize(),
                                )
                            } else {
                                Icon(
                                    imageVector = CosmosIcons.Disc,
                                    contentDescription = null,
                                    tint = CosmosColors.TextMuted,
                                    modifier = Modifier.size(64.dp),
                                )
                            }
                        }

                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 10.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Text(
                                text = track.title,
                                color = CosmosColors.White,
                                fontFamily = InterFont,
                                fontWeight = FontWeight.ExtraBold,
                                fontSize = 22.sp,
                                textAlign = TextAlign.Center,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = track.artist,
                                color = CosmosColors.TextSecondary,
                                fontFamily = InterFont,
                                fontWeight = FontWeight.Medium,
                                fontSize = 15.sp,
                                textAlign = TextAlign.Center,
                                modifier = if (track.artistId != null) {
                                    Modifier.clickable { onOpenArtist(track.artistId) }
                                } else Modifier,
                            )
                        }

                        // Scrubber (previews drag locally & seeks only on release to avoid audio stutter!)
                        var dragging by remember(track.id) { mutableStateOf(false) }
                        var dragFrac by remember(track.id) { mutableFloatStateOf(pct) }
                        val shownPct = if (dragging) dragFrac else pct
                        val shownPos = if (dragging) dur * dragFrac else audio.positionSec

                        Column(
                            modifier = Modifier.fillMaxWidth(),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(22.dp)
                                    .pointerInput(dur) {
                                        detectTapGestures { offset ->
                                            val frac = (offset.x / size.width).coerceIn(0f, 1f)
                                            onSeek(dur * frac)
                                        }
                                    }
                                    .pointerInput(dur) {
                                        detectHorizontalDragGestures(
                                            onDragStart = { offset ->
                                                dragging = true
                                                dragFrac = (offset.x / size.width).coerceIn(0f, 1f)
                                            },
                                            onDragEnd = {
                                                onSeek(dur * dragFrac)
                                                dragging = false
                                            },
                                            onDragCancel = {
                                                dragging = false
                                            },
                                            onHorizontalDrag = { change, _ ->
                                                change.consume()
                                                dragFrac = (change.position.x / size.width).coerceIn(0f, 1f)
                                            },
                                        )
                                    },
                                contentAlignment = Alignment.CenterStart,
                            ) {
                                Box(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .height(5.dp)
                                        .clip(CircleShape)
                                        .background(Color(0x28FFFFFF)),
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .fillMaxHeight()
                                            .fillMaxWidth(shownPct)
                                            .background(CosmosColors.White),
                                    )
                                }
                                BoxWithConstraints(modifier = Modifier.fillMaxWidth()) {
                                    val thumbX = (maxWidth - 14.dp) * shownPct
                                    Box(
                                        modifier = Modifier
                                            .offset(x = thumbX)
                                            .size(14.dp)
                                            .clip(CircleShape)
                                            .background(CosmosColors.White),
                                    )
                                }
                            }
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                            ) {
                                Text(formatTime(shownPos), color = CosmosColors.TextMuted, fontFamily = InterFont, fontSize = 12.sp)
                                Text(formatTime(dur), color = CosmosColors.TextMuted, fontFamily = InterFont, fontSize = 12.sp)
                            }
                        }

                        // Transport controls
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(40.dp)
                                    .clip(CircleShape)
                                    .clickable(onClick = onToggleShuffle),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    CosmosIcons.Shuffle,
                                    null,
                                    tint = if (shuffle) CosmosColors.Success else CosmosColors.TextMuted,
                                    modifier = Modifier.size(20.dp),
                                )
                            }
                            Box(
                                modifier = Modifier
                                    .size(48.dp)
                                    .clip(CircleShape)
                                    .clickable(onClick = onPrev),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(CosmosIcons.SkipBack, null, tint = CosmosColors.White, modifier = Modifier.size(26.dp))
                            }
                            Box(
                                modifier = Modifier
                                    .size(68.dp)
                                    .clip(CircleShape)
                                    .background(CosmosColors.White)
                                    .clickable(onClick = onTogglePlay),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    if (audio.isPlaying) CosmosIcons.Pause else CosmosIcons.Play,
                                    null,
                                    tint = CosmosColors.TextDark,
                                    modifier = Modifier.size(28.dp),
                                )
                            }
                            Box(
                                modifier = Modifier
                                    .size(48.dp)
                                    .clip(CircleShape)
                                    .clickable(onClick = onNext),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(CosmosIcons.SkipForward, null, tint = CosmosColors.White, modifier = Modifier.size(26.dp))
                            }
                            Box(
                                modifier = Modifier
                                    .size(40.dp)
                                    .clip(CircleShape)
                                    .clickable(onClick = onCycleRepeat),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    if (repeatMode == RepeatMode.One) CosmosIcons.Repeat1 else CosmosIcons.Repeat,
                                    null,
                                    tint = if (repeatMode == RepeatMode.Off) CosmosColors.TextMuted else CosmosColors.Success,
                                    modifier = Modifier.size(20.dp),
                                )
                            }
                        }

                        // Like pill
                        Row(
                            modifier = Modifier
                                .clip(CircleShape)
                                .background(CosmosColors.BgPill)
                                .clickable { onToggleLike(track) }
                                .padding(horizontal = 18.dp, vertical = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Icon(
                                if (liked) CosmosIcons.HeartFilled else CosmosIcons.Heart,
                                null,
                                tint = if (liked) CosmosColors.Heart else CosmosColors.White,
                                modifier = Modifier.size(18.dp),
                            )
                            Text(
                                text = if (liked) "В любимых" else "Нравится",
                                color = CosmosColors.White,
                                fontFamily = InterFont,
                                fontWeight = FontWeight.SemiBold,
                                fontSize = 13.sp,
                            )
                        }
                    }
                }

                SheetTab.Lyrics -> {
                    val lrcLines = remember(lyricsResult?.syncedLyrics) {
                        parseLrcLines(lyricsResult?.syncedLyrics)
                    }
                    if (!lyricsLoading && lrcLines.isNotEmpty()) {
                        val listState = rememberLazyListState()
                        val posMs = (audio.positionSec * 1000.0).toLong()
                        val activeIdx = lrcLines.indexOfLast { it.first <= posMs }.coerceAtLeast(0)
                        LaunchedEffect(activeIdx) {
                            listState.animateScrollToItem((activeIdx - 2).coerceAtLeast(0))
                        }
                        LazyColumn(
                            state = listState,
                            modifier = Modifier
                                .weight(1f)
                                .fillMaxWidth(),
                            contentPadding = PaddingValues(vertical = 24.dp),
                            verticalArrangement = Arrangement.spacedBy(12.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            itemsIndexed(lrcLines, key = { i, item -> "lrc_${i}_${item.first}" }) { idx, (tsMs, line) ->
                                val isCur = idx == activeIdx
                                Text(
                                    text = line,
                                    color = if (isCur) CosmosColors.White else Color(0x66FFFFFF),
                                    fontFamily = InterFont,
                                    fontWeight = if (isCur) FontWeight.Bold else FontWeight.Medium,
                                    fontSize = if (isCur) 20.sp else 16.sp,
                                    lineHeight = 26.sp,
                                    textAlign = TextAlign.Center,
                                    modifier = Modifier.clickable { onSeek(tsMs / 1000.0) },
                                )
                            }
                        }
                    } else {
                        val txt = when {
                            lyricsLoading -> "Ищем текст песни..."
                            lyricsResult != null -> lyricsResult.plainLyrics ?: "Текст не найден"
                            else -> "Текст не найден"
                        }
                        Box(
                            modifier = Modifier
                                .weight(1f)
                                .fillMaxWidth()
                                .verticalScroll(rememberScrollState())
                                .padding(vertical = 12.dp),
                            contentAlignment = Alignment.TopCenter,
                        ) {
                            Text(
                                text = txt,
                                color = Color(0xDDFFFFFF),
                                fontFamily = InterFont,
                                fontSize = 17.sp,
                                lineHeight = 28.sp,
                                textAlign = TextAlign.Center,
                            )
                        }
                    }
                }

                SheetTab.Similar -> {
                    LazyColumn(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxWidth(),
                        verticalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        itemsIndexed(similarTracks, key = { i, t -> "sim_${t.id}_$i" }) { idx, t ->
                            TrackRow(
                                track = t,
                                index = idx,
                                active = t.id == track.id,
                                liked = t.id in likedIds,
                                onPlay = { onPlaySimilar(t, similarTracks) },
                                onToggleLike = { onToggleLike(t) },
                                onArtistClick = t.artistId?.let { id -> { onOpenArtist(id) } },
                            )
                        }
                    }
                }
            }
        }
    }
}

private val LRC_RE = Regex("""^\[(\d{1,2}):(\d{2})(?:\.(\d{1,3}))?]\s*(.*)$""")

private fun parseLrcLines(raw: String?): List<Pair<Long, String>> {
    if (raw.isNullOrBlank()) return emptyList()
    return raw.lineSequence().mapNotNull { line ->
        val m = LRC_RE.matchEntire(line.trim()) ?: return@mapNotNull null
        val min = m.groupValues[1].toLongOrNull() ?: return@mapNotNull null
        val sec = m.groupValues[2].toLongOrNull() ?: return@mapNotNull null
        val fracStr = m.groupValues[3]
        val ms = when (fracStr.length) {
            1 -> (fracStr.toLongOrNull() ?: 0L) * 100L
            2 -> (fracStr.toLongOrNull() ?: 0L) * 10L
            3 -> fracStr.toLongOrNull() ?: 0L
            else -> 0L
        }
        val text = m.groupValues[4].trim()
        if (text.isEmpty()) null else (min * 60_000L + sec * 1_000L + ms) to text
    }.toList()
}

@Composable
private fun SheetTabPill(label: String, active: Boolean, onClick: () -> Unit) {
    Text(
        text = label,
        color = if (active) CosmosColors.White else CosmosColors.TextMuted,
        fontFamily = InterFont,
        fontWeight = if (active) FontWeight.Bold else FontWeight.Medium,
        fontSize = 12.5.sp,
        modifier = Modifier
            .clip(CircleShape)
            .background(if (active) Color(0x28FFFFFF) else Color.Transparent)
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 6.dp),
    )
}

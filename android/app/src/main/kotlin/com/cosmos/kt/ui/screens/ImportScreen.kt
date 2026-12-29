package com.cosmos.kt.ui.screens

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cosmos.kt.data.PlaylistModel
import com.cosmos.kt.ui.components.ActionPill
import com.cosmos.kt.ui.theme.CosmosColors
import com.cosmos.kt.ui.theme.CosmosIcons
import com.cosmos.kt.ui.theme.InterFont

private const val YANDEX_OAUTH_URL =
    "https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d"

enum class ImportPlatform { SoundCloud, Yandex, Spotify }
enum class ImportDestMode { NewPlaylist, Likes, Existing }

private fun extractYandexOAuthToken(raw: String): String? {
    val s = raw.trim()
    if (s.isEmpty()) return null
    val match = Regex("""access_token=([A-Za-z0-9_\-:.]+)""").find(s)
    if (match != null) return match.groupValues[1].takeIf { it.length >= 16 }
    if (s.startsWith("y0_") && s.length >= 16 && s.none { it.isWhitespace() || it == '&' || it == '#' }) {
        return s
    }
    return null
}

private fun maskToken(token: String): String =
    if (token.length > 10) "${token.take(5)}…${token.takeLast(4)}" else "y0_…"

@Composable
fun ImportScreen(
    playlists: List<PlaylistModel>,
    busy: Boolean,
    statusOk: String?,
    statusErr: String?,
    resultPlaylistId: String?,
    resultLikes: Boolean,
    topPad: Dp,
    bottomPad: Dp,
    onRunImport: (kind: String, input: String, destMode: String, destValue: String) -> Unit,
    onClearStatus: () -> Unit,
    onOpenLikes: () -> Unit,
    onOpenPlaylist: (String) -> Unit,
) {
    val ctx = LocalContext.current
    var selected by remember { mutableStateOf<ImportPlatform?>(null) }
    var destMode by remember { mutableStateOf(ImportDestMode.NewPlaylist) }
    var newPlaylistName by remember { mutableStateOf("") }
    var selectedPlaylistId by remember { mutableStateOf(playlists.firstOrNull()?.id.orEmpty()) }

    var scUser by remember { mutableStateOf("") }
    var scPlaylist by remember { mutableStateOf("") }
    var ymPlaylist by remember { mutableStateOf("") }
    var ymToken by remember { mutableStateOf("") }
    var spPlaylist by remember { mutableStateOf("") }

    LaunchedEffect(playlists) {
        if (selectedPlaylistId.isEmpty() && playlists.isNotEmpty()) {
            selectedPlaylistId = playlists.first().id
        }
    }

    val destValue = when (destMode) {
        ImportDestMode.NewPlaylist -> newPlaylistName
        ImportDestMode.Existing -> selectedPlaylistId
        ImportDestMode.Likes -> ""
    }
    val destModeKey = when (destMode) {
        ImportDestMode.NewPlaylist -> "new"
        ImportDestMode.Existing -> "existing"
        ImportDestMode.Likes -> "likes"
    }

    LazyColumn(
        contentPadding = PaddingValues(start = 14.dp, end = 14.dp, top = topPad, bottom = bottomPad),
        verticalArrangement = Arrangement.spacedBy(12.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        item(key = "hdr") {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                modifier = Modifier.padding(bottom = 2.dp),
            ) {
                if (selected != null) {
                    Box(
                        modifier = Modifier
                            .size(34.dp)
                            .clip(CircleShape)
                            .background(CosmosColors.BgSurface)
                            .clickable {
                                selected = null
                                onClearStatus()
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = CosmosIcons.ArrowLeft,
                            contentDescription = "Назад",
                            tint = CosmosColors.White,
                            modifier = Modifier.size(16.dp),
                        )
                    }
                }
                Column {
                    Text(
                        text = when (selected) {
                            null -> "Импорт"
                            ImportPlatform.SoundCloud -> "SoundCloud"
                            ImportPlatform.Yandex -> "Яндекс Музыка"
                            ImportPlatform.Spotify -> "Spotify"
                        },
                        color = CosmosColors.White,
                        fontFamily = InterFont,
                        fontWeight = FontWeight.ExtraBold,
                        fontSize = 26.sp,
                    )
                    Text(
                        text = when (selected) {
                            null -> "Перенеси лайки и плейлисты из других площадок"
                            ImportPlatform.SoundCloud -> "Лайки по @username и публичные плейлисты"
                            ImportPlatform.Yandex -> "Публичные плейлисты и «Мне нравится» по OAuth"
                            ImportPlatform.Spotify -> "Публичные плейлисты и альбомы (до ~120 треков)"
                        },
                        color = CosmosColors.TextMuted,
                        fontFamily = InterFont,
                        fontSize = 12.sp,
                    )
                }
            }
        }

        if (selected == null) {
            item(key = "pl_sc") {
                PlatformCard(
                    title = "SoundCloud",
                    subtitle = "Публичные лайки по @username и плейлисты по ссылке — 1:1 по ID",
                    icon = { SoundCloudGlyph(Modifier.size(22.dp)) },
                    onClick = {
                        selected = ImportPlatform.SoundCloud
                        onClearStatus()
                    },
                )
            }
            item(key = "pl_ym") {
                PlatformCard(
                    title = "Яндекс Музыка",
                    subtitle = "Публичные плейлисты по ссылке и «Мне нравится» через OAuth-токен",
                    icon = { YandexStarGlyph(Modifier.size(22.dp)) },
                    onClick = {
                        selected = ImportPlatform.Yandex
                        onClearStatus()
                    },
                )
            }
            item(key = "pl_sp") {
                PlatformCard(
                    title = "Spotify",
                    subtitle = "Публичные плейлисты и альбомы по ссылке (до ~120 треков)",
                    icon = { SpotifyArcsGlyph(Modifier.size(22.dp)) },
                    onClick = {
                        selected = ImportPlatform.Spotify
                        onClearStatus()
                    },
                )
            }
        } else {
            item(key = "dest") {
                DestinationCard(
                    mode = destMode,
                    newName = newPlaylistName,
                    playlists = playlists,
                    selectedPlaylistId = selectedPlaylistId,
                    onModeChange = { destMode = it },
                    onNewNameChange = { newPlaylistName = it },
                    onSelectPlaylist = { selectedPlaylistId = it },
                )
            }

            if (busy || statusOk != null || statusErr != null) {
                item(key = "status") {
                    StatusBanner(
                        busy = busy,
                        ok = statusOk,
                        err = statusErr,
                        canOpenLikes = resultLikes,
                        resultPlaylistId = resultPlaylistId,
                        onOpenLikes = onOpenLikes,
                        onOpenPlaylist = onOpenPlaylist,
                    )
                }
            }

            when (selected!!) {
                ImportPlatform.SoundCloud -> {
                    item(key = "sc_likes") {
                        ImportActionCard(
                            title = "Лайки по @username",
                            hint = "@username или ссылка на профиль",
                            value = scUser,
                            onValueChange = { scUser = it },
                            buttonLabel = "Импортировать лайки",
                            busy = busy,
                            onSubmit = { onRunImport("sc_likes", scUser, destModeKey, destValue) },
                        )
                    }
                    item(key = "sc_pl") {
                        ImportActionCard(
                            title = "Плейлист по ссылке",
                            hint = "https://soundcloud.com/.../sets/...",
                            value = scPlaylist,
                            onValueChange = { scPlaylist = it },
                            buttonLabel = "Импортировать плейлист",
                            busy = busy,
                            onSubmit = { onRunImport("sc_playlist", scPlaylist, destModeKey, destValue) },
                        )
                    }
                }

                ImportPlatform.Yandex -> {
                    item(key = "ym_pl") {
                        ImportActionCard(
                            title = "Публичный плейлист или альбом",
                            hint = "https://music.yandex.ru/users/.../playlists/...",
                            value = ymPlaylist,
                            onValueChange = { ymPlaylist = it },
                            buttonLabel = "Импортировать плейлист",
                            busy = busy,
                            onSubmit = { onRunImport("ym_playlist", ymPlaylist, destModeKey, destValue) },
                        )
                    }
                    item(key = "ym_likes") {
                        val extracted = remember(ymToken) { extractYandexOAuthToken(ymToken) }
                        ImportActionCard(
                            title = "«Мне нравится» (OAuth)",
                            hint = "Вставь всю ссылку из браузера или токен y0_...",
                            value = ymToken,
                            onValueChange = { ymToken = it },
                            buttonLabel = "Импортировать лайки",
                            busy = busy,
                            onSubmit = { onRunImport("ym_likes", ymToken, destModeKey, destValue) },
                            extraContent = {
                                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                    if (extracted != null) {
                                        Text(
                                            text = "Токен распознан: ${maskToken(extracted)} (только в памяти)",
                                            color = CosmosColors.Success,
                                            fontFamily = InterFont,
                                            fontSize = 11.5.sp,
                                        )
                                    }
                                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        ActionPill(
                                            label = "Получить токен",
                                            icon = CosmosIcons.ExternalLink,
                                            primary = false,
                                            onClick = {
                                                runCatching {
                                                    ctx.startActivity(
                                                        Intent(Intent.ACTION_VIEW, Uri.parse(YANDEX_OAUTH_URL))
                                                    )
                                                }
                                            },
                                        )
                                    }
                                }
                            },
                        )
                    }
                }

                ImportPlatform.Spotify -> {
                    item(key = "sp_pl") {
                        ImportActionCard(
                            title = "Публичный плейлист или альбом",
                            hint = "https://open.spotify.com/playlist/...",
                            value = spPlaylist,
                            onValueChange = { spPlaylist = it },
                            buttonLabel = "Импортировать",
                            busy = busy,
                            onSubmit = { onRunImport("sp_playlist", spPlaylist, destModeKey, destValue) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun PlatformCard(
    title: String,
    subtitle: String,
    icon: @Composable () -> Unit,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(CosmosColors.BgSurface)
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Box(
            modifier = Modifier
                .size(44.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(Color(0x18FFFFFF)),
            contentAlignment = Alignment.Center,
        ) {
            icon()
        }
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                text = title,
                color = CosmosColors.White,
                fontFamily = InterFont,
                fontWeight = FontWeight.Bold,
                fontSize = 15.5.sp,
            )
            Text(
                text = subtitle,
                color = CosmosColors.TextMuted,
                fontFamily = InterFont,
                fontSize = 12.sp,
                lineHeight = 16.sp,
            )
        }
    }
}

@Composable
private fun DestinationCard(
    mode: ImportDestMode,
    newName: String,
    playlists: List<PlaylistModel>,
    selectedPlaylistId: String,
    onModeChange: (ImportDestMode) -> Unit,
    onNewNameChange: (String) -> Unit,
    onSelectPlaylist: (String) -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(CosmosColors.BgSurface)
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text(
            text = "Куда сохранить",
            color = CosmosColors.TextSecondary,
            fontFamily = InterFont,
            fontWeight = FontWeight.SemiBold,
            fontSize = 12.5.sp,
        )
        Row(
            modifier = Modifier.horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(7.dp),
        ) {
            DestChip("Новый плейлист", mode == ImportDestMode.NewPlaylist) {
                onModeChange(ImportDestMode.NewPlaylist)
            }
            DestChip("В любимые", mode == ImportDestMode.Likes) {
                onModeChange(ImportDestMode.Likes)
            }
            if (playlists.isNotEmpty()) {
                DestChip("В существующий", mode == ImportDestMode.Existing) {
                    onModeChange(ImportDestMode.Existing)
                }
            }
        }
        when (mode) {
            ImportDestMode.NewPlaylist -> CosmosInputField(
                value = newName,
                placeholder = "Название плейлиста (необязательно)",
                onValueChange = onNewNameChange,
            )
            ImportDestMode.Existing -> Row(
                modifier = Modifier.horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                playlists.forEach { pl ->
                    DestChip(pl.name, pl.id == selectedPlaylistId) { onSelectPlaylist(pl.id) }
                }
            }
            ImportDestMode.Likes -> Unit
        }
    }
}

@Composable
private fun DestChip(label: String, active: Boolean, onClick: () -> Unit) {
    val bg = if (active) CosmosColors.White else CosmosColors.BgPill
    val fg = if (active) CosmosColors.TextDark else CosmosColors.TextSecondary
    Box(
        modifier = Modifier
            .clip(CircleShape)
            .background(bg)
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 7.dp),
    ) {
        Text(
            text = label,
            color = fg,
            fontFamily = InterFont,
            fontWeight = if (active) FontWeight.Bold else FontWeight.Medium,
            fontSize = 12.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun ImportActionCard(
    title: String,
    hint: String,
    value: String,
    onValueChange: (String) -> Unit,
    buttonLabel: String,
    busy: Boolean,
    onSubmit: () -> Unit,
    extraContent: (@Composable () -> Unit)? = null,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(CosmosColors.BgSurface)
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text(
            text = title,
            color = CosmosColors.White,
            fontFamily = InterFont,
            fontWeight = FontWeight.Bold,
            fontSize = 14.sp,
        )
        CosmosInputField(value = value, placeholder = hint, onValueChange = onValueChange)
        extraContent?.invoke()
        Box(
            modifier = Modifier
                .clip(CircleShape)
                .background(if (busy) CosmosColors.BgPill else CosmosColors.White)
                .clickable(enabled = !busy, onClick = onSubmit)
                .padding(horizontal = 16.dp, vertical = 9.dp),
        ) {
            Text(
                text = if (busy) "Импортируем..." else buttonLabel,
                color = if (busy) CosmosColors.TextMuted else CosmosColors.TextDark,
                fontFamily = InterFont,
                fontWeight = FontWeight.Bold,
                fontSize = 12.5.sp,
            )
        }
    }
}

@Composable
private fun CosmosInputField(
    value: String,
    placeholder: String,
    onValueChange: (String) -> Unit,
) {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(Color(0x28000000))
            .border(1.dp, Color(0x1CFFFFFF), RoundedCornerShape(12.dp))
            .padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
        if (value.isEmpty()) {
            Text(
                text = placeholder,
                color = CosmosColors.TextMuted,
                fontFamily = InterFont,
                fontSize = 12.5.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        BasicTextField(
            value = value,
            onValueChange = onValueChange,
            singleLine = true,
            cursorBrush = SolidColor(CosmosColors.White),
            textStyle = TextStyle(
                color = CosmosColors.White,
                fontFamily = InterFont,
                fontSize = 12.5.sp,
            ),
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

@Composable
private fun StatusBanner(
    busy: Boolean,
    ok: String?,
    err: String?,
    canOpenLikes: Boolean,
    resultPlaylistId: String?,
    onOpenLikes: () -> Unit,
    onOpenPlaylist: (String) -> Unit,
) {
    val bg = when {
        busy -> CosmosColors.BgSurface
        err != null -> Color(0x33F87171)
        else -> Color(0x264ADE80)
    }
    val fg = when {
        busy -> CosmosColors.TextSecondary
        err != null -> CosmosColors.Danger
        else -> CosmosColors.Success
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(bg)
            .padding(horizontal = 14.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (busy) {
            CircularProgressIndicator(
                color = CosmosColors.White,
                strokeWidth = 2.dp,
                modifier = Modifier.size(16.dp),
            )
        }
        Text(
            text = when {
                busy -> "Импортируем треки, подожди немного…"
                err != null -> err
                else -> ok.orEmpty()
            },
            color = fg,
            fontFamily = InterFont,
            fontWeight = FontWeight.Medium,
            fontSize = 12.5.sp,
            modifier = Modifier.weight(1f),
        )
        if (!busy && err == null && (canOpenLikes || resultPlaylistId != null)) {
            Box(
                modifier = Modifier
                    .clip(CircleShape)
                    .background(Color(0x28FFFFFF))
                    .clickable {
                        if (resultPlaylistId != null) onOpenPlaylist(resultPlaylistId)
                        else onOpenLikes()
                    }
                    .padding(horizontal = 11.dp, vertical = 6.dp),
            ) {
                Text(
                    text = "Открыть",
                    color = CosmosColors.White,
                    fontFamily = InterFont,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 11.5.sp,
                )
            }
        }
    }
}

// Crisp flat-white glyphs matching Desktop icons 1:1
@Composable
private fun SoundCloudGlyph(modifier: Modifier = Modifier) {
    Canvas(modifier = modifier) {
        val sx = size.width / 24f
        val sy = size.height / 24f
        drawRoundRect(Color.White, Offset(1.5f * sx, 13.2f * sy), Size(1.6f * sx, 4.0f * sy), CornerRadius(0.8f * sx))
        drawRoundRect(Color.White, Offset(4.1f * sx, 11.2f * sy), Size(1.6f * sx, 6.0f * sy), CornerRadius(0.8f * sx))
        drawRoundRect(Color.White, Offset(6.7f * sx, 10.0f * sy), Size(1.6f * sx, 7.2f * sy), CornerRadius(0.8f * sx))
        drawRoundRect(Color.White, Offset(9.7f * sx, 11.0f * sy), Size(12.2f * sx, 6.2f * sy), CornerRadius(3.1f * sx))
        drawCircle(Color.White, radius = 4.5f * sx, center = Offset(14.0f * sx, 11.4f * sy))
        drawCircle(Color.White, radius = 3.2f * sx, center = Offset(18.6f * sx, 12.6f * sy))
    }
}

@Composable
private fun YandexStarGlyph(modifier: Modifier = Modifier) {
    Canvas(modifier = modifier) {
        val sx = size.width / 24f
        val sy = size.height / 24f
        val p = Path().apply {
            moveTo(12f * sx, 2.2f * sy)
            cubicTo(12.7f * sx, 7.6f * sy, 16.4f * sx, 11.3f * sy, 21.8f * sx, 12f * sy)
            cubicTo(16.4f * sx, 12.7f * sy, 12.7f * sx, 16.4f * sy, 12f * sx, 21.8f * sy)
            cubicTo(11.3f * sx, 16.4f * sy, 7.6f * sx, 12.7f * sy, 2.2f * sx, 12f * sy)
            cubicTo(7.6f * sx, 11.3f * sy, 11.3f * sx, 7.6f * sy, 12f * sx, 2.2f * sy)
            close()
        }
        drawPath(p, Color.White)
    }
}

@Composable
private fun SpotifyArcsGlyph(modifier: Modifier = Modifier) {
    Canvas(modifier = modifier) {
        val sx = size.width / 24f
        val sy = size.height / 24f
        val a1 = Path().apply {
            moveTo(3.4f * sx, 8.6f * sy)
            cubicTo(9.2f * sx, 6.8f * sy, 15.6f * sx, 7.3f * sy, 20.6f * sx, 10.2f * sy)
        }
        val a2 = Path().apply {
            moveTo(4.8f * sx, 13.1f * sy)
            cubicTo(9.7f * sx, 11.6f * sy, 15.1f * sx, 12.0f * sy, 19.3f * sx, 14.5f * sy)
        }
        val a3 = Path().apply {
            moveTo(6.2f * sx, 17.3f * sy)
            cubicTo(10.2f * sx, 16.2f * sy, 14.5f * sx, 16.5f * sy, 17.9f * sx, 18.5f * sy)
        }
        drawPath(a1, Color.White, style = Stroke(width = 2.4f * sx, cap = StrokeCap.Round))
        drawPath(a2, Color.White, style = Stroke(width = 2.1f * sx, cap = StrokeCap.Round))
        drawPath(a3, Color.White, style = Stroke(width = 1.8f * sx, cap = StrokeCap.Round))
    }
}

package com.cosmos.kt.state

import android.app.Application
import android.content.Context
import android.graphics.drawable.BitmapDrawable
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import coil.imageLoader
import coil.request.ImageRequest
import com.cosmos.kt.audio.AudioUiState
import com.cosmos.kt.audio.CosmosAudioController
import com.cosmos.kt.audio.CosmosPlaybackService
import com.cosmos.kt.data.*
import com.cosmos.kt.ui.theme.VibePalette
import com.cosmos.kt.ui.theme.extractPaletteFromBitmap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

data class MainUiState(
    val route: AppRoute = AppRoute.Home,
    val navHistory: List<AppRoute> = emptyList(),
    val fullPlayerOpen: Boolean = false,
    val sheetTab: SheetTab = SheetTab.Player,
    val vibeStyle: VibeStyle = VibeStyle.Mercury,
    val vibePalette: VibePalette = VibePalette(),
    val settings: AppSettingsModel = AppSettingsModel(),
    val homeFeed: HomeFeed? = null,
    val homeLoading: Boolean = true,
    val homeError: String? = null,
    val searchQuery: String = "",
    val searchLoading: Boolean = false,
    val searchResults: RichSearchResponse? = null,
    val likes: List<Track> = emptyList(),
    val likedIds: Set<String> = emptySet(),
    val playlists: List<PlaylistModel> = emptyList(),
    val history: List<Track> = emptyList(),
    val downloads: List<DownloadRecord> = emptyList(),
    val dlSortNewest: Boolean = true,
    val artistLoading: Boolean = false,
    val artistProfile: ArtistProfile? = null,
    val albumLoading: Boolean = false,
    val albumDetail: AlbumDetail? = null,
    val currentTrack: Track? = null,
    val queue: List<Track> = emptyList(),
    val currentIndex: Int = 0,
    val shuffle: Boolean = false,
    val repeatMode: RepeatMode = RepeatMode.Off,
    val myWaveActive: Boolean = false,
    val waveLoading: Boolean = false,
    val lyricsLoading: Boolean = false,
    val lyricsResult: LyricsResult? = null,
    val similarLoading: Boolean = false,
    val similarTracks: List<Track> = emptyList(),
    val transferModal: TransferModalState? = null,
    val importMenuSeen: Boolean = false,
    val importBusy: Boolean = false,
    val importStatusOk: String? = null,
    val importStatusErr: String? = null,
    val importResultPlaylistId: String? = null,
    val importResultLikes: Boolean = false,
    val clonedAlbumIds: Set<String> = emptySet(),
)

class CosmosViewModel(app: Application) : AndroidViewModel(app) {
    private val prefs = app.getSharedPreferences("cosmos_prefs", Context.MODE_PRIVATE)
    val audio = CosmosAudioController(app)
    private val imageLoader = app.imageLoader

    private val _ui = MutableStateFlow(MainUiState())
    val ui: StateFlow<MainUiState> = _ui.asStateFlow()
    val audioState: StateFlow<AudioUiState> = audio.state

    private var lastHandledEndSeq = 0L
    private var lyricsForId: String? = null
    private var backStack = mutableListOf<Track>()
    private var searchJob: Job? = null
    private var artistJob: Job? = null
    private var albumJob: Job? = null
    private var lyricsJob: Job? = null
    private var similarJob: Job? = null
    private var streamJob: Job? = null
    private var paletteJob: Job? = null

    init {
        viewModelScope.launch {
            withContext(Dispatchers.IO) {
                CosmosCore.nativeInit(app.filesDir.absolutePath)
                val snapRaw = CosmosCore.nativeGetSnapshot()
                val cachedHomeRaw = CosmosCore.nativeGetCachedHome()
                val snap = runCatching { JSONObject(snapRaw) }.getOrNull()
                val likes = JsonParsers.parseTracks(snap?.optJSONArray("likes"))
                val playlists = JsonParsers.parsePlaylists(snap?.optJSONArray("playlists"))
                val history = JsonParsers.parseTracks(snap?.optJSONArray("history"))
                val downloads = JsonParsers.parseDownloads(snap?.optJSONArray("downloads"))
                val settings = JsonParsers.parseSettings(snap?.optJSONObject("settings"))
                val cachedHome = runCatching { JsonParsers.parseHomeFeed(cachedHomeRaw) }.getOrNull()
                Triple(
                    MainUiState(
                        likes = likes,
                        likedIds = likes.mapTo(HashSet()) { it.id },
                        playlists = playlists,
                        history = history,
                        downloads = downloads,
                        settings = settings,
                        vibeStyle = settings.vibeStyle,
                        homeFeed = cachedHome,
                        homeLoading = cachedHome == null,
                        importMenuSeen = prefs.getBoolean("import_menu_seen", false),
                    ),
                    settings,
                    cachedHome,
                )
            }.let { (initial, settings, cachedHome) ->
                _ui.value = initial
                CosmosPlaybackService.applyEq(settings.eqEnabled, settings.eqBands)
                refreshHome(force = cachedHome == null)
            }
        }

        // Observe audio completion & poll position smoothly while playing
        viewModelScope.launch {
            while (true) {
                delay(250L)
                audio.pollPosition()
                val st = audio.state.value
                if (st.endedSeq > lastHandledEndSeq) {
                    lastHandledEndSeq = st.endedSeq
                    val cur = _ui.value.currentTrack
                    if (cur != null) {
                        viewModelScope.launch(Dispatchers.IO) {
                            CosmosCore.nativeRecordListen(
                                cur.rawJson,
                                st.durationSec,
                                st.durationSec,
                                true,
                                false,
                            )
                        }
                    }
                    if (_ui.value.repeatMode == RepeatMode.One && cur != null) {
                        startTrackAudio(cur)
                    } else {
                        nextTrack(auto = true)
                    }
                }
            }
        }
    }

    fun canHandleBack(): Boolean {
        val s = _ui.value
        return s.transferModal != null || s.fullPlayerOpen || s.navHistory.isNotEmpty() || s.route != AppRoute.Home
    }

    fun handleBack(): Boolean {
        var handled = false
        _ui.update { s ->
            when {
                s.transferModal != null -> { handled = true; s.copy(transferModal = null) }
                s.fullPlayerOpen -> { handled = true; s.copy(fullPlayerOpen = false) }
                s.navHistory.isNotEmpty() -> {
                    handled = true
                    s.copy(route = s.navHistory.last(), navHistory = s.navHistory.dropLast(1))
                }
                s.route != AppRoute.Home -> { handled = true; s.copy(route = AppRoute.Home) }
                else -> s
            }
        }
        return handled
    }

    fun showTopBack(): Boolean =
        _ui.value.route !in setOf(AppRoute.Home, AppRoute.Likes, AppRoute.Downloads, AppRoute.Library, AppRoute.Search)

    fun navigate(target: AppRoute) {
        val s = _ui.value
        if (s.route == target) return
        val topLevel = setOf(AppRoute.Home, AppRoute.Likes, AppRoute.Downloads, AppRoute.Library)
        val nextHist = if (target in topLevel) emptyList() else (s.navHistory + s.route).takeLast(20)
        if (target == AppRoute.Import && !s.importMenuSeen) {
            prefs.edit().putBoolean("import_menu_seen", true).apply()
        }
        _ui.value = s.copy(
            route = target,
            navHistory = nextHist,
            fullPlayerOpen = false,
            importMenuSeen = s.importMenuSeen || target == AppRoute.Import,
        )
        when (target) {
            is AppRoute.Artist -> loadArtist(target.id)
            is AppRoute.Album -> loadAlbum(target.id)
            else -> Unit
        }
    }

    fun refreshHome(force: Boolean = true) {
        if (!force && _ui.value.homeFeed != null && !_ui.value.homeLoading) return
        _ui.update { it.copy(homeLoading = true, homeError = null) }
        viewModelScope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching { JsonParsers.parseHomeFeed(CosmosCore.nativeFetchHome()) }.getOrNull()
            }
            if (res != null && res.collections.isNotEmpty()) {
                _ui.update { it.copy(homeFeed = res, homeLoading = false, homeError = null) }
            } else {
                _ui.update {
                    it.copy(
                        homeLoading = false,
                        homeError = if (it.homeFeed == null) "Не удалось загрузить подборки" else null,
                    )
                }
            }
        }
    }

    fun setVibeStyle(style: VibeStyle) {
        _ui.update { it.copy(vibeStyle = style, settings = it.settings.copy(vibeStyle = style)) }
        saveSettings(_ui.value.settings)
    }

    fun setQuality(q: String) {
        _ui.update { it.copy(settings = it.settings.copy(quality = q)) }
        saveSettings(_ui.value.settings)
    }

    fun setEqEnabled(enabled: Boolean) {
        _ui.update { it.copy(settings = it.settings.copy(eqEnabled = enabled)) }
        val s = _ui.value.settings
        audio.applyEq(s.eqEnabled, s.eqBands)
        saveSettings(s)
    }

    fun setEqBand(index: Int, db: Float) {
        _ui.update { cur ->
            val bands = cur.settings.eqBands.toMutableList()
            if (index !in bands.indices) cur
            else {
                bands[index] = if (db.isFinite()) db.coerceIn(-12f, 12f) else 0f
                cur.copy(settings = cur.settings.copy(eqBands = bands, eqPreset = "Custom"))
            }
        }
        val s = _ui.value.settings
        audio.applyEq(s.eqEnabled, s.eqBands)
        saveSettings(s)
    }

    private fun saveSettings(s: AppSettingsModel) {
        viewModelScope.launch(Dispatchers.IO) {
            CosmosCore.nativeSaveSettings(JsonParsers.settingsToJson(s))
        }
    }

    fun toggleDownloadSort() {
        _ui.value = _ui.value.copy(dlSortNewest = !_ui.value.dlSortNewest)
    }

    fun toggleMyWave() {
        val s = _ui.value
        if (s.myWaveActive && s.currentTrack != null) {
            audio.togglePause()
            return
        }
        loadMoreWave(reset = s.queue.isEmpty())
    }

    private fun loadMoreWave(reset: Boolean) {
        val s = _ui.value
        if (s.waveLoading) return
        _ui.update { it.copy(waveLoading = true) }
        viewModelScope.launch {
            val exclude = JSONArray().apply { s.queue.takeLast(30).forEach { put(it.id) } }.toString()
            val tracks = withContext(Dispatchers.IO) {
                runCatching {
                    val raw = CosmosCore.nativeGetMyWave(exclude, reset)
                    JsonParsers.parseTracks(JSONArray(raw))
                }.getOrDefault(emptyList())
            }
            _ui.update { it.copy(waveLoading = false) }
            if (tracks.isNotEmpty()) {
                playFromQueue(tracks.first(), tracks, isWave = true)
            }
        }
    }

    fun startArtistWave(artistId: String) {
        viewModelScope.launch {
            val tracks = withContext(Dispatchers.IO) {
                runCatching {
                    JsonParsers.parseTracks(JSONArray(CosmosCore.nativeGetArtistWave(artistId)))
                }.getOrDefault(emptyList())
            }
            if (tracks.isNotEmpty()) {
                playFromQueue(tracks.first(), tracks, isWave = true)
            }
        }
    }

    fun playFromQueue(track: Track, queue: List<Track>, isWave: Boolean = false, startIndex: Int? = null) {
        val finalQueue = if (queue.isEmpty()) listOf(track) else queue
        val curQueue = _ui.value.queue
        val sameQueue = curQueue.size == finalQueue.size &&
            curQueue.indices.all { curQueue[it].id == finalQueue[it].id }
        val prev = _ui.value.currentTrack
        if (sameQueue && isWave && prev != null && prev.id != track.id) {
            backStack.add(prev)
            if (backStack.size > 80) backStack.removeAt(0)
        }
        val idx = startIndex
            ?.takeIf { it in finalQueue.indices && finalQueue[it].id == track.id }
            ?: finalQueue.indexOfFirst { it.id == track.id }.coerceAtLeast(0)
        if (!sameQueue) {
            backStack.clear()
        } else if (!isWave && !_ui.value.shuffle) {
            backStack.clear()
        }
        val nextShuffle = if (!sameQueue && !isWave) false else _ui.value.shuffle
        _ui.value = _ui.value.copy(
            currentTrack = track,
            queue = finalQueue,
            currentIndex = idx,
            myWaveActive = isWave,
            shuffle = nextShuffle,
        )
        startTrackAudio(track)
    }

    private fun recordManualSkipIfNeeded() {
        val cur = _ui.value.currentTrack ?: return
        val st = audio.state.value
        if (st.durationSec > 5.0 && st.positionSec >= 1.0 && st.positionSec < st.durationSec * 0.85) {
            val listened = st.positionSec
            val dur = st.durationSec
            viewModelScope.launch(Dispatchers.IO) {
                CosmosCore.nativeRecordListen(cur.rawJson, listened, dur, false, true)
            }
        }
    }

    private fun startTrackAudio(track: Track) {
        lyricsForId = null
        extractPaletteFor(track)
        streamJob?.cancel()
        streamJob = viewModelScope.launch {
            withContext(Dispatchers.IO) {
                val histRaw = CosmosCore.nativeRecordHistory(track.rawJson)
                val hist = runCatching { JsonParsers.parseTracks(JSONArray(histRaw)) }.getOrNull()
                if (hist != null) _ui.update { it.copy(history = hist) }
            }
            val resolved = withContext(Dispatchers.IO) {
                runCatching {
                    val o = JSONObject(CosmosCore.nativeResolveStreamUrl(track.rawJson))
                    if (o.has("url")) o.getString("url") else null
                }.getOrNull()
            }
            if (resolved != null && _ui.value.currentTrack?.id == track.id) {
                audio.playUrl(track, resolved)
            }
        }
    }

    private fun extractPaletteFor(track: Track) {
        val url = track.coverUrl?.takeIf(String::isNotBlank)?.let(::thumbUrl) ?: return
        paletteJob?.cancel()
        paletteJob = viewModelScope.launch(Dispatchers.IO) {
            val req = ImageRequest.Builder(getApplication())
                .data(url)
                .allowHardware(false)
                .size(96)
                .build()
            val bmp = (imageLoader.execute(req).drawable as? BitmapDrawable)?.bitmap ?: return@launch
            val pal = extractPaletteFromBitmap(bmp)
            if (_ui.value.currentTrack?.id == track.id) {
                _ui.update { it.copy(vibePalette = pal) }
            }
        }
    }

    fun nextTrack(auto: Boolean = false) {
        val s = _ui.value
        if (s.queue.isEmpty()) return
        if (!auto) recordManualSkipIfNeeded()
        val prev = s.currentTrack
        val nextIdx = if (s.shuffle && s.queue.size > 1) {
            (0 until s.queue.size).filter { it != s.currentIndex }.random()
        } else if (s.currentIndex + 1 < s.queue.size) {
            s.currentIndex + 1
        } else if (s.repeatMode == RepeatMode.All) {
            0
        } else {
            if (s.myWaveActive) {
                loadMoreWave(reset = false)
                return
            }
            if (auto) return else 0
        }
        val next = s.queue[nextIdx]
        if (prev != null && prev.id != next.id) {
            backStack.add(prev)
            if (backStack.size > 80) backStack.removeAt(0)
        }
        _ui.update { it.copy(currentTrack = next, currentIndex = nextIdx) }
        startTrackAudio(next)
    }

    fun prevTrack() {
        val st = audio.state.value
        if (st.positionSec > 3.0) {
            audio.seek(0.0)
            return
        }
        val prev = backStack.removeLastOrNull()
        if (prev != null) {
            val s = _ui.value
            val idx = s.queue.indexOfFirst { it.id == prev.id }.takeIf { it >= 0 } ?: s.currentIndex
            _ui.value = s.copy(currentTrack = prev, currentIndex = idx)
            startTrackAudio(prev)
            return
        }
        val s = _ui.value
        if (s.queue.isNotEmpty()) {
            val idx = (s.currentIndex - 1 + s.queue.size) % s.queue.size
            val t = s.queue[idx]
            _ui.value = s.copy(currentTrack = t, currentIndex = idx)
            startTrackAudio(t)
        }
    }

    fun toggleShuffle() {
        _ui.value = _ui.value.copy(shuffle = !_ui.value.shuffle)
    }

    fun cycleRepeat() {
        val next = when (_ui.value.repeatMode) {
            RepeatMode.Off -> RepeatMode.All
            RepeatMode.All -> RepeatMode.One
            RepeatMode.One -> RepeatMode.Off
        }
        _ui.value = _ui.value.copy(repeatMode = next)
    }

    fun openFullPlayer() {
        _ui.value = _ui.value.copy(fullPlayerOpen = true, sheetTab = SheetTab.Player)
    }

    fun closeFullPlayer() {
        _ui.value = _ui.value.copy(fullPlayerOpen = false)
    }

    fun setSheetTab(tab: SheetTab) {
        _ui.value = _ui.value.copy(sheetTab = tab)
        val cur = _ui.value.currentTrack ?: return
        if (tab == SheetTab.Lyrics && lyricsForId != cur.id) {
            loadLyrics(cur)
        } else if (tab == SheetTab.Similar) {
            loadSimilar(cur)
        }
    }

    private fun loadLyrics(track: Track) {
        lyricsForId = track.id
        lyricsJob?.cancel()
        _ui.update { it.copy(lyricsLoading = true, lyricsResult = null) }
        lyricsJob = viewModelScope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching {
                    JsonParsers.parseLyrics(
                        CosmosCore.nativeFetchLyrics(track.artist, track.title, track.durationSec)
                    )
                }.getOrNull()
            }
            if (_ui.value.currentTrack?.id == track.id) {
                _ui.update { it.copy(lyricsLoading = false, lyricsResult = res) }
            }
        }
    }

    private fun loadSimilar(track: Track) {
        similarJob?.cancel()
        _ui.update { it.copy(similarLoading = true) }
        similarJob = viewModelScope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching {
                    JsonParsers.parseTracks(JSONArray(CosmosCore.nativeGetSimilarTracks(track.rawJson)))
                }.getOrDefault(emptyList())
            }
            if (_ui.value.currentTrack?.id == track.id) {
                _ui.update { it.copy(similarLoading = false, similarTracks = res) }
            }
        }
    }

    fun toggleLike(track: Track) {
        viewModelScope.launch(Dispatchers.IO) {
            val raw = CosmosCore.nativeToggleLike(track.rawJson)
            val o = runCatching { JSONObject(raw) }.getOrNull() ?: return@launch
            val likes = JsonParsers.parseTracks(o.optJSONArray("likes"))
            _ui.update { it.copy(likes = likes, likedIds = likes.mapTo(HashSet()) { t -> t.id }) }
        }
    }

    fun updateSearchQuery(q: String) {
        _ui.update { it.copy(searchQuery = q) }
    }

    fun runSearch(query: String) {
        val trimmed = query.trim()
        if (trimmed.isEmpty()) return
        searchJob?.cancel()
        _ui.update { it.copy(searchQuery = trimmed, searchLoading = true) }
        searchJob = viewModelScope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching { JsonParsers.parseSearch(CosmosCore.nativeSearchRich(trimmed)) }.getOrNull()
            }
            _ui.update { it.copy(searchLoading = false, searchResults = res) }
        }
    }

    private fun loadArtist(id: String) {
        artistJob?.cancel()
        _ui.update { it.copy(artistLoading = true, artistProfile = null) }
        artistJob = viewModelScope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching { JsonParsers.parseArtistProfile(CosmosCore.nativeGetArtistProfile(id)) }.getOrNull()
            }
            _ui.update { it.copy(artistLoading = false, artistProfile = res) }
        }
    }

    private fun loadAlbum(id: String) {
        albumJob?.cancel()
        _ui.update { it.copy(albumLoading = true, albumDetail = null) }
        albumJob = viewModelScope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching { JsonParsers.parseAlbumDetail(CosmosCore.nativeGetAlbumDetail(id)) }.getOrNull()
            }
            _ui.update { it.copy(albumLoading = false, albumDetail = res) }
        }
    }

    fun openExportModal(kind: String, title: String) {
        viewModelScope.launch {
            val modal = withContext(Dispatchers.IO) {
                runCatching {
                    val o = JSONObject(CosmosCore.nativeExportLink(kind))
                    val link = o.optString("link")
                    val count = o.optInt("count")
                    val qrObj = o.optJSONObject("qr")
                    val qr = if (qrObj != null) QrMatrix(qrObj.getInt("side"), qrObj.getString("bits")) else null
                    TransferModalState.Export(title = title, link = link, trackCount = count, qr = qr)
                }.getOrNull()
            }
            if (modal != null) _ui.value = _ui.value.copy(transferModal = modal)
        }
    }

    fun openImportModal(targetLikes: Boolean) {
        _ui.value = _ui.value.copy(transferModal = TransferModalState.Import(targetLikes = targetLikes))
    }

    fun setImportInput(text: String) {
        val m = _ui.value.transferModal as? TransferModalState.Import ?: return
        _ui.value = _ui.value.copy(transferModal = m.copy(input = text, statusErr = null, statusOk = null))
    }

    fun markExportCopied() {
        val m = _ui.value.transferModal as? TransferModalState.Export ?: return
        _ui.value = _ui.value.copy(transferModal = m.copy(copied = true))
    }

    fun submitImport() {
        val m = _ui.value.transferModal as? TransferModalState.Import ?: return
        if (m.busy) return
        _ui.value = _ui.value.copy(transferModal = m.copy(busy = true, statusErr = null, statusOk = null))
        viewModelScope.launch {
            val raw = withContext(Dispatchers.IO) {
                CosmosCore.nativeImportLink(m.input, m.targetLikes)
            }
            val o = runCatching { JSONObject(raw) }.getOrNull()
            if (o == null || o.has("error")) {
                _ui.update {
                    it.copy(
                        transferModal = m.copy(busy = false, statusErr = o?.optString("error") ?: "Ошибка импорта"),
                    )
                }
            } else {
                val imported = o.optInt("imported", 0)
                val likes = JsonParsers.parseTracks(o.optJSONArray("likes"))
                val pls = JsonParsers.parsePlaylists(o.optJSONArray("playlists"))
                _ui.update {
                    it.copy(
                        likes = likes,
                        likedIds = likes.mapTo(HashSet()) { t -> t.id },
                        playlists = pls,
                        transferModal = m.copy(busy = false, statusOk = "Импортировано: $imported треков"),
                    )
                }
            }
        }
    }

    fun closeModal() {
        _ui.value = _ui.value.copy(transferModal = null)
    }

    fun clearImportStatus() {
        _ui.update {
            it.copy(
                importStatusOk = null,
                importStatusErr = null,
                importResultPlaylistId = null,
                importResultLikes = false,
            )
        }
    }

    fun runExternalImport(
        kind: String,
        input: String,
        destMode: String,
        destValue: String,
    ) {
        if (_ui.value.importBusy) return
        val trimmed = input.trim()
        if (trimmed.isEmpty()) {
            _ui.update { it.copy(importStatusErr = "Заполни поле ссылки, ника или токена", importStatusOk = null) }
            return
        }
        _ui.update {
            it.copy(
                importBusy = true,
                importStatusOk = null,
                importStatusErr = null,
                importResultPlaylistId = null,
                importResultLikes = false,
            )
        }
        viewModelScope.launch {
            val raw = withContext(Dispatchers.IO) {
                runCatching { CosmosCore.nativeImportExternal(kind, trimmed, destMode, destValue) }
                    .getOrElse { """{"error":"${it.message?.replace("\"", "'") ?: "Ошибка импорта"}"}""" }
            }
            val o = runCatching { JSONObject(raw) }.getOrNull()
            if (o == null || o.has("error")) {
                _ui.update {
                    it.copy(
                        importBusy = false,
                        importStatusErr = o?.optString("error")?.ifBlank { null } ?: "Ошибка импорта",
                    )
                }
            } else {
                val likes = JsonParsers.parseTracks(o.optJSONArray("likes"))
                val pls = JsonParsers.parsePlaylists(o.optJSONArray("playlists"))
                val pid = o.optString("playlistId").takeIf { it.isNotBlank() && it != "null" }
                val msg = o.optString("message").ifBlank { "Импорт завершён" }
                _ui.update {
                    it.copy(
                        importBusy = false,
                        likes = likes,
                        likedIds = likes.mapTo(HashSet()) { t -> t.id },
                        playlists = pls,
                        importStatusOk = msg,
                        importResultPlaylistId = pid,
                        importResultLikes = destMode == "likes",
                    )
                }
            }
        }
    }

    fun cloneAlbumToPlaylist(albumId: String, title: String, tracks: List<Track>) {
        if (tracks.isEmpty() || albumId in _ui.value.clonedAlbumIds) return
        viewModelScope.launch {
            val raw = withContext(Dispatchers.IO) {
                val arr = JSONArray()
                tracks.forEach { t ->
                    runCatching { arr.put(JSONObject(t.rawJson)) }
                }
                CosmosCore.nativeClonePlaylist(title, arr.toString())
            }
            val o = runCatching { JSONObject(raw) }.getOrNull()
            if (o != null && !o.has("error")) {
                val pls = JsonParsers.parsePlaylists(o.optJSONArray("playlists"))
                _ui.update {
                    it.copy(
                        playlists = pls,
                        clonedAlbumIds = it.clonedAlbumIds + albumId,
                    )
                }
            }
        }
    }

    override fun onCleared() {
        audio.release()
        super.onCleared()
    }
}

package com.cosmos.kt

import android.Manifest
import android.content.pm.PackageManager
import android.graphics.Color as AndroidColor
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.os.Bundle
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.core.content.ContextCompat
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.sp
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.cosmos.kt.data.AppRoute
import com.cosmos.kt.data.heroUrl
import com.cosmos.kt.state.CosmosViewModel
import com.cosmos.kt.ui.components.MiniPlayer
import com.cosmos.kt.ui.components.MobileBottomNav
import com.cosmos.kt.ui.components.MobileTopBar
import com.cosmos.kt.ui.screens.*
import com.cosmos.kt.ui.shader.BenchConfig
import com.cosmos.kt.ui.shader.VibeGLSurfaceView
import com.cosmos.kt.ui.shader.VibeShaderState

class MainActivity : ComponentActivity() {
    private val vm: CosmosViewModel by viewModels()
    private lateinit var glView: VibeGLSurfaceView
    private val notifPermLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { /* optional notification permission */ }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        BenchConfig.mode = intent?.getIntExtra("bench_mode", 0) ?: 0
        BenchConfig.style = intent?.getIntExtra("bench_style", -1) ?: -1

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            notifPermLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }

        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(AndroidColor.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(AndroidColor.TRANSPARENT),
        )
        window.setBackgroundDrawable(ColorDrawable(AndroidColor.TRANSPARENT))

        onBackPressedDispatcher.addCallback(
            this,
            object : OnBackPressedCallback(true) {
                override fun handleOnBackPressed() {
                    if (!vm.handleBack()) {
                        isEnabled = false
                        onBackPressedDispatcher.onBackPressed()
                        isEnabled = true
                    }
                }
            },
        )

        // True native Android HWC layering:
        // Layer 0: low-res 240x541 GLES SurfaceView (scaled in hardware by HWC, zero Skia/RenderThread!)
        // Layer 1: transparent ComposeView sitting on top (0.3% CPU / 0% GPU when idle!)
        val root = FrameLayout(this)
        glView = VibeGLSurfaceView(this)
        root.addView(
            glView,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )
        val composeView = ComposeView(this).apply {
            setBackgroundColor(AndroidColor.TRANSPARENT)
            setContent {
                CosmosAndroidApp(vm)
            }
        }
        root.addView(
            composeView,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )
        setContentView(root)
    }

    override fun onResume() {
        super.onResume()
        if (::glView.isInitialized) glView.onResume()
    }

    override fun onPause() {
        if (::glView.isInitialized) glView.onPause()
        super.onPause()
    }
}

@Composable
private fun CosmosAndroidApp(vm: CosmosViewModel) {
    val ui by vm.ui.collectAsStateWithLifecycle()
    val audio by vm.audioState.collectAsStateWithLifecycle()

    // Push state directly into the GLES SurfaceView (ZERO Compose redraw/recomposition!)
    SideEffect {
        VibeShaderState.style = ui.vibeStyle
        VibeShaderState.palette = ui.vibePalette
        VibeShaderState.isPlaying = audio.isPlaying
    }

    val safeTop = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val safeBottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val showMini = ui.currentTrack != null
    val topPad = 64.2.dp + safeTop
    val botPad = 78.dp + safeBottom + if (showMini) 72.dp else 0.dp
    val density = LocalDensity.current

    // Tracks the screen rect of the bright shader cutout window (Hero / EQ / Artist)
    val holeRect = remember { mutableStateOf<Rect?>(null) }
    val holeRadiusDp = remember { mutableStateOf(20.dp) }

    LaunchedEffect(ui.route, ui.fullPlayerOpen) {
        // Always clear previous cutout on route transitions so Home's Hero hole never lingers while Artist loads.
        holeRect.value = null
    }

    Box(modifier = Modifier.fillMaxSize()) {
        // Static 60% dark scrim `#08090d` with a crisp EvenOdd rounded cutout exposing the live SurfaceView!
        // ZERO offscreen hardware buffer, ZERO BlendMode.Clear — single drawPath directly to framebuffer!
        if (!ui.fullPlayerOpen) {
            val scrimPath = remember { Path().apply { fillType = PathFillType.EvenOdd } }
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .drawBehind {
                        scrimPath.reset()
                        scrimPath.addRect(Rect(0f, 0f, size.width, size.height))
                        val rect = holeRect.value
                        if (rect != null && rect.width > 0f && rect.height > 0f) {
                            val rPx = with(density) { holeRadiusDp.value.toPx() }
                            scrimPath.addRoundRect(RoundRect(rect, CornerRadius(rPx, rPx)))
                        }
                        drawPath(scrimPath, Color(red = 8, green = 9, blue = 13, alpha = 153))
                    },
            )
        }

        // Main screen content
        when (val r = ui.route) {
            AppRoute.Home -> HomeScreen(
                feed = ui.homeFeed,
                loading = ui.homeLoading,
                error = ui.homeError,
                vibeStyle = ui.vibeStyle,
                wavePlaying = audio.isPlaying && ui.myWaveActive,
                waveLoading = ui.waveLoading,
                topPad = topPad,
                bottomPad = botPad,
                onRefresh = { vm.refreshHome(force = true) },
                onToggleWave = { vm.toggleMyWave() },
                onSelectStyle = { vm.setVibeStyle(it) },
                onOpenCollection = { idx -> vm.navigate(AppRoute.Collection(idx)) },
                onHeroBoundsChanged = { rect ->
                    holeRadiusDp.value = 20.dp
                    holeRect.value = rect
                },
            )

            AppRoute.Search -> SearchScreen(
                query = ui.searchQuery,
                loading = ui.searchLoading,
                results = ui.searchResults,
                currentTrackId = ui.currentTrack?.id,
                likedIds = ui.likedIds,
                topPad = topPad,
                bottomPad = botPad,
                onQueryChange = vm::updateSearchQuery,
                onSearch = vm::runSearch,
                onPlayTrack = { t, q -> vm.playFromQueue(t, q) },
                onToggleLike = vm::toggleLike,
                onOpenArtist = { id -> vm.navigate(AppRoute.Artist(id)) },
            )

            AppRoute.Likes -> LikesScreen(
                likes = ui.likes,
                currentTrackId = ui.currentTrack?.id,
                likedIds = ui.likedIds,
                topPad = topPad,
                bottomPad = botPad,
                onPlayTrack = { t, q -> vm.playFromQueue(t, q) },
                onToggleLike = vm::toggleLike,
                onOpenArtist = { id -> vm.navigate(AppRoute.Artist(id)) },
                onExport = { vm.openExportModal("likes", "Экспорт любимых") },
                onImport = { vm.openImportModal(true) },
            )

            AppRoute.Downloads -> DownloadsScreen(
                downloads = ui.downloads,
                sortNewest = ui.dlSortNewest,
                topPad = topPad,
                bottomPad = botPad,
                onToggleSort = vm::toggleDownloadSort,
            )

            AppRoute.Library -> {
                val lum = ui.vibePalette.lumen
                val borderCol = Color(
                    red = lum[0].coerceIn(0f, 1f),
                    green = lum[1].coerceIn(0f, 1f),
                    blue = lum[2].coerceIn(0f, 1f),
                    alpha = 0.6f,
                )
                LibraryScreen(
                    likesCount = ui.likes.size,
                    historyCount = ui.history.size,
                    playlists = ui.playlists,
                    importMenuSeen = ui.importMenuSeen,
                    importBorderColor = borderCol,
                    topPad = topPad,
                    bottomPad = botPad,
                    onOpenLikes = { vm.navigate(AppRoute.Likes) },
                    onOpenHistory = { vm.navigate(AppRoute.History) },
                    onOpenImport = { vm.navigate(AppRoute.Import) },
                    onOpenPlaylist = { id -> vm.navigate(AppRoute.Playlist(id)) },
                    onExport = { vm.openExportModal("all", "Экспорт медиатеки") },
                    onImport = { vm.openImportModal(false) },
                )
            }

            AppRoute.Import -> ImportScreen(
                playlists = ui.playlists,
                busy = ui.importBusy,
                statusOk = ui.importStatusOk,
                statusErr = ui.importStatusErr,
                resultPlaylistId = ui.importResultPlaylistId,
                resultLikes = ui.importResultLikes,
                topPad = topPad,
                bottomPad = botPad,
                onRunImport = vm::runExternalImport,
                onClearStatus = vm::clearImportStatus,
                onOpenLikes = { vm.navigate(AppRoute.Likes) },
                onOpenPlaylist = { id -> vm.navigate(AppRoute.Playlist(id)) },
            )

            AppRoute.History -> TrackListDetailScreen(
                title = "История",
                subtitle = null,
                coverUrl = null,
                tracks = ui.history,
                currentTrackId = ui.currentTrack?.id,
                likedIds = ui.likedIds,
                topPad = topPad,
                bottomPad = botPad,
                onPlayTrack = { t, q -> vm.playFromQueue(t, q) },
                onToggleLike = vm::toggleLike,
                onOpenArtist = { id -> vm.navigate(AppRoute.Artist(id)) },
            )

            is AppRoute.Collection -> {
                val col = ui.homeFeed?.collections?.getOrNull(r.index)
                TrackListDetailScreen(
                    title = col?.title ?: "Подборка не найдена",
                    subtitle = col?.let { "${it.subtitle} · ${it.tracks.size} треков" },
                    coverUrl = col?.bestCoverUrl(),
                    tracks = col?.tracks ?: emptyList(),
                    currentTrackId = ui.currentTrack?.id,
                    likedIds = ui.likedIds,
                    topPad = topPad,
                    bottomPad = botPad,
                    onPlayTrack = { t, q -> vm.playFromQueue(t, q) },
                    onToggleLike = vm::toggleLike,
                    onOpenArtist = { id -> vm.navigate(AppRoute.Artist(id)) },
                )
            }

            is AppRoute.Playlist -> {
                val pl = ui.playlists.find { it.id == r.id }
                TrackListDetailScreen(
                    title = pl?.name ?: "Плейлист не найден",
                    subtitle = null,
                    coverUrl = null,
                    tracks = pl?.tracks ?: emptyList(),
                    currentTrackId = ui.currentTrack?.id,
                    likedIds = ui.likedIds,
                    topPad = topPad,
                    bottomPad = botPad,
                    onPlayTrack = { t, q -> vm.playFromQueue(t, q) },
                    onToggleLike = vm::toggleLike,
                    onOpenArtist = { id -> vm.navigate(AppRoute.Artist(id)) },
                )
            }

            is AppRoute.Artist -> ArtistScreen(
                loading = ui.artistLoading,
                profile = ui.artistProfile,
                currentTrackId = ui.currentTrack?.id,
                likedIds = ui.likedIds,
                topPad = topPad,
                bottomPad = botPad,
                onPlayTrack = { t, q -> vm.playFromQueue(t, q) },
                onToggleLike = vm::toggleLike,
                onStartWave = vm::startArtistWave,
                onHeroBoundsChanged = { rect ->
                    holeRadiusDp.value = 20.dp
                    holeRect.value = rect
                },
            )

            is AppRoute.Album -> {
                val det = ui.albumDetail
                TrackListDetailScreen(
                    title = if (ui.albumLoading) "Загружаем..." else det?.album?.title ?: "Альбом не найден",
                    subtitle = det?.let { "${it.album.artist} · ${it.tracks.size} треков" },
                    coverUrl = det?.album?.coverUrl?.let(::heroUrl),
                    tracks = det?.tracks ?: emptyList(),
                    currentTrackId = ui.currentTrack?.id,
                    likedIds = ui.likedIds,
                    topPad = topPad,
                    bottomPad = botPad,
                    onPlayTrack = { t, q -> vm.playFromQueue(t, q) },
                    onToggleLike = vm::toggleLike,
                    onOpenArtist = { id -> vm.navigate(AppRoute.Artist(id)) },
                    onClone = det?.let { d ->
                        { vm.cloneAlbumToPlaylist(d.album.id, d.album.title, d.tracks) }
                    },
                    cloned = det?.album?.id in ui.clonedAlbumIds,
                )
            }

            AppRoute.Equalizer -> EqualizerScreen(
                enabled = ui.settings.eqEnabled,
                bands = ui.settings.eqBands,
                topPad = topPad,
                bottomPad = botPad,
                onToggleEnabled = { vm.setEqEnabled(!ui.settings.eqEnabled) },
                onBandChange = vm::setEqBand,
                onPanelBoundsChanged = { rect ->
                    holeRadiusDp.value = 18.dp
                    holeRect.value = rect
                },
            )

            AppRoute.Settings -> SettingsScreen(
                vibeStyle = ui.vibeStyle,
                quality = ui.settings.quality,
                topPad = topPad,
                bottomPad = botPad,
                onQualityChange = vm::setQuality,
            )
        }

        // Floating Dynamic Island topbar
        MobileTopBar(
            route = ui.route,
            showBack = vm.showTopBack(),
            safeTop = safeTop,
            palette = ui.vibePalette,
            isPlaying = audio.isPlaying,
            starVisible = !ui.fullPlayerOpen && ui.transferModal == null,
            onSearch = { vm.navigate(AppRoute.Search) },
            onHome = { vm.navigate(AppRoute.Home) },
            onBack = { vm.handleBack() },
            onEq = { vm.navigate(AppRoute.Equalizer) },
            onSettings = { vm.navigate(AppRoute.Settings) },
            modifier = Modifier.align(Alignment.TopCenter),
        )

        // Bottom docked stack: floating mini-player + 4-tab bottom nav
        Column(modifier = Modifier.align(Alignment.BottomCenter)) {
            val cur = ui.currentTrack
            if (cur != null) {
                val dur = audio.durationSec.coerceAtLeast(cur.durationSec.toDouble()).coerceAtLeast(1.0)
                val pct = (audio.positionSec / dur).toFloat().coerceIn(0f, 1f)
                MiniPlayer(
                    track = cur,
                    isPlaying = audio.isPlaying,
                    liked = cur.id in ui.likedIds,
                    progress = pct,
                    onOpenFull = vm::openFullPlayer,
                    onToggleLike = { vm.toggleLike(cur) },
                    onTogglePlay = vm.audio::togglePause,
                )
            }
            MobileBottomNav(
                route = ui.route,
                downloadCount = ui.downloads.size,
                safeBottom = safeBottom,
                onNavigate = vm::navigate,
            )
        }

        // Full-screen Player / Lyrics / Similar sheet (uses the exact same live SurfaceView!)
        val cur = ui.currentTrack
        if (ui.fullPlayerOpen && cur != null) {
            FullPlayerSheet(
                track = cur,
                audio = audio,
                liked = cur.id in ui.likedIds,
                likedIds = ui.likedIds,
                shuffle = ui.shuffle,
                repeatMode = ui.repeatMode,
                sheetTab = ui.sheetTab,
                lyricsLoading = ui.lyricsLoading,
                lyricsResult = ui.lyricsResult,
                similarTracks = ui.similarTracks,
                safeTop = safeTop,
                safeBottom = safeBottom,
                onClose = vm::closeFullPlayer,
                onSelectTab = vm::setSheetTab,
                onSeek = vm.audio::seek,
                onTogglePlay = vm.audio::togglePause,
                onNext = { vm.nextTrack(auto = false) },
                onPrev = vm::prevTrack,
                onToggleShuffle = vm::toggleShuffle,
                onCycleRepeat = vm::cycleRepeat,
                onToggleLike = vm::toggleLike,
                onPlaySimilar = { t, q -> vm.playFromQueue(t, q) },
                onOpenArtist = { id -> vm.navigate(AppRoute.Artist(id)) },
            )
        }

        // Surface audio/DRM errors gently above bottom stack
        audio.errorMsg?.let { err ->
            Box(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(bottom = botPad + 8.dp, start = 16.dp, end = 16.dp)
                    .background(Color(0xE62A1318), CircleShape)
                    .clickable { vm.audio.clearError() }
                    .padding(horizontal = 16.dp, vertical = 9.dp),
            ) {
                Text(
                    text = err,
                    color = Color(0xFFFFB4BC),
                    fontSize = 12.sp,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        // QR + cosmos:// transfer modal
        ui.transferModal?.let { modal ->
            TransferModal(
                state = modal,
                onDismiss = vm::closeModal,
                onCopied = vm::markExportCopied,
                onInputChange = vm::setImportInput,
                onSubmitImport = vm::submitImport,
            )
        }
    }
}

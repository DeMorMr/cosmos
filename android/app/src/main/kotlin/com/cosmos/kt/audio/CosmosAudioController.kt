package com.cosmos.kt.audio

import android.content.ComponentName
import android.content.Context
import android.net.Uri
import androidx.core.content.ContextCompat
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.cosmos.kt.data.Track
import com.cosmos.kt.data.heroUrl
import com.google.common.util.concurrent.ListenableFuture
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import java.io.File

data class AudioUiState(
    val isPlaying: Boolean = false,
    val isLoading: Boolean = false,
    val positionSec: Double = 0.0,
    val durationSec: Double = 0.0,
    val endedSeq: Long = 0L,
    val errorMsg: String? = null,
)

class CosmosAudioController(context: Context) {
    private val appCtx = context.applicationContext
    private var controllerFuture: ListenableFuture<MediaController>? = null
    private var player: Player? = null
    private var pendingPlay: Pair<Track, String>? = null
    private val allowedLocalRoot: String by lazy {
        runCatching { File(appCtx.filesDir, "downloads").canonicalPath }.getOrDefault("")
    }

    private val _state = MutableStateFlow(AudioUiState())
    val state: StateFlow<AudioUiState> = _state.asStateFlow()

    init {
        val token = SessionToken(appCtx, ComponentName(appCtx, CosmosPlaybackService::class.java))
        controllerFuture = MediaController.Builder(appCtx, token).buildAsync().also { f ->
            f.addListener(
                {
                    runCatching { f.get() }.onSuccess { mc ->
                        player = mc
                        mc.addListener(listener)
                        syncState(clearError = false)
                        pendingPlay?.let { (t, u) ->
                            pendingPlay = null
                            playUrl(t, u)
                        }
                    }
                },
                ContextCompat.getMainExecutor(appCtx),
            )
        }
    }

    private val listener = object : Player.Listener {
        override fun onIsPlayingChanged(isPlaying: Boolean) {
            if (!isPlaying) AudioReactiveBridge.clear()
            syncState(clearError = false)
        }

        override fun onPlaybackStateChanged(playbackState: Int) {
            if (playbackState == Player.STATE_ENDED) {
                AudioReactiveBridge.clear()
                _state.update {
                    it.copy(
                        isPlaying = false,
                        isLoading = false,
                        endedSeq = it.endedSeq + 1L,
                    )
                }
            } else {
                syncState(clearError = playbackState == Player.STATE_READY)
            }
        }

        override fun onPlayerError(error: PlaybackException) {
            AudioReactiveBridge.clear()
            _state.update {
                it.copy(
                    isPlaying = false,
                    isLoading = false,
                    errorMsg = error.localizedMessage ?: "Ошибка воспроизведения",
                )
            }
        }
    }

    private fun syncState(clearError: Boolean = true) {
        val p = player ?: return
        _state.update { prev ->
            val dur = if (p.duration > 0L) p.duration / 1000.0 else prev.durationSec
            val pos = if (p.currentPosition >= 0L) p.currentPosition / 1000.0 else 0.0
            prev.copy(
                isPlaying = p.isPlaying,
                isLoading = p.playbackState == Player.STATE_BUFFERING,
                positionSec = pos,
                durationSec = dur,
                errorMsg = if (clearError) null else prev.errorMsg,
            )
        }
    }

    fun pollPosition() {
        val p = player ?: return
        val cur = (p.currentPosition.coerceAtLeast(0L)) / 1000.0
        _state.update { prev ->
            if (!p.isPlaying && prev.positionSec == cur) prev
            else {
                val dur = if (p.duration > 0L) p.duration / 1000.0 else prev.durationSec
                prev.copy(positionSec = cur, durationSec = dur, isPlaying = p.isPlaying)
            }
        }
    }

    private fun isAllowedPlaybackUri(url: String): Boolean {
        if (url.startsWith("https://")) return true
        if (url.startsWith("file://") && allowedLocalRoot.isNotEmpty()) {
            val rawPath = Uri.parse(url).path ?: return false
            val canon = runCatching { File(rawPath).canonicalPath }.getOrNull() ?: return false
            return canon.startsWith(allowedLocalRoot + File.separator)
        }
        return false
    }

    fun playUrl(track: Track, url: String) {
        if (!isAllowedPlaybackUri(url)) {
            _state.update { it.copy(isPlaying = false, isLoading = false, errorMsg = "Недопустимый источник аудио") }
            return
        }
        val p = player
        if (p == null) {
            pendingPlay = track to url
            return
        }
        _state.update {
            it.copy(
                isLoading = true,
                positionSec = 0.0,
                durationSec = track.durationSec.toDouble(),
                errorMsg = null,
            )
        }
        val safeArt = track.coverUrl
            ?.takeIf(String::isNotBlank)
            ?.let(::heroUrl)
            ?.takeIf { it.startsWith("https://") }
            ?.let(Uri::parse)
        val meta = MediaMetadata.Builder()
            .setTitle(track.title)
            .setArtist(track.artist)
            .setAlbumTitle(track.album)
            .setArtworkUri(safeArt)
            .build()
        val item = MediaItem.Builder()
            .setMediaId(track.id)
            .setUri(url)
            .setMediaMetadata(meta)
            .build()
        p.setMediaItem(item)
        p.prepare()
        p.play()
    }

    fun clearError() {
        _state.update { it.copy(errorMsg = null) }
    }

    fun togglePause() {
        val p = player ?: return
        if (p.isPlaying || p.playWhenReady) {
            p.playWhenReady = false
            p.pause()
        } else {
            p.play()
        }
        syncState()
    }

    fun seek(sec: Double) {
        val p = player ?: return
        p.seekTo((sec.coerceAtLeast(0.0) * 1000.0).toLong())
        syncState()
    }

    fun applyEq(enabled: Boolean, bandsDb: List<Float>) {
        CosmosPlaybackService.applyEq(enabled, bandsDb)
    }

    fun release() {
        controllerFuture?.let { MediaController.releaseFuture(it) }
        controllerFuture = null
        player = null
    }
}

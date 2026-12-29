package com.cosmos.kt.audio

import android.bluetooth.BluetoothA2dp
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.os.SystemClock
import android.view.KeyEvent
import androidx.annotation.OptIn
import androidx.core.content.ContextCompat
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import java.nio.ByteBuffer
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * Zero-permission, pass-through PCM audio analyzer attached to ExoPlayer's AudioSink.
 * Publishes live smoothed bass / mid / transient punch directly for the vibe shaders.
 */
@OptIn(UnstableApi::class)
object AudioReactiveBridge {
    @Volatile var bass: Float = 0f
    @Volatile var mid: Float = 0f
    @Volatile var punch: Float = 0f

    fun clear() {
        bass = 0f
        mid = 0f
        punch = 0f
    }
}

@OptIn(UnstableApi::class)
private class CosmosMeterAudioProcessor : BaseAudioProcessor() {
    private var lpState = 0f
    private var avgBass = 0f
    private var smoothBass = 0f
    private var smoothMid = 0f
    private var smoothPunch = 0f
    private var sampleRateHz = 44100f
    private var channels = 2

    override fun onConfigure(inputAudioFormat: AudioProcessor.AudioFormat): AudioProcessor.AudioFormat {
        sampleRateHz = inputAudioFormat.sampleRate.coerceAtLeast(8000).toFloat()
        channels = inputAudioFormat.channelCount.coerceAtLeast(1)
        return if (inputAudioFormat.encoding == C.ENCODING_PCM_16BIT) {
            inputAudioFormat
        } else {
            AudioProcessor.AudioFormat.NOT_SET
        }
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        val remaining = inputBuffer.remaining()
        if (remaining == 0) return

        val pos = inputBuffer.position()
        val samples = remaining / 2
        val frames = samples / channels
        val alpha = 1f - exp((-2.0 * PI * 140.0 / sampleRateHz).toFloat())
        var bassSq = 0.0
        var midSq = 0.0
        var cnt = 0
        val step = (frames / 256).coerceAtLeast(1)
        var f = 0
        while (f < frames) {
            val byteIdx = pos + f * channels * 2
            if (byteIdx + 1 >= inputBuffer.limit()) break
            val lo = inputBuffer.get(byteIdx).toInt() and 0xFF
            val hi = inputBuffer.get(byteIdx + 1).toInt()
            val s = ((hi shl 8) or lo) / 32768f
            lpState += alpha * (s - lpState)
            val hp = s - lpState
            bassSq += (lpState * lpState).toDouble()
            midSq += (hp * hp).toDouble()
            cnt++
            f += step
        }
        if (cnt > 0) {
            val rawBass = (sqrt(bassSq / cnt).toFloat() * 3.4f).coerceIn(0f, 1f)
            val rawMid = (sqrt(midSq / cnt).toFloat() * 3.8f).coerceIn(0f, 1f)
            val bK = if (rawBass > smoothBass) 0.42f else 0.14f
            val mK = if (rawMid > smoothMid) 0.36f else 0.14f
            smoothBass += (rawBass - smoothBass) * bK
            smoothMid += (rawMid - smoothMid) * mK
            avgBass += (rawBass - avgBass) * 0.08f
            val transient = ((rawBass - avgBass - 0.06f) * 4.5f).coerceIn(0f, 1f)
            val pK = if (transient > smoothPunch) 0.55f else 0.18f
            smoothPunch += (transient - smoothPunch) * pK

            AudioReactiveBridge.bass = smoothBass
            AudioReactiveBridge.mid = smoothMid
            AudioReactiveBridge.punch = smoothPunch
        }

        val out = replaceOutputBuffer(remaining)
        out.put(inputBuffer)
        out.flip()
    }

    override fun onReset() {
        lpState = 0f
        avgBass = 0f
        smoothBass = 0f
        smoothMid = 0f
        smoothPunch = 0f
        AudioReactiveBridge.clear()
    }
}

/**
 * True 10-band stereo biquad peaking EQ running directly inside ExoPlayer's AudioSink.
 * Unlike Android's legacy 5-band system `Equalizer`, every single slider (32 Hz..16 kHz)
 * genuinely shapes the audio — including deep -12 dB cuts across 32..250 Hz ("water effect")!
 */
@OptIn(UnstableApi::class)
private class CosmosEqAudioProcessor : BaseAudioProcessor() {
    private val freqs = doubleArrayOf(32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0)
    private var sampleRate = 44100.0
    private var channels = 2

    @Volatile private var eqEnabled = true
    @Volatile private var targetBands = FloatArray(10)
    @Volatile private var dirty = true

    private var activeBands = BooleanArray(10)
    private var b0 = DoubleArray(10)
    private var b1 = DoubleArray(10)
    private var b2 = DoubleArray(10)
    private var a1 = DoubleArray(10)
    private var a2 = DoubleArray(10)
    private var headroom = 1.0f
    private var anyActive = false

    // Direct Form II Transposed state per [channel][band]
    private var z1 = Array(2) { DoubleArray(10) }
    private var z2 = Array(2) { DoubleArray(10) }

    fun setParams(enabled: Boolean, bandsDb: List<Float>) {
        eqEnabled = enabled
        val next = FloatArray(10) { i ->
            val v = bandsDb.getOrElse(i) { 0f }
            if (v.isFinite()) v.coerceIn(-12f, 12f) else 0f
        }
        targetBands = next
        dirty = true
    }

    private fun rebuildCoeffs() {
        dirty = false
        val bands = targetBands
        var maxPos = 0f
        var active = false
        val enabled = eqEnabled
        val fs = sampleRate.coerceAtLeast(8000.0)

        for (i in 0 until 10) {
            val db = if (enabled) bands[i] else 0f
            val f0 = freqs[i]
            if (!enabled || kotlin.math.abs(db) < 0.05f || f0 >= fs * 0.45) {
                activeBands[i] = false
                continue
            }
            if (db > maxPos) maxPos = db
            active = true
            activeBands[i] = true

            val q = if (i == 0 || i == 9) 0.9 else 1.41
            val a = 10.0.pow(db / 40.0)
            val w0 = 2.0 * PI * f0 / fs
            val cosW = cos(w0)
            val sinW = sin(w0)
            val alpha = sinW / (2.0 * q)
            val a0 = 1.0 + alpha / a

            b0[i] = (1.0 + alpha * a) / a0
            b1[i] = (-2.0 * cosW) / a0
            b2[i] = (1.0 - alpha * a) / a0
            a1[i] = (-2.0 * cosW) / a0
            a2[i] = (1.0 - alpha / a) / a0
        }
        anyActive = active
        headroom = if (maxPos > 0f) 10.0.pow((-maxPos * 0.35) / 20.0).toFloat() else 1.0f
    }

    override fun onConfigure(inputAudioFormat: AudioProcessor.AudioFormat): AudioProcessor.AudioFormat {
        sampleRate = inputAudioFormat.sampleRate.coerceAtLeast(8000).toDouble()
        channels = inputAudioFormat.channelCount.coerceIn(1, 8)
        z1 = Array(channels) { DoubleArray(10) }
        z2 = Array(channels) { DoubleArray(10) }
        dirty = true
        return if (inputAudioFormat.encoding == C.ENCODING_PCM_16BIT) {
            inputAudioFormat
        } else {
            AudioProcessor.AudioFormat.NOT_SET
        }
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        val remaining = inputBuffer.remaining()
        if (remaining == 0) return
        if (dirty) rebuildCoeffs()

        val out = replaceOutputBuffer(remaining)
        if (!anyActive) {
            out.put(inputBuffer)
            out.flip()
            return
        }

        val chCount = channels
        val h = headroom.toDouble()
        while (inputBuffer.remaining() >= chCount * 2) {
            for (ch in 0 until chCount) {
                val lo = inputBuffer.get().toInt() and 0xFF
                val hi = inputBuffer.get().toInt()
                var x = (((hi shl 8) or lo).toShort() / 32768.0) * h
                val cz1 = z1[ch]
                val cz2 = z2[ch]
                for (b in 0 until 10) {
                    if (!activeBands[b]) continue
                    val y = b0[b] * x + cz1[b]
                    cz1[b] = b1[b] * x - a1[b] * y + cz2[b]
                    cz2[b] = b2[b] * x - a2[b] * y
                    x = y
                }
                val sOut = (x * 32767.0).toInt().coerceIn(-32768, 32767)
                out.put((sOut and 0xFF).toByte())
                out.put(((sOut shr 8) and 0xFF).toByte())
            }
        }
        // Copy any trailing partial frame safely
        if (inputBuffer.hasRemaining()) {
            out.put(inputBuffer)
        }
        out.flip()
    }

    override fun onReset() {
        for (ch in z1.indices) {
            z1[ch].fill(0.0)
            z2[ch].fill(0.0)
        }
        dirty = true
    }
}

class CosmosPlaybackService : MediaSessionService() {
    private var mediaSession: MediaSession? = null
    private var exoPlayer: ExoPlayer? = null
    private val eqProcessor = CosmosEqAudioProcessor()
    private val mainHandler = Handler(Looper.getMainLooper())
    private var audioManager: AudioManager? = null
    private var noisyReceiverRegistered = false
    @Volatile private var lastDisconnectMs = 0L

    private fun pauseForDisconnect() {
        lastDisconnectMs = SystemClock.elapsedRealtime()
        mainHandler.post {
            exoPlayer?.let { p ->
                if (p.playWhenReady || p.isPlaying) {
                    p.playWhenReady = false
                    p.pause()
                }
            }
            AudioReactiveBridge.clear()
        }
    }

    private fun isExternalHeadsetDevice(info: AudioDeviceInfo): Boolean {
        if (!info.isSink) return false
        return when (info.type) {
            AudioDeviceInfo.TYPE_WIRED_HEADSET,
            AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
            AudioDeviceInfo.TYPE_USB_HEADSET,
            AudioDeviceInfo.TYPE_USB_DEVICE,
            AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
            AudioDeviceInfo.TYPE_BLUETOOTH_SCO,
            -> true
            else -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                info.type == AudioDeviceInfo.TYPE_BLE_HEADSET ||
                    info.type == AudioDeviceInfo.TYPE_BLE_SPEAKER
            } else {
                false
            }
        }
    }

    private val audioDeviceCallback = object : AudioDeviceCallback() {
        override fun onAudioDevicesRemoved(removedDevices: Array<out AudioDeviceInfo>) {
            if (removedDevices.any(::isExternalHeadsetDevice)) {
                pauseForDisconnect()
            }
        }
    }

    private val noisyReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            when (intent?.action) {
                AudioManager.ACTION_AUDIO_BECOMING_NOISY -> pauseForDisconnect()
                AudioManager.ACTION_HEADSET_PLUG -> {
                    if (intent.getIntExtra("state", -1) == 0) {
                        pauseForDisconnect()
                    }
                }
                BluetoothA2dp.ACTION_CONNECTION_STATE_CHANGED -> {
                    val state = intent.getIntExtra(BluetoothA2dp.EXTRA_STATE, -1)
                    if (state == BluetoothA2dp.STATE_DISCONNECTED ||
                        state == BluetoothA2dp.STATE_DISCONNECTING
                    ) {
                        pauseForDisconnect()
                    }
                }
            }
        }
    }

    companion object {
        @Volatile private var instance: CosmosPlaybackService? = null
        @Volatile private var pendingEqEnabled = true
        @Volatile private var pendingEqBands: List<Float> = List(10) { 0f }

        fun applyEq(enabled: Boolean, bandsDb: List<Float>) {
            pendingEqEnabled = enabled
            pendingEqBands = bandsDb
            instance?.eqProcessor?.setParams(enabled, bandsDb)
        }
    }

    @OptIn(UnstableApi::class)
    override fun onCreate() {
        super.onCreate()
        instance = this
        eqProcessor.setParams(pendingEqEnabled, pendingEqBands)

        val renderersFactory = object : DefaultRenderersFactory(this) {
            override fun buildAudioSink(
                context: android.content.Context,
                enableFloatOutput: Boolean,
                enableAudioTrackPlaybackParams: Boolean,
            ): AudioSink = DefaultAudioSink.Builder(context)
                // Meter runs first so vibe shaders react smoothly regardless of EQ cuts
                .setAudioProcessors(arrayOf(CosmosMeterAudioProcessor(), eqProcessor))
                .setEnableFloatOutput(enableFloatOutput)
                .setEnableAudioTrackPlaybackParams(enableAudioTrackPlaybackParams)
                .build()
        }
        val player = ExoPlayer.Builder(this, renderersFactory)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
                    .setUsage(C.USAGE_MEDIA)
                    .build(),
                true,
            )
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .setHandleAudioBecomingNoisy(true)
            .build()

        player.addListener(object : Player.Listener {
            override fun onIsPlayingChanged(isPlaying: Boolean) {
                if (!isPlaying) AudioReactiveBridge.clear()
            }
        })

        exoPlayer = player
        audioManager = getSystemService(Context.AUDIO_SERVICE) as? AudioManager
        audioManager?.registerAudioDeviceCallback(audioDeviceCallback, mainHandler)
        val noisyFilter = IntentFilter().apply {
            addAction(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
            addAction(AudioManager.ACTION_HEADSET_PLUG)
            addAction(BluetoothA2dp.ACTION_CONNECTION_STATE_CHANGED)
        }
        runCatching {
            ContextCompat.registerReceiver(
                this,
                noisyReceiver,
                noisyFilter,
                ContextCompat.RECEIVER_EXPORTED,
            )
            noisyReceiverRegistered = true
        }

        mediaSession = MediaSession.Builder(this, player)
            .setCallback(object : MediaSession.Callback {
                override fun onAddMediaItems(
                    mediaSession: MediaSession,
                    controller: MediaSession.ControllerInfo,
                    mediaItems: MutableList<MediaItem>,
                ): ListenableFuture<MutableList<MediaItem>> {
                    val isSelf = controller.uid == Process.myUid()
                    val filtered = mediaItems.filter { item ->
                        val uri = item.localConfiguration?.uri ?: return@filter false
                        val scheme = uri.scheme?.lowercase()
                        if (isSelf) {
                            scheme == "https" || scheme == "file"
                        } else {
                            // Never allow external controllers to inject arbitrary URIs
                            false
                        }
                    }.toMutableList()
                    return Futures.immediateFuture(filtered)
                }

                override fun onMediaButtonEvent(
                    session: MediaSession,
                    controllerInfo: MediaSession.ControllerInfo,
                    mediaButtonEvent: Intent,
                ): Boolean {
                    val key = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                        mediaButtonEvent.getParcelableExtra(Intent.EXTRA_KEY_EVENT, KeyEvent::class.java)
                    } else {
                        @Suppress("DEPRECATION")
                        mediaButtonEvent.getParcelableExtra(Intent.EXTRA_KEY_EVENT)
                    }
                    if (key != null &&
                        (key.keyCode == KeyEvent.KEYCODE_MEDIA_PLAY ||
                            key.keyCode == KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE ||
                            key.keyCode == KeyEvent.KEYCODE_HEADSETHOOK)
                    ) {
                        val elapsedSinceDisconnect = SystemClock.elapsedRealtime() - lastDisconnectMs
                        val noMedia = session.player.mediaItemCount == 0
                        if (noMedia || (lastDisconnectMs > 0L && elapsedSinceDisconnect in 0L..3000L)) {
                            // Ignore stray earbud/BT play pulses right after disconnect or when empty
                            return true
                        }
                    }
                    return super.onMediaButtonEvent(session, controllerInfo, mediaButtonEvent)
                }

                override fun onPlaybackResumption(
                    mediaSession: MediaSession,
                    controller: MediaSession.ControllerInfo,
                ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> {
                    // Never allow OS/Bluetooth reconnects to auto-resume playback unprompted
                    return Futures.immediateFailedFuture(
                        UnsupportedOperationException("Auto-resume disabled")
                    )
                }
            })
            .build()
    }

    @OptIn(UnstableApi::class)
    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? {
        val uid = controllerInfo.uid
        val allowed = uid == Process.myUid() ||
            uid == Process.SYSTEM_UID ||
            controllerInfo.isTrusted
        return if (allowed) mediaSession else null
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        val player = mediaSession?.player
        if (player == null || !player.playWhenReady || !player.isPlaying || player.mediaItemCount == 0) {
            player?.playWhenReady = false
            player?.pause()
            stopSelf()
        }
    }

    override fun onDestroy() {
        instance = null
        AudioReactiveBridge.clear()
        runCatching { audioManager?.unregisterAudioDeviceCallback(audioDeviceCallback) }
        audioManager = null
        if (noisyReceiverRegistered) {
            runCatching { unregisterReceiver(noisyReceiver) }
            noisyReceiverRegistered = false
        }
        mediaSession?.run {
            player.playWhenReady = false
            player.release()
            release()
            mediaSession = null
        }
        exoPlayer = null
        super.onDestroy()
    }
}

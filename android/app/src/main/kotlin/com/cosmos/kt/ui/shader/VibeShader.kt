package com.cosmos.kt.ui.shader

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color as AndroidColor
import android.graphics.Paint
import android.graphics.Path as AndroidPath
import android.graphics.PixelFormat
import android.graphics.PorterDuff
import android.os.Handler
import android.os.HandlerThread
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

object BenchConfig {
    @Volatile var mode: Int = 0
    @Volatile var style: Int = -1
}

/**
 * Overlay gradient for Hero / EQ / Artist cards sitting over the live HWC `SurfaceView`.
 * ZERO shader passes, ZERO ImageReader, ZERO Compose RenderThread redraw!
 */
@Composable
fun VibeCardSurfaceOverlay(modifier: Modifier = Modifier) {
    Box(
        modifier = modifier.background(
            brush = Brush.horizontalGradient(
                0.0f to Color(0x9C0D0F13),
                0.52f to Color.Transparent,
                1.0f to Color.Transparent,
            )
        )
    )
}

/**
 * Exact Tauri / GPUI (`icons.rs`) 7-pointed Cosmos star animation:
 * - calm 18s continuous rotation
 * - staggered 1.4s ease-in-out ray wave (`scaleY 0.76→1.06`, `scaleX 0.94→1.02`, `opacity 0.78→1.0`)
 *
 * Rendered on its own tiny translucent `SurfaceView` using software `lockCanvas()` (~30 Hz)
 * on a dedicated low-priority HandlerThread:
 * - ZERO Compose/Skia full-screen invalidation (idle Compose stays at ~0.3% CPU!)
 * - ZERO extra EGL/GPU context
 * - Crisp anti-aliased vector geometry at native display density
 */
@Composable
fun CosmosStarAnimated(
    isPlaying: Boolean,
    modifier: Modifier = Modifier,
    color: Color = Color.White,
) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val starView = remember(context) {
        CosmosStarSurfaceView(context).apply {
            setStarColor(color.toArgb())
        }
    }

    DisposableEffect(starView, lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_RESUME -> starView.startAnim()
                Lifecycle.Event.ON_PAUSE -> starView.stopAnim()
                else -> Unit
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        if (lifecycleOwner.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) {
            starView.startAnim()
        }
        onDispose {
            lifecycleOwner.lifecycle.removeObserver(observer)
            starView.stopAnim()
        }
    }

    AndroidView(
        factory = { starView },
        modifier = modifier,
        update = { view ->
            view.setStarColor(color.toArgb())
        },
    )
}

private class CosmosStarSurfaceView(context: Context) : SurfaceView(context), SurfaceHolder.Callback {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL
    }
    private val rayPath = AndroidPath()

    @Volatile private var baseColor: Int = AndroidColor.WHITE
    @Volatile private var surfaceReady: Boolean = false
    @Volatile private var running: Boolean = false
    @Volatile private var wantRunning: Boolean = false

    private var thread: HandlerThread? = null
    private var handler: Handler? = null

    private val startNs = System.nanoTime()

    private val drawTask = object : Runnable {
        override fun run() {
            if (!running || !surfaceReady) return
            drawFrame()
            handler?.postDelayed(this, FRAME_MS)
        }
    }

    init {
        setZOrderOnTop(true)
        holder.setFormat(PixelFormat.TRANSLUCENT)
        holder.addCallback(this)
    }

    fun setStarColor(argb: Int) {
        baseColor = argb
    }

    fun startAnim() {
        wantRunning = true
        if (surfaceReady && !running) {
            beginLoop()
        }
    }

    fun stopAnim() {
        wantRunning = false
        endLoop()
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        surfaceReady = true
        // Draw at least one crisp frame immediately even before loop starts.
        drawFrame()
        if (wantRunning && !running) {
            beginLoop()
        }
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        drawFrame()
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        surfaceReady = false
        endLoop()
    }

    @Synchronized
    private fun beginLoop() {
        if (running) return
        running = true
        val t = HandlerThread("CosmosStar", android.os.Process.THREAD_PRIORITY_BACKGROUND)
        t.start()
        val h = Handler(t.looper)
        thread = t
        handler = h
        h.post(drawTask)
    }

    @Synchronized
    private fun endLoop() {
        running = false
        handler?.removeCallbacksAndMessages(null)
        handler = null
        val t = thread
        thread = null
        if (t != null) {
            t.quitSafely()
            if (Thread.currentThread() !== t) {
                try {
                    t.join(150L)
                } catch (_: InterruptedException) {
                    Thread.currentThread().interrupt()
                }
            }
        }
    }

    private fun drawFrame() {
        val h = holder
        val canvas: Canvas = try {
            h.lockCanvas()
        } catch (_: Throwable) {
            return
        } ?: return

        try {
            canvas.drawColor(AndroidColor.TRANSPARENT, PorterDuff.Mode.CLEAR)
            val w = canvas.width.toFloat()
            val ht = canvas.height.toFloat()
            if (w <= 0f || ht <= 0f) return

            val s = minOf(w, ht) / 40f
            val cx = w * 0.5f
            val cy = ht * 0.5f
            val elapsed = (System.nanoTime() - startNs) / 1_000_000_000f
            val rotBase = (elapsed / 18f) * TAU

            val col = baseColor
            val baseA = AndroidColor.alpha(col)
            val r = AndroidColor.red(col)
            val g = AndroidColor.green(col)
            val b = AndroidColor.blue(col)

            // Central hub circle matching CosmosLogo.tsx / icons.rs
            paint.color = col
            canvas.drawCircle(cx, cy, HUB_R * s, paint)

            // Staggered 1.4s ease-in-out ray wave (`scaleY 0.76→1.06`, `scaleX 0.94→1.02`, `opacity 0.78→1.0`)
            for (i in 0 until RAYS) {
                val rawP = (elapsed / 1.4f + i.toFloat() / RAYS) % 1f
                val p = if (rawP < 0f) rawP + 1f else rawP
                val k = if (p <= 0.45f) {
                    smoothStep(p / 0.45f)
                } else {
                    smoothStep((1f - p) / 0.55f)
                }
                val sy = 0.76f + (1.06f - 0.76f) * k
                val sx = 0.94f + (1.02f - 0.94f) * k
                val op = 0.78f + (1.0f - 0.78f) * k

                val ang = rotBase + i * (TAU / RAYS)
                val sa = sin(ang)
                val ca = cos(ang)

                rayPath.reset()
                for (idx in 0 until 4) {
                    val bx = BASE_X[idx] * sx
                    val by = BASE_Y[idx] * sy
                    val xr = bx * ca - by * sa
                    val yr = bx * sa + by * ca
                    val px = cx + xr * s
                    val py = cy + yr * s
                    if (idx == 0) rayPath.moveTo(px, py) else rayPath.lineTo(px, py)
                }
                rayPath.close()

                val rayAlpha = (baseA * op).toInt().coerceIn(0, 255)
                paint.color = AndroidColor.argb(rayAlpha, r, g, b)
                canvas.drawPath(rayPath, paint)
            }
        } finally {
            try {
                h.unlockCanvasAndPost(canvas)
            } catch (_: Throwable) {
                // Surface destroyed mid-frame
            }
        }
    }

    private companion object {
        const val FRAME_MS = 33L // ~30 Hz dedicated tiny 46x46 canvas
        const val RAYS = 7
        const val R_OUT = 17.5f
        const val R_IN = 6.0f
        const val HUB_R = R_IN * 0.92f
        const val TAU = (PI * 2.0).toFloat()
        val HALF_STEP = (PI / RAYS).toFloat()
        val LX = R_IN * sin(-HALF_STEP)
        val LY = -R_IN * cos(-HALF_STEP)
        val RX = R_IN * sin(HALF_STEP)
        val RY = -R_IN * cos(HALF_STEP)
        val BASE_X = floatArrayOf(0f, RX, 0f, LX)
        val BASE_Y = floatArrayOf(-R_OUT, RY, 0f, LY)

        fun smoothStep(t: Float): Float {
            val x = t.coerceIn(0f, 1f)
            return x * x * (3f - 2f * x)
        }
    }
}

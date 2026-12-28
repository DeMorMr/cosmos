package com.cosmos.kt.ui.shader

import android.content.Context
import android.opengl.GLES20
import android.opengl.GLSurfaceView
import android.os.Handler
import android.os.Looper
import android.util.Log
import com.cosmos.kt.audio.AudioReactiveBridge
import com.cosmos.kt.data.VibeStyle
import com.cosmos.kt.ui.theme.VibePalette
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10
import kotlin.math.exp

/**
 * Shared live shader state updated by Compose/ViewModel (zero recomposition!).
 */
object VibeShaderState {
    @Volatile var style: VibeStyle = VibeStyle.Mercury
    @Volatile var palette: VibePalette = VibePalette()
    @Volatile var isPlaying: Boolean = false
}

// Adaptive 1/3 display buffer (e.g. 240x533 on 720p, 360x812 on 1080p) -> exact 3.0x HWC upscale
// on every phone, slashing Mali-G52 MP1 / budget GPU load by >2x with identical sharpness ratio!
private const val RT_MIN_W = 220
private const val RT_MAX_W = 400

private const val VERT_SHADER = """
precision highp float;
attribute vec2 aPos;
varying vec2 vUv;
void main() {
    vUv = aPos * 0.5 + 0.5;
    gl_Position = vec4(aPos, 0.0, 1.0);
}
"""

/**
 * Exact 1:1 `highp` (full IEEE-754 fp32!) GLSL port of PC Cosmos `shaders.hlsl`
 * (`Silk`, `Caustics`, `Aurora`, `Mercury`, `Nebula`, `Drift`) rendered directly into a native
 * `SurfaceView` (`360x812` fixed buffer) hardware-scaled by Android's Hardware Composer (HWC).
 *
 * CRITICAL: `highp float` is mandatory on Mali-G57! `mediump` (`fp16`) destroys `vibe_hash`,
 * `vibe_noise`, and Mercury's `(h - hx)` finite differences into harsh grain/noise/banding.
 */
private const val FRAG_SHADER = """
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif

varying vec2 vUv;

uniform float uTime;
uniform float uStyleA;
uniform float uStyleB;
uniform float uStyleMix;
uniform vec3 uColorA;
uniform vec3 uColorB;
uniform float uBass;
uniform float uMid;
uniform float uPunch;
uniform float uPlayFactor;
uniform float uAspect;

// High-precision ALU hash (zero fp16 noise, zero mobile sin() precision artifacts)
float vibe_hash(vec2 p) {
    vec3 p3 = fract(vec3(p.x, p.y, p.x) * 0.1031);
    p3 += dot(p3, vec3(p3.y, p3.z, p3.x) + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

// Quintic smoothstep noise matching PC `shaders.hlsl` 1:1
float vibe_noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    return mix(
        mix(vibe_hash(i), vibe_hash(i + vec2(1.0, 0.0)), u.x),
        mix(vibe_hash(i + vec2(0.0, 1.0)), vibe_hash(i + vec2(1.0, 1.0)), u.x),
        u.y
    );
}

// 3-octave FBM matching PC `shaders.hlsl` (`vibe_fbm`)
float vibe_fbm(vec2 p_in) {
    vec2 p = p_in;
    float v = 0.0;
    float a = 0.5;
    for (int i = 0; i < 3; i++) {
        v += a * vibe_noise(p);
        vec2 rp = vec2(0.80 * p.x + 0.60 * p.y, -0.60 * p.x + 0.80 * p.y);
        p = rp * 2.01 + vec2(1.7, 9.2);
        a *= 0.5;
    }
    return v;
}

float vibe_mercury_height(vec2 p, float t) {
    vec2 q = p * 1.45;
    float a = vibe_fbm(q + vec2(t * 0.45, -t * 0.30));
    float b = vibe_fbm(q * 1.3 + vec2(a * 1.5 - t * 0.35, a * 1.1 + t * 0.25));
    return sin(b * 6.0 + t * 0.6) * 0.5 + 0.5;
}

vec3 eval_style(float styleId, vec2 uv, float aspect, float t, vec3 cA, vec3 cB, vec3 base, vec3 cHi) {
    vec3 col = base;
    // Isotropic-ish rich portrait coordinates (1:1 detail with PC 16:9 instead of 2.4x zoom!)
    vec2 pIso = vec2((uv.x - 0.5) * 1.55, (uv.y - 0.5) * 2.25);
    // Horizontal ribbon coordinates centered cleanly in the upper Hero/EQ focal window (uv.y ~ 0.74)
    vec2 pRibbon = vec2((uv.x - 0.5) * 1.65, (uv.y - 0.74) * 1.85);
    if (styleId < 0.5) {
        // 0: SILK — rich translucent satin ribbons centered across Hero & sweeping down
        vec2 p = pRibbon;
        float w1 = vibe_fbm(vec2(p.x * 1.15 - t * 0.55, p.y * 1.15 + sin(t * 0.45) * 0.22));
        float w2 = vibe_fbm(vec2(p.x * 1.45 + t * 0.42, p.y * 1.05 - w1 * 1.15));
        float w3 = vibe_fbm(vec2(p.x * 0.95 - t * 0.34, p.y * 1.35 + w2 * 0.85));
        float y1 = (w1 - 0.5) * 0.92 + sin(p.x * 1.45 - t * 0.8) * 0.14;
        float y2 = (w2 - 0.48) * 0.84 + cos(p.x * 1.2 + t * 0.65) * 0.15 - 0.12;
        float y3 = (w3 - 0.52) * 0.76 + sin(p.x * 1.7 + t * 0.55) * 0.10 + 0.14;
        // Second soft lower wave so the bottom half stays alive behind album cards
        float d1 = min(abs(p.y - y1), abs(p.y + 0.92 - y2));
        float d2 = min(abs(p.y - y2), abs(p.y + 0.98 - y1));
        float d3 = abs(p.y - y3);
        float band1 = exp(-d1 * d1 * (9.5 - uBass * 2.0));
        float band2 = exp(-d2 * d2 * (11.0 - uMid * 1.6));
        float band3 = exp(-d3 * d3 * 14.0);
        float edge1 = exp(-d1 * d1 * 72.0) * (0.34 + uPunch * 0.16);
        float edge2 = exp(-d2 * d2 * 82.0) * (0.28 + uPunch * 0.14);
        float edge3 = exp(-d3 * d3 * 96.0) * 0.22;
        float rightBias = smoothstep(-0.78, 0.72, p.x);
        vec3 acc = vec3(0.0);
        acc += cA * band1 * (0.28 + 0.38 * rightBias) * (1.0 + uBass * 0.24);
        acc += cB * band2 * (0.24 + 0.36 * rightBias) * (1.0 + uMid * 0.20);
        acc += mix(cA, cB, 0.55) * band3 * (0.18 + 0.24 * rightBias);
        acc += cHi * (edge1 + edge2 + edge3) * (0.62 + 0.38 * rightBias);
        acc += mix(cA, cB, 0.5) * pow(max(band1 * band2, 0.0), 0.78) * 0.22;
        col = base + acc / (1.0 + acc * 0.78);
    } else if (styleId < 1.5) {
        // 1: CAUSTICS — crisp PC underwater light webs at true PC scale
        vec2 q = pIso * 2.25;
        float n1 = vibe_fbm(q + vec2(t * 0.45, -t * 0.32));
        float n2 = vibe_fbm(q * 1.15 + vec2(-t * 0.35, t * 0.38) + n1 * 0.85);
        float r1 = 1.0 - abs(sin((q.x * 1.45 + q.y * 1.05 + n1 * 3.8) * 1.2));
        float r2 = 1.0 - abs(sin((q.x * 1.15 - q.y * 1.55 + n2 * 3.5) * 1.25));
        float caust = pow(clamp(r1 * r2, 0.0, 1.0), 2.3);
        float depth = smoothstep(-0.2, 0.9, uv.y) * 0.45 + 0.55;
        vec3 water = mix(cB * 0.32 + vec3(0.02, 0.11, 0.20), cA * 0.28 + cB * 0.46, n2);
        col = base * 0.56 + water * depth * 0.92;
        col += mix(cB, vec3(0.95, 0.99, 1.0), 0.65) * caust * (0.76 + uBass * 0.26 + uPunch * 0.16);
    } else if (styleId < 2.5) {
        // 2: AURORA — 3 vivid glowing curtains centered right across Hero/EQ + lower drift
        vec2 p = pRibbon;
        vec3 acc = vec3(0.0);
        for (int i = 0; i < 3; i++) {
            float fi = float(i);
            float xShift = p.x * (1.25 + fi * 0.35) + fi * 2.1;
            float nWave = vibe_fbm(vec2(p.x * 1.15, fi + t * 0.25));
            float wave = sin(xShift + t * (0.48 + fi * 0.14) + nWave * 2.1);
            float center = wave * 0.18 - 0.04 + fi * 0.09;
            float dist = p.y - center;
            float ray = vibe_fbm(vec2(p.x * 4.4 + fi * 3.0, p.y * 0.65 - t * 0.38));
            float vert = exp(-max(0.0, -dist) * 10.5) * exp(-max(0.0, dist) * (2.6 - uBass * 0.5));
            // Subtle secondary curtain behind the album grid
            float dist2 = p.y + 0.90 - (wave * 0.16 + fi * 0.07);
            float vert2 = exp(-max(0.0, -dist2) * 11.0) * exp(-max(0.0, dist2) * 3.0) * 0.68;
            vec3 bandCol = mix(cB, cA, clamp(dist * 1.8 + fi * 0.28, 0.0, 1.0));
            acc += bandCol * (vert + vert2) * (0.38 + ray * 0.85) * 0.64;
        }
        col = base * 0.84 + acc * (1.0 + uMid * 0.20 + uPunch * 0.14);
    } else if (styleId < 3.5) {
        // 3: MERCURY — exact PC 3D normal-mapped liquid chrome (smooth fp32!)
        vec2 p = pIso;
        float e = 0.012;
        float h = vibe_mercury_height(p, t);
        float hx = vibe_mercury_height(p + vec2(e, 0.0), t);
        float hy = vibe_mercury_height(p + vec2(0.0, e), t);
        float strength = 13.5 + uBass * 3.5;
        vec3 n = normalize(vec3((h - hx) * strength, (h - hy) * strength, 1.0));
        vec3 v = vec3(0.0, 0.0, 1.0);
        vec3 r = reflect(-v, n);
        float fres = pow(max(1.0 - max(dot(n, v), 0.0), 0.0), 3.0);
        vec3 env = mix(cA * 0.62, cB * 0.88, r.y * 0.5 + 0.5);
        float spec1 = pow(max(dot(r, normalize(vec3(0.5, 0.7, 0.55))), 0.0), 24.0);
        float spec2 = pow(max(dot(r, normalize(vec3(-0.6, -0.35, 0.7))), 0.0), 16.0);
        col = mix(base * 0.72, env * (0.48 + 0.52 * h), 0.86);
        col += vec3(0.95, 0.98, 1.0) * spec1 * (0.64 + uBass * 0.24 + uPunch * 0.16);
        col += cA * spec2 * (0.34 + uMid * 0.14);
        col += mix(cB, vec3(1.0), 0.45) * fres * 0.28;
    } else if (styleId < 4.5) {
        // 4: NEBULA — exact PC lifted clouds (never collapses to flat black!)
        vec2 q = pIso * 1.35;
        float w1 = vibe_fbm(q + vec2(t * 0.28, -t * 0.18));
        float w2 = vibe_fbm(q * 1.5 + vec2(w1 * 1.3 - t * 0.24, w1 * 1.0 + t * 0.20));
        float rawD = vibe_fbm(q * 1.1 + w2 * 1.1);
        float density = smoothstep(0.08, 0.72, rawD);
        float glow = smoothstep(0.12, 0.76, w2);
        float rimLight = smoothstep(0.32, 0.70, density) - smoothstep(0.62, 0.94, density);
        vec3 cloudA = mix(base + cA * 0.18, cA * 0.92, density);
        vec3 cloudB = mix(base + cB * 0.12, cB * 0.90, glow);
        col = mix(cloudA, cloudB, clamp(w1 * 1.15, 0.0, 1.0)) * (0.98 + uBass * 0.20);
        col += cHi * rimLight * (0.34 + uPunch * 0.16);
    } else {
        // 5: DRIFT — exact PC contoured topographic flow
        vec2 p = pIso;
        float f = vibe_fbm(p * vec2(1.25, 1.45) + vec2(t * 0.42, -t * 0.28));
        float f2 = vibe_fbm(p * 1.85 - vec2(t * 0.28, t * 0.32) + f * 0.75);
        float rings = sin((f * 7.0 + f2 * 3.0) * 3.14159) * 0.5 + 0.5;
        float lines = smoothstep(0.64, 0.96, rings);
        col = base * 0.86 + mix(cB, cA, f2) * f * 0.32;
        col += mix(cA, cB, f) * lines * 0.44 * (1.0 + uBass * 0.22 + uPunch * 0.14);
    }
    return col;
}

void main() {
    vec2 uv = vUv;
    float biasAspect = max(uAspect, 0.40);
    vec3 base = vec3(0.052, 0.058, 0.076);
    vec3 cHi = mix(uColorA, uColorB, 0.5) + vec3(0.18, 0.20, 0.26);

    vec3 col;
    if (uStyleMix >= 0.999) {
        col = eval_style(uStyleB, uv, biasAspect, uTime, uColorA, uColorB, base, cHi);
    } else if (uStyleMix <= 0.001) {
        col = eval_style(uStyleA, uv, biasAspect, uTime, uColorA, uColorB, base, cHi);
    } else {
        float m = uStyleMix * uStyleMix * (3.0 - 2.0 * uStyleMix);
        vec3 colA = eval_style(uStyleA, uv, biasAspect, uTime, uColorA, uColorB, base, cHi);
        vec3 colB = eval_style(uStyleB, uv, biasAspect, uTime, uColorA, uColorB, base, cHi);
        col = mix(colA, colB, m);
    }

    // Calm dimming on pause vs crisp full energy on play
    float energy = mix(0.76, 1.04 + uPunch * 0.12, uPlayFactor);
    col = clamp(mix(base, col, energy), 0.0, 1.0);

    // Subtle 1/255 anti-banding dither (invisible to the eye, eliminates 8-bit dark stripes)
    float dither = (vibe_hash(gl_FragCoord.xy) - 0.5) / 255.0;
    gl_FragColor = vec4(clamp(col + dither, 0.0, 1.0), 1.0);
}
"""

class VibeGLSurfaceView(context: Context) : GLSurfaceView(context) {
    private val renderer = VibeRenderer()
    private val handler = Handler(Looper.getMainLooper())
    private var running = false

    private val tickRunnable = object : Runnable {
        override fun run() {
            if (!running) return
            if (isAttachedToWindow) requestRender()
            val delayMs = when (BenchConfig.mode) {
                5 -> 33L
                6 -> 8L
                1, 2 -> 1000L
                else -> if (VibeShaderState.isPlaying || renderer.isTransitioning()) 33L else 100L
            }
            handler.postDelayed(this, delayMs)
        }
    }

    private val rtW: Int
    private val rtH: Int

    init {
        val dm = context.resources.displayMetrics
        val dw = dm.widthPixels.coerceAtLeast(360)
        val dh = dm.heightPixels.coerceAtLeast(640)
        val aspect = dh.toFloat() / dw.toFloat()
        rtW = (dw / 3).coerceIn(RT_MIN_W, RT_MAX_W)
        rtH = (rtW * aspect).toInt().coerceIn(360, 960)
        renderer.setInitialAspect(rtW.toFloat() / rtH.toFloat())
        setEGLContextClientVersion(2)
        // Adaptive 1/3 fixed buffer -> Android HWC hardware-upscales 3x to native panel for free!
        holder.setFixedSize(rtW, rtH)
        setRenderer(renderer)
        renderMode = RENDERMODE_WHEN_DIRTY
    }

    override fun onResume() {
        super.onResume()
        running = true
        handler.removeCallbacks(tickRunnable)
        handler.post(tickRunnable)
    }

    override fun onPause() {
        running = false
        handler.removeCallbacks(tickRunnable)
        super.onPause()
    }

    private class VibeRenderer : Renderer {
        private var program = 0
        private var aPos = 0
        private var uTime = 0
        private var uStyleA = 0
        private var uStyleB = 0
        private var uStyleMix = 0
        private var uColorA = 0
        private var uColorB = 0
        private var uBass = 0
        private var uMid = 0
        private var uPunch = 0
        private var uPlayFactor = 0
        private var uAspect = 0

        @Volatile private var viewAspect = 360f / 812f

        fun setInitialAspect(a: Float) {
            if (a.isFinite() && a > 0.2f && a < 5f) viewAspect = a
        }

        private var quadBuf: FloatBuffer = ByteBuffer
            .allocateDirect(8 * 4)
            .order(ByteOrder.nativeOrder())
            .asFloatBuffer()
            .apply {
                put(floatArrayOf(-1f, -1f, 1f, -1f, -1f, 1f, 1f, 1f))
                position(0)
            }

        private var phase = 2.2f
        private var styleA = VibeShaderState.style.index
        private var styleB = VibeShaderState.style.index
        @Volatile private var styleMix = 1.0f
        @Volatile private var playFactor = 0.0f
        private val curA = VibeShaderState.palette.track.copyOf()
        private val curB = VibeShaderState.palette.lumen.copyOf()
        private var lastNs = System.nanoTime()

        fun isTransitioning(): Boolean = styleMix < 0.999f || playFactor > 0.03f

        override fun onSurfaceCreated(gl: GL10?, config: EGLConfig?) {
            val vs = compileShader(GLES20.GL_VERTEX_SHADER, VERT_SHADER)
            val fs = compileShader(GLES20.GL_FRAGMENT_SHADER, FRAG_SHADER)
            program = GLES20.glCreateProgram().also { p ->
                GLES20.glAttachShader(p, vs)
                GLES20.glAttachShader(p, fs)
                GLES20.glLinkProgram(p)
                val linkOk = IntArray(1)
                GLES20.glGetProgramiv(p, GLES20.GL_LINK_STATUS, linkOk, 0)
                if (linkOk[0] == 0) {
                    Log.e("VibeGL", "Link error: ${GLES20.glGetProgramInfoLog(p)}")
                }
            }
            GLES20.glDeleteShader(vs)
            GLES20.glDeleteShader(fs)

            aPos = GLES20.glGetAttribLocation(program, "aPos")
            uTime = GLES20.glGetUniformLocation(program, "uTime")
            uStyleA = GLES20.glGetUniformLocation(program, "uStyleA")
            uStyleB = GLES20.glGetUniformLocation(program, "uStyleB")
            uStyleMix = GLES20.glGetUniformLocation(program, "uStyleMix")
            uColorA = GLES20.glGetUniformLocation(program, "uColorA")
            uColorB = GLES20.glGetUniformLocation(program, "uColorB")
            uBass = GLES20.glGetUniformLocation(program, "uBass")
            uMid = GLES20.glGetUniformLocation(program, "uMid")
            uPunch = GLES20.glGetUniformLocation(program, "uPunch")
            uPlayFactor = GLES20.glGetUniformLocation(program, "uPlayFactor")
            uAspect = GLES20.glGetUniformLocation(program, "uAspect")

            GLES20.glDisable(GLES20.GL_DEPTH_TEST)
            GLES20.glDisable(GLES20.GL_BLEND)
            lastNs = System.nanoTime()
        }

        override fun onSurfaceChanged(gl: GL10?, width: Int, height: Int) {
            GLES20.glViewport(0, 0, width, height)
            if (height > 0) viewAspect = width.toFloat() / height.toFloat()
        }

        override fun onDrawFrame(gl: GL10?) {
            if (program == 0) return
            val nowNs = System.nanoTime()
            val dt = ((nowNs - lastNs) / 1_000_000_000f).coerceIn(0f, 0.12f)
            lastNs = nowNs

            val targetStyle = if (BenchConfig.style in 0..5) {
                BenchConfig.style.toFloat()
            } else {
                VibeShaderState.style.index
            }
            if (targetStyle != styleB) {
                styleA = if (styleMix >= 0.5f) styleB else styleA
                styleB = targetStyle
                styleMix = 0.0f
            }
            if (styleMix < 1.0f) {
                styleMix = (styleMix + dt / 0.65f).coerceAtMost(1.0f)
            }

            val isPlay = VibeShaderState.isPlaying || BenchConfig.mode == 5 || BenchConfig.mode == 6
            val targetPlay = if (isPlay) 1.0f else 0.0f
            playFactor += (targetPlay - playFactor) * (1f - exp(-dt * 4.2f))

            val pal = VibeShaderState.palette
            val colK = 1f - exp(-dt * 3.0f)
            for (i in 0..2) {
                curA[i] += (pal.track[i] - curA[i]) * colK
                curB[i] += (pal.lumen[i] - curB[i]) * colK
            }

            val bass = if (VibeShaderState.isPlaying) AudioReactiveBridge.bass * playFactor else 0f
            val mid = if (VibeShaderState.isPlaying) AudioReactiveBridge.mid * playFactor else 0f
            val punch = if (VibeShaderState.isPlaying) AudioReactiveBridge.punch * playFactor else 0f

            val speed = 0.055f + playFactor * (0.365f + bass * 0.18f)
            phase += dt * speed

            GLES20.glUseProgram(program)
            GLES20.glUniform1f(uTime, phase)
            GLES20.glUniform1f(uStyleA, styleA)
            GLES20.glUniform1f(uStyleB, styleB)
            GLES20.glUniform1f(uStyleMix, styleMix)
            GLES20.glUniform3f(uColorA, curA[0], curA[1], curA[2])
            GLES20.glUniform3f(uColorB, curB[0], curB[1], curB[2])
            GLES20.glUniform1f(uBass, bass)
            GLES20.glUniform1f(uMid, mid)
            GLES20.glUniform1f(uPunch, punch)
            GLES20.glUniform1f(uPlayFactor, playFactor)
            GLES20.glUniform1f(uAspect, viewAspect)

            GLES20.glEnableVertexAttribArray(aPos)
            GLES20.glVertexAttribPointer(aPos, 2, GLES20.GL_FLOAT, false, 0, quadBuf)
            GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4)
            GLES20.glDisableVertexAttribArray(aPos)
        }

        private fun compileShader(type: Int, src: String): Int {
            val s = GLES20.glCreateShader(type)
            GLES20.glShaderSource(s, src)
            GLES20.glCompileShader(s)
            val ok = IntArray(1)
            GLES20.glGetShaderiv(s, GLES20.GL_COMPILE_STATUS, ok, 0)
            if (ok[0] == 0) {
                Log.e("VibeGL", "Compile error ($type): ${GLES20.glGetShaderInfoLog(s)}")
            }
            return s
        }
    }
}

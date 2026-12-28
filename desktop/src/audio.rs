use crate::backend::models::Track;
use crate::backend::providers::{ffmpeg_path, soundcloud};
use parking_lot::Mutex;
use reqwest::Client;
use rodio::{Decoder, DeviceSinkBuilder, Player, Source};
use std::fs::File;
use std::io::{BufReader, Cursor, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

const FFT_N: usize = 1024;

fn log_mix(msg: &str) {
    use std::io::Write;
    let ts = chrono::Local::now().format("%H:%M:%S%.3f");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(r"E:\cosmos\cosmos-gpui\automix.log")
    {
        let _ = writeln!(f, "[{}] {}", ts, msg);
    }
}

struct SampleRing {
    buf: [f32; FFT_N],
    write_pos: usize,
    sample_rate: u32,
}

impl Default for SampleRing {
    fn default() -> Self {
        Self {
            buf: [0.0; FFT_N],
            write_pos: 0,
            sample_rate: 44100,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AudioMetrics {
    pub bars: [f32; 48],
    pub chroma: [f32; 12],
    pub sub_bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub energy: f32,
}

impl Default for AudioMetrics {
    fn default() -> Self {
        Self {
            bars: [0.0; 48],
            chroma: [0.0; 12],
            sub_bass: 0.0,
            mid: 0.0,
            treble: 0.0,
            energy: 0.0,
        }
    }
}

struct MeterState {
    smooth: AudioMetrics,
    last_eval: Instant,
}

impl Default for MeterState {
    fn default() -> Self {
        Self {
            smooth: AudioMetrics::default(),
            last_eval: Instant::now(),
        }
    }
}

/// Lock-free per-deck DJ crossover filter gains (`< 160 Hz` low band vs `>= 160 Hz` mid/high band).
pub struct MixFilterParams {
    low_bits: std::sync::atomic::AtomicU32,
    high_bits: std::sync::atomic::AtomicU32,
}

impl MixFilterParams {
    pub fn unity() -> Self {
        Self {
            low_bits: std::sync::atomic::AtomicU32::new(1.0f32.to_bits()),
            high_bits: std::sync::atomic::AtomicU32::new(1.0f32.to_bits()),
        }
    }

    #[inline]
    pub fn set(&self, low: f32, high: f32) {
        self.low_bits.store(low.clamp(0.0, 1.2).to_bits(), Ordering::Relaxed);
        self.high_bits.store(high.clamp(0.0, 1.2).to_bits(), Ordering::Relaxed);
    }

    #[inline]
    pub fn get(&self) -> (f32, f32) {
        (
            f32::from_bits(self.low_bits.load(Ordering::Relaxed)),
            f32::from_bits(self.high_bits.load(Ordering::Relaxed)),
        )
    }
}

const EQ_BAND_FREQS: [f32; 10] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

/// Lock-free shared state for the real-time 10-band RBJ Biquad DSP equalizer.
pub struct EqSharedState {
    enabled: AtomicBool,
    bands_bits: [std::sync::atomic::AtomicU32; 10],
    version: AtomicU64,
}

impl EqSharedState {
    pub fn new() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            bands_bits: std::array::from_fn(|_| std::sync::atomic::AtomicU32::new(0.0f32.to_bits())),
            version: AtomicU64::new(1),
        }
    }

    pub fn update(&self, enabled: bool, bands: [f32; 10]) {
        self.enabled.store(enabled, Ordering::Relaxed);
        for i in 0..10 {
            self.bands_bits[i].store(bands[i].clamp(-24.0, 12.0).to_bits(), Ordering::Relaxed);
        }
        self.version.fetch_add(1, Ordering::Release);
    }

    #[inline]
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    pub fn snapshot(&self) -> (bool, [f32; 10]) {
        let en = self.enabled.load(Ordering::Relaxed);
        let bands = std::array::from_fn(|i| f32::from_bits(self.bands_bits[i].load(Ordering::Relaxed)));
        (en, bands)
    }
}

/// Direct Form II Transposed Biquad filter (numerically rock-solid for audio).
#[derive(Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: [f32; 8],
    z2: [f32; 8],
}

impl Biquad {
    fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: [0.0; 8],
            z2: [0.0; 8],
        }
    }

    fn set_peaking(&mut self, sr: f32, freq: f32, q: f32, gain_db: f32) {
        if gain_db.abs() < 0.05 || freq >= sr * 0.46 {
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            return;
        }
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = std::f32::consts::TAU * freq / sr;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    fn set_low_shelf(&mut self, sr: f32, freq: f32, gain_db: f32) {
        if gain_db.abs() < 0.05 {
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            return;
        }
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = std::f32::consts::TAU * freq / sr;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() * 0.5 * std::f32::consts::SQRT_2;
        let sq = 2.0 * a.sqrt() * alpha;
        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + sq);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - sq);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + sq;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - sq;
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    fn set_high_shelf(&mut self, sr: f32, freq: f32, gain_db: f32) {
        if gain_db.abs() < 0.05 || freq >= sr * 0.47 {
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            return;
        }
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = std::f32::consts::TAU * freq / sr;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() * 0.5 * std::f32::consts::SQRT_2;
        let sq = 2.0 * a.sqrt() * alpha;
        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + sq);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - sq);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + sq;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - sq;
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    #[inline]
    fn process(&mut self, ch: usize, x: f32) -> f32 {
        let y = self.b0 * x + self.z1[ch];
        self.z1[ch] = self.b1 * x - self.a1 * y + self.z2[ch];
        self.z2[ch] = self.b2 * x - self.a2 * y;
        y
    }
}

struct EqBank {
    shared: Arc<EqSharedState>,
    seen_version: u64,
    enabled: bool,
    preamp: f32,
    filters: [Biquad; 10],
    sr: f32,
}

impl EqBank {
    fn new(shared: Arc<EqSharedState>, sr: f32) -> Self {
        let mut bank = Self {
            shared,
            seen_version: 0,
            enabled: false,
            preamp: 1.0,
            filters: [Biquad::identity(); 10],
            sr: sr.max(8000.0),
        };
        bank.sync_if_changed();
        bank
    }

    #[inline]
    fn sync_if_changed(&mut self) {
        let v = self.shared.version();
        if v == self.seen_version {
            return;
        }
        self.seen_version = v;
        let (en, bands) = self.shared.snapshot();
        let any_nonzero = bands.iter().any(|b| b.abs() >= 0.05);
        self.enabled = en && any_nonzero;
        if !self.enabled {
            self.preamp = 1.0;
            return;
        }
        // Smart preamp trim keeps heavy +12 dB boosts clean & distortion-free
        let max_boost = bands.iter().copied().fold(0.0f32, f32::max);
        self.preamp = 10.0f32.powf((-max_boost * 0.45) / 20.0);
        for i in 0..10 {
            if i == 0 {
                // Slightly inward shelf pivot (48 Hz) so the 32 Hz band hits full cut/boost cleanly
                self.filters[i].set_low_shelf(self.sr, 48.0, bands[i]);
            } else if i == 9 {
                // Slightly inward shelf pivot (11 kHz) so the 16 kHz band cuts hiss deeply
                self.filters[i].set_high_shelf(self.sr, 11000.0, bands[i]);
            } else {
                self.filters[i].set_peaking(self.sr, EQ_BAND_FREQS[i], 1.41, bands[i]);
            }
        }
    }

    #[inline]
    fn process_sample(&mut self, ch: usize, mut s: f32) -> f32 {
        if !self.enabled {
            return s;
        }
        s *= self.preamp;
        for f in &mut self.filters {
            s = f.process(ch, s);
        }
        // Soft analog-style saturation guard prevents harsh digital clipping on extreme boosts
        if s > 0.92 {
            0.92 + (s - 0.92).tanh() * 0.08
        } else if s < -0.92 {
            -0.92 + (s + 0.92).tanh() * 0.08
        } else {
            s
        }
    }
}

/// Zero-allocation audio tap that runs the real-time 10-band RBJ Biquad DSP EQ,
/// pushes batches to the FFT ring buffer, supports click-free fade-ins,
/// AND runs a lock-free 1-pole 160 Hz DJ crossover for AutoMix EQ-swap!
struct TapSource<S> {
    inner: S,
    ring: Arc<Mutex<SampleRing>>,
    mix: Option<Arc<MixFilterParams>>,
    eq: EqBank,
    eq_tick: u32,
    lp_alpha: f32,
    lp_state: [f32; 8],
    channels: usize,
    ch_idx: usize,
    acc: f32,
    batch: [f32; 256],
    batch_len: usize,
    fade_in_pos: usize,
    fade_in_total: usize,
}

impl<S: Source<Item = f32>> TapSource<S> {
    fn new(inner: S, ring: Arc<Mutex<SampleRing>>, eq_state: Arc<EqSharedState>) -> Self {
        Self::new_with_mix(inner, ring, eq_state, 0, None)
    }

    fn new_with_fade(
        inner: S,
        ring: Arc<Mutex<SampleRing>>,
        eq_state: Arc<EqSharedState>,
        fade_frames: usize,
    ) -> Self {
        Self::new_with_mix(inner, ring, eq_state, fade_frames, None)
    }

    fn new_with_mix(
        inner: S,
        ring: Arc<Mutex<SampleRing>>,
        eq_state: Arc<EqSharedState>,
        fade_frames: usize,
        mix: Option<Arc<MixFilterParams>>,
    ) -> Self {
        let channels = inner.channels().get().max(1) as usize;
        let sr = inner.sample_rate().get().max(8000);
        ring.lock().sample_rate = sr;
        let lp_alpha = 1.0 - (-std::f32::consts::TAU * 160.0 / sr as f32).exp();
        Self {
            inner,
            ring,
            mix,
            eq: EqBank::new(eq_state, sr as f32),
            eq_tick: 0,
            lp_alpha,
            lp_state: [0.0; 8],
            channels,
            ch_idx: 0,
            acc: 0.0,
            batch: [0.0; 256],
            batch_len: 0,
            fade_in_pos: 0,
            fade_in_total: fade_frames * channels,
        }
    }

    #[inline]
    fn flush_batch(&mut self) {
        if self.batch_len == 0 {
            return;
        }
        if let Some(mut r) = self.ring.try_lock() {
            let mut wp = r.write_pos;
            for i in 0..self.batch_len {
                r.buf[wp] = self.batch[i];
                wp = (wp + 1) & (FFT_N - 1);
            }
            r.write_pos = wp;
        }
        self.batch_len = 0;
    }
}

impl<S: Source<Item = f32>> Iterator for TapSource<S> {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let mut s = self.inner.next()?;
        if self.fade_in_pos < self.fade_in_total {
            let gain = self.fade_in_pos as f32 / self.fade_in_total.max(1) as f32;
            s *= gain;
            self.fade_in_pos += 1;
        }
        // Per-channel 1-pole 160 Hz bass/mid-high split for AutoMix EQ-swap transitions
        let ch = self.ch_idx.min(7);
        // Check lock-free EQ version every 128 samples (~1.4 ms) for instant zero-overhead slider updates
        self.eq_tick = self.eq_tick.wrapping_add(1);
        if (self.eq_tick & 127) == 0 {
            self.eq.sync_if_changed();
        }
        s = self.eq.process_sample(ch, s);
        let lp = self.lp_state[ch] + self.lp_alpha * (s - self.lp_state[ch]);
        self.lp_state[ch] = lp;
        if let Some(mix) = &self.mix {
            let (lg, hg) = mix.get();
            if (lg - 1.0).abs() > 0.002 || (hg - 1.0).abs() > 0.002 {
                let hp = s - lp;
                s = lp * lg + hp * hg;
            }
        }
        self.acc += s;
        self.ch_idx += 1;
        if self.ch_idx >= self.channels {
            let mono = self.acc / self.channels as f32;
            self.acc = 0.0;
            self.ch_idx = 0;
            self.batch[self.batch_len] = mono;
            self.batch_len += 1;
            if self.batch_len >= self.batch.len() {
                self.flush_batch();
            }
        }
        Some(s)
    }
}

impl<S: Source<Item = f32>> Source for TapSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.inner.channels()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.batch_len = 0;
        self.ch_idx = 0;
        self.acc = 0.0;
        self.inner.try_seek(pos)
    }
}

/// Iterative in-place Radix-2 Cooley-Tukey FFT on 1024 real samples (zero heap allocation).
fn compute_fft_mags(ring: &SampleRing, out_mag: &mut [f32; FFT_N / 2]) {
    let mut re = [0.0f32; FFT_N];
    let mut im = [0.0f32; FFT_N];
    let wp = ring.write_pos;
    for i in 0..FFT_N {
        let idx = (wp + i) & (FFT_N - 1);
        let w = 0.5 * (1.0 - (std::f32::consts::TAU * i as f32 / (FFT_N - 1) as f32).cos());
        re[i] = ring.buf[idx] * w;
    }

    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..FFT_N {
        let mut bit = FFT_N >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2usize;
    while len <= FFT_N {
        let ang = -std::f32::consts::TAU / len as f32;
        let wlen_r = ang.cos();
        let wlen_i = ang.sin();
        let half = len >> 1;
        let mut i = 0usize;
        while i < FFT_N {
            let mut wr = 1.0f32;
            let mut wi = 0.0f32;
            for k in 0..half {
                let u_r = re[i + k];
                let u_i = im[i + k];
                let v_r = re[i + k + half] * wr - im[i + k + half] * wi;
                let v_i = re[i + k + half] * wi + im[i + k + half] * wr;
                re[i + k] = u_r + v_r;
                im[i + k] = u_i + v_i;
                re[i + k + half] = u_r - v_r;
                im[i + k + half] = u_i - v_i;
                let nwr = wr * wlen_r - wi * wlen_i;
                wi = wr * wlen_i + wi * wlen_r;
                wr = nwr;
            }
            i += len;
        }
        len <<= 1;
    }

    let norm = 2.0 / (FFT_N as f32 * 0.5);
    for k in 0..(FFT_N / 2) {
        out_mag[k] = (re[k] * re[k] + im[k] * im[k]).sqrt() * norm;
    }
}

#[derive(Debug, Clone)]
pub struct AudioSnapshot {
    pub is_playing: bool,
    pub is_loading: bool,
    pub position_sec: f64,
    pub position_updated_at: Instant,
    pub duration_sec: f64,
    pub volume: f32,
    pub generation: u64,
    pub ended_generation: u64,
    pub error_msg: Option<String>,
    pub active_bitrate_label: Option<String>,
    pub is_local_playback: bool,
    pub is_automixing: bool,
    pub automix_progress: f32,
    pub automix_semitones: i8,
    pub is_drm_mirror: bool,
    pub active_mirror_id: Option<String>,
}

impl Default for AudioSnapshot {
    fn default() -> Self {
        Self {
            is_playing: false,
            is_loading: false,
            position_sec: 0.0,
            position_updated_at: Instant::now(),
            duration_sec: 0.0,
            volume: 0.8,
            generation: 0,
            ended_generation: 0,
            error_msg: None,
            active_bitrate_label: None,
            is_local_playback: false,
            is_automixing: false,
            automix_progress: 0.0,
            automix_semitones: 0,
            is_drm_mirror: false,
            active_mirror_id: None,
        }
    }
}

#[derive(Clone)]
struct HlsPlan {
    init_url: String,
    segs: Vec<(String, f64)>,
    total_dur: f64,
}

#[derive(Clone)]
struct ActiveHlsStream {
    http: Client,
    rt: tokio::runtime::Handle,
    init_bytes: Arc<Vec<u8>>,
    segs: Vec<(String, f64)>,
    seek_seq: Arc<AtomicU64>,
}

fn resolve_m3u8_uri(base_url: &str, uri: &str) -> String {
    let uri = uri.trim();
    if uri.starts_with("https://") {
        uri.to_string()
    } else if uri.starts_with("http://") || uri.starts_with("//") || uri.contains("..") {
        String::new()
    } else if let Some(pos) = base_url.rfind('/') {
        let resolved = format!("{}/{}", &base_url[..pos], uri.trim_start_matches('/'));
        if resolved.starts_with("https://") {
            resolved
        } else {
            String::new()
        }
    } else {
        String::new()
    }
}

fn parse_fmp4_m3u8(body: &str, base_url: &str) -> Option<HlsPlan> {
    let mut init_url = None;
    let mut segs = Vec::new();
    let mut pending_dur = 10.0f64;
    let mut total_dur = 0.0f64;

    for raw in body.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            if let Some(i) = rest.find("URI=\"") {
                let tail = &rest[i + 5..];
                if let Some(end) = tail.find('"') {
                    let u = resolve_m3u8_uri(base_url, &tail[..end]);
                    if !u.is_empty() {
                        init_url = Some(u);
                    }
                }
            }
        } else if let Some(rest) = line.strip_prefix("#EXTINF:") {
            if let Some(num) = rest.split(',').next() {
                if let Ok(d) = num.trim().parse::<f64>() {
                    pending_dur = d.max(0.1);
                }
            }
        } else if !line.starts_with('#') {
            let u = resolve_m3u8_uri(base_url, line);
            if !u.is_empty() {
                segs.push((u, pending_dur));
                total_dur += pending_dur;
            }
        }
    }

    let init_url = init_url?;
    if segs.is_empty() {
        return None;
    }
    Some(HlsPlan {
        init_url,
        segs,
        total_dur,
    })
}

const MAX_HLS_SEGMENT_BYTES: usize = 8 * 1024 * 1024;

fn is_http_url(url: &str) -> bool {
    url.starts_with("https://")
}

async fn fetch_bytes_fast(http: &Client, url: &str) -> Option<Vec<u8>> {
    if !is_http_url(url) {
        return None;
    }
    let resp = http.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    if resp.content_length().unwrap_or(0) > MAX_HLS_SEGMENT_BYTES as u64 {
        return None;
    }
    let b = resp.bytes().await.ok()?;
    if b.is_empty() || b.len() > MAX_HLS_SEGMENT_BYTES {
        return None;
    }
    Some(b.to_vec())
}

fn concat_fmp4_segment(init: &[u8], seg: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(init.len() + seg.len());
    out.extend_from_slice(init);
    out.extend_from_slice(seg);
    out
}

enum AudioCmd {
    LoadLocal {
        path: PathBuf,
        duration_sec: f64,
        generation: u64,
        crossfade_sec: f32,
        eq_swap: bool,
        pitch_shift_st: i8,
        out_bpm: f32,
        is_hard: bool,
    },
    LoadBytes {
        bytes: Vec<u8>,
        duration_sec: f64,
        generation: u64,
        bitrate_label: Option<String>,
    },
    LoadHlsReady {
        first_chunk: Vec<u8>,
        duration_sec: f64,
        generation: u64,
        hls_done: Arc<AtomicBool>,
        bitrate_label: Option<String>,
    },
    LoadContinuousStream {
        pipe: SharedStreamPipe,
        pcm_shared: Arc<Mutex<PcmF32Buffer>>,
        pcm_stop: Arc<AtomicBool>,
        sample_rate: u32,
        channels: u16,
        duration_sec: f64,
        seek_sec: f64,
        start_playing: bool,
        generation: u64,
        hls_state: Option<ActiveHlsStream>,
        expected_seek_seq: u64,
        bitrate_label: Option<String>,
        crossfade_sec: f32,
        eq_swap: bool,
        pitch_shift_st: i8,
        out_bpm: f32,
        is_hard: bool,
    },
    AppendHlsSegment {
        chunk: Vec<u8>,
        generation: u64,
    },
    LoadReadyFfmpeg {
        child: Child,
        initial: Vec<u8>,
        url: String,
        duration_sec: f64,
        seek_sec: f64,
        generation: u64,
        bitrate_label: Option<String>,
    },
    Pause,
    Resume,
    Seek(f64),
    SetVolume(f32),
    Stop {
        generation: u64,
    },
}

struct ActivePlayback {
    generation: u64,
    duration_sec: f64,
    is_playing: bool,
    is_loaded: bool,
    base_pos_sec: f64,
    started_at: Option<Instant>,
    active_url: Option<String>,
    active_local_path: Option<PathBuf>,
    active_bytes: Option<Arc<Vec<u8>>>,
    active_hls: Option<ActiveHlsStream>,
    active_local_stop: Option<Arc<AtomicBool>>,
    bitrate_label: Option<String>,
    child: Option<Child>,
    hls_done: Arc<AtomicBool>,
}

impl ActivePlayback {
    fn new() -> Self {
        Self {
            generation: 0,
            duration_sec: 0.0,
            is_playing: false,
            is_loaded: false,
            base_pos_sec: 0.0,
            started_at: None,
            active_url: None,
            active_local_path: None,
            active_bytes: None,
            active_hls: None,
            active_local_stop: None,
            bitrate_label: None,
            child: None,
            hls_done: Arc::new(AtomicBool::new(true)),
        }
    }

    fn stop_local_decoder(&mut self) {
        if let Some(st) = self.active_local_stop.take() {
            st.store(true, Ordering::Relaxed);
        }
    }

    fn kill_child(&mut self) {
        if let Some(mut c) = self.child.take() {
            // Reap asynchronously so the audio control thread never blocks on WaitForSingleObject!
            std::thread::spawn(move || {
                let _ = c.kill();
                let _ = c.wait();
            });
        }
    }

    fn current_pos(&self) -> f64 {
        let mut p = self.base_pos_sec;
        if self.is_playing {
            if let Some(t) = self.started_at {
                p += t.elapsed().as_secs_f64();
            }
        }
        if self.duration_sec > 0.0 {
            p.clamp(0.0, self.duration_sec)
        } else {
            p.max(0.0)
        }
    }
}

/// Zero-copy `Read + Seek` wrapper around `Arc<Vec<u8>>` so local MP3 decode & seek never clone 4 MB!
struct ArcBytes {
    data: Arc<Vec<u8>>,
    pos: usize,
}

impl ArcBytes {
    fn new(data: Arc<Vec<u8>>) -> Self {
        Self { data, pos: 0 }
    }
}

impl Read for ArcBytes {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        let n = (self.data.len() - self.pos).min(buf.len());
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

impl std::io::Seek for ArcBytes {
    fn seek(&mut self, style: std::io::SeekFrom) -> std::io::Result<u64> {
        let len = self.data.len() as i64;
        let next = match style {
            std::io::SeekFrom::Start(n) => n as i64,
            std::io::SeekFrom::End(n) => len + n,
            std::io::SeekFrom::Current(n) => self.pos as i64 + n,
        };
        if next < 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid seek before start",
            ));
        }
        self.pos = (next as usize).min(self.data.len());
        Ok(self.pos as u64)
    }
}

pub struct AudioEngine {
    cmd_tx: mpsc::Sender<AudioCmd>,
    snap: Arc<Mutex<AudioSnapshot>>,
    ring: Arc<Mutex<SampleRing>>,
    eq_state: Arc<EqSharedState>,
    meter: Mutex<MeterState>,
    generation: Arc<AtomicU64>,
    volume_bits: AtomicU64,
    shutdown: Arc<AtomicBool>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<AudioCmd>();
        let cmd_tx_bg = cmd_tx.clone();
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let ring = Arc::new(Mutex::new(SampleRing::default()));
        let eq_state = Arc::new(EqSharedState::new());
        let generation = Arc::new(AtomicU64::new(0));
        let shutdown = Arc::new(AtomicBool::new(false));
        let snap_bg = snap.clone();
        let ring_bg = ring.clone();
        let eq_bg = eq_state.clone();
        let gen_bg = generation.clone();
        let shutdown_bg = shutdown.clone();

        std::thread::Builder::new()
            .name("cosmos-audio".to_string())
            .spawn(move || audio_thread_main(cmd_rx, cmd_tx_bg, snap_bg, ring_bg, eq_bg, gen_bg, shutdown_bg))
            .expect("failed to spawn cosmos-audio thread");

        Self {
            cmd_tx,
            snap,
            ring,
            eq_state,
            meter: Mutex::new(MeterState::default()),
            generation,
            volume_bits: AtomicU64::new((0.8f32).to_bits() as u64),
            shutdown,
        }
    }

    /// Updates the live 10-band RBJ Biquad DSP equalizer lock-free (instant audible change!).
    pub fn set_eq(&self, enabled: bool, bands: [f32; 10]) {
        self.eq_state.update(enabled, bands);
    }

    /// Computes live 1024-pt FFT spectrum metrics at ~60 Hz without blocking the audio callback thread!
    pub fn metrics(&self) -> AudioMetrics {
        let is_playing = self.snap.lock().is_playing;
        let mut ms = self.meter.lock();
        let dt = ms.last_eval.elapsed().as_secs_f32();
        if dt < 0.016 {
            // Between 60 Hz FFT steps: return smoothed snapshot immediately (zero lock on ring buffer!)
            return ms.smooth.clone();
        }
        let dt = dt.clamp(0.0, 0.05);
        ms.last_eval = Instant::now();

        if !is_playing {
            let decay = (-dt * 10.0).exp();
            for b in &mut ms.smooth.bars {
                *b *= decay;
            }
            ms.smooth.sub_bass *= decay;
            ms.smooth.mid *= decay;
            ms.smooth.treble *= decay;
            ms.smooth.energy *= decay;
            return ms.smooth.clone();
        }

        // Copy samples in <0.5 µs and DROP the lock immediately BEFORE computing the FFT!
        let mut local_ring = SampleRing::default();
        let sr = {
            let r = self.ring.lock();
            local_ring.buf = r.buf;
            local_ring.write_pos = r.write_pos;
            local_ring.sample_rate = r.sample_rate;
            r.sample_rate as f32
        };
        let mut mags = [0.0f32; FFT_N / 2];
        compute_fft_mags(&local_ring, &mut mags);
        let hz_per_bin = sr / FFT_N as f32;

        // Map FFT magnitude to musical [0..1] dB range (-50 dB .. +4 dB) so loud tracks show crisp peaks & valleys
        let mag_to_unit = |m: f32| -> f32 {
            let db = 20.0 * m.max(1e-5).log10();
            ((db + 48.0) / 48.0).clamp(0.0, 1.0)
        };

        // 48 log-spaced visual spectrum bars (40 Hz .. 15 kHz)
        let f_min = 42.0f32;
        let f_max = (sr * 0.42).min(15500.0);
        let ratio = (f_max / f_min).powf(1.0 / 48.0);
        let atk = 1.0 - (-dt * 28.0).exp();
        let rel = 1.0 - (-dt * 8.5).exp();

        let mut raw_bars = [0.0f32; 48];
        for i in 0..48 {
            let f0 = f_min * ratio.powi(i as i32);
            let f1 = f0 * ratio;
            let b0 = ((f0 / hz_per_bin).floor() as usize).clamp(1, FFT_N / 2 - 1);
            let b1 = ((f1 / hz_per_bin).ceil() as usize).clamp(b0 + 1, FFT_N / 2);
            let mut peak = 0.0f32;
            let mut sum = 0.0f32;
            for b in b0..b1 {
                let v = mags[b];
                if v > peak {
                    peak = v;
                }
                sum += v;
            }
            let avg = sum / (b1 - b0) as f32;
            // Balanced spectral tilt: tame booming sub-bass slightly, let snares & hats sparkle
            let tilt = 0.72 + (i as f32 / 47.0) * 0.45;
            let val = (mag_to_unit(peak * 0.55 + avg * 0.45) * tilt).powf(1.35).clamp(0.0, 1.0);
            raw_bars[i] = val;
            let cur = ms.smooth.bars[i];
            ms.smooth.bars[i] = cur + (val - cur) * if val > cur { atk } else { rel };
        }

        // True sub-bass (45..140 Hz) kick/808 energy band
        let band_avg = |f_lo: f32, f_hi: f32| -> f32 {
            let b0 = ((f_lo / hz_per_bin).floor() as usize).clamp(1, FFT_N / 2 - 1);
            let b1 = ((f_hi / hz_per_bin).ceil() as usize).clamp(b0 + 1, FFT_N / 2);
            let mut s = 0.0f32;
            let mut p = 0.0f32;
            for b in b0..b1 {
                s += mags[b];
                if mags[b] > p {
                    p = mags[b];
                }
            }
            mag_to_unit((s / (b1 - b0) as f32) * 0.45 + p * 0.55)
        };

        let raw_sub = band_avg(45.0, 140.0);
        let raw_mid = band_avg(260.0, 2000.0);
        let raw_treb = band_avg(2800.0, 12000.0);
        let raw_en = (raw_sub * 0.45 + raw_mid * 0.35 + raw_treb * 0.20).clamp(0.0, 1.0);

        let b_atk = 1.0 - (-dt * 32.0).exp();
        let b_rel = 1.0 - (-dt * 7.5).exp();
        ms.smooth.sub_bass += (raw_sub - ms.smooth.sub_bass) * if raw_sub > ms.smooth.sub_bass { b_atk } else { b_rel };
        ms.smooth.mid += (raw_mid - ms.smooth.mid) * if raw_mid > ms.smooth.mid { atk } else { rel };
        ms.smooth.treble += (raw_treb - ms.smooth.treble) * if raw_treb > ms.smooth.treble { atk } else { rel };
        ms.smooth.energy += (raw_en - ms.smooth.energy) * if raw_en > ms.smooth.energy { atk } else { rel };

        // Fold FFT harmonic energy (82 Hz .. 2093 Hz) into 12-semitone chromagram for live key detection
        let mut chroma = [0.0f32; 12];
        let b_lo = ((82.0 / hz_per_bin).floor() as usize).max(1);
        let b_hi = ((2093.0 / hz_per_bin).ceil() as usize).min(FFT_N / 2);
        for b in b_lo..b_hi {
            let m = mags[b];
            if m > 1e-4 {
                let freq = b as f32 * hz_per_bin;
                let midi = (12.0 * (freq / 440.0).log2() + 69.0).round() as i32;
                let pc = midi.rem_euclid(12) as usize;
                chroma[pc] += m * m;
            }
        }
        let max_c = chroma.iter().copied().fold(0.0f32, f32::max);
        if max_c > 1e-6 {
            for v in &mut chroma {
                *v /= max_c;
            }
        }
        ms.smooth.chroma = chroma;

        ms.smooth.clone()
    }

    pub fn snapshot(&self) -> AudioSnapshot {
        self.snap.lock().clone()
    }

    pub fn current_generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub fn next_generation(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn set_loading(&self, generation: u64, duration_sec: f64) {
        {
            let mut r = self.ring.lock();
            r.buf = [0.0; FFT_N];
            r.write_pos = 0;
        }
        {
            let mut ms = self.meter.lock();
            ms.smooth = AudioMetrics::default();
            ms.last_eval = Instant::now();
        }
        let mut s = self.snap.lock();
        if s.generation <= generation {
            s.generation = generation;
            s.is_loading = true;
            s.is_playing = false;
            s.position_sec = 0.0;
            s.position_updated_at = Instant::now();
            s.duration_sec = duration_sec;
            s.error_msg = None;
            s.active_bitrate_label = None;
            s.is_local_playback = false;
            s.is_drm_mirror = false;
            s.active_mirror_id = None;
        }
    }

    pub fn set_error(&self, generation: u64, msg: String) {
        log_mix(&format!("ERROR gen={} cur={} msg={}", generation, self.current_generation(), msg));
        if self.current_generation() != generation {
            return;
        }
        let mut s = self.snap.lock();
        s.is_loading = false;
        s.is_playing = false;
        s.error_msg = Some(msg);
    }

// SoundCloud CloudFront signed `Policy` (`AWS:EpochTime`) expires in ~120s despite the outer
// `?expires=` query param showing +2h! Keep cache strictly shorter than 120s and always retry fresh on 403/404.
const STREAM_URL_CACHE_TTL_SECS: u64 = 75;

fn cache_insert_url(
    url_cache: &Arc<Mutex<std::collections::HashMap<String, (String, Instant)>>>,
    id: String,
    url: String,
) {
    let mut m = url_cache.lock();
    m.retain(|_, (_, ts)| ts.elapsed() < Duration::from_secs(Self::STREAM_URL_CACHE_TTL_SECS));
    if m.len() >= 64 {
        m.clear();
    }
    m.insert(id, (url, Instant::now()));
}
    pub fn prefetch_track_async(
        self: &Arc<Self>,
        rt: &tokio::runtime::Runtime,
        http: Client,
        track: Track,
        url_cache: Arc<Mutex<std::collections::HashMap<String, (String, Instant)>>>,
    ) {
        if track.is_local {
            return;
        }
        let tid = track.active_source.id.clone();
        if let Some((_, ts)) = url_cache.lock().get(&tid) {
            if ts.elapsed() < Duration::from_secs(Self::STREAM_URL_CACHE_TTL_SECS) {
                return;
            }
        }
        rt.spawn(async move {
            if let Ok(u) =
                soundcloud::resolve_stream_url(&http, &tid, &track.active_source.url).await
            {
                Self::cache_insert_url(&url_cache, tid, u);
            }
        });
    }
}

/// Offline Krumhansl-Schmuckler 24-key matcher shared by live DSP and next-track pre-analysis.
pub fn estimate_key_from_chroma(chroma: &[f64; 12]) -> (u8, bool) {
    const MAJ: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MIN: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let total: f64 = chroma.iter().sum();
    if total < 0.8 {
        return (255, false);
    }
    let c_mean = total / 12.0;
    let corr = |profile: &[f64; 12], shift: usize| -> f64 {
        let p_mean: f64 = profile.iter().sum::<f64>() / 12.0;
        let mut num = 0.0;
        let mut da = 0.0;
        let mut db = 0.0;
        for i in 0..12 {
            let x = chroma[(i + shift) % 12] - c_mean;
            let y = profile[i] - p_mean;
            num += x * y;
            da += x * x;
            db += y * y;
        }
        let den = (da * db).sqrt();
        if den > 1e-9 { num / den } else { -1.0 }
    };
    let mut best = (255u8, false);
    let mut best_score = 0.28f64;
    for pc in 0..12 {
        let sm = corr(&MAJ, pc);
        if sm > best_score {
            best_score = sm;
            best = (pc as u8, false);
        }
        let sn = corr(&MIN, pc);
        if sn > best_score {
            best_score = sn;
            best = (pc as u8, true);
        }
    }
    best
}

/// Fast offline FFT profiler: analyzes up to `max_sec` (~12s) of audio in ~10-20 ms
/// to populate `key_pc`, `key_minor`, `bpm`, `energy`, `sub_bass`, `mid`, `treble`, `centroid`, `dyn_range`
/// BEFORE AutoMix starts — so Key Match + radio stutter work even on brand-new tracks!
fn analyze_decoder_profile<S: Source<Item = f32>>(
    track_id: &str,
    mut src: S,
    max_sec: f64,
) -> Option<crate::backend::db::AudioProfile> {
    let ch = src.channels().get().max(1) as usize;
    let sr = src.sample_rate().get().max(8000);
    let hz_per_bin = sr as f32 / FFT_N as f32;
    let max_frames = (sr as f64 * max_sec) as usize;
    let hop = 2048usize; // ~21 windows/sec at 44.1 kHz

    let mut ring = SampleRing {
        buf: [0.0; FFT_N],
        write_pos: 0,
        sample_rate: sr,
    };
    let mut mags = [0.0f32; FFT_N / 2];
    let mut frames = 0usize;
    let mut since_hop = 0usize;
    let mut samples = 0u64;
    let mut sum_e = 0.0f64;
    let mut sum_sub = 0.0f64;
    let mut sum_mid = 0.0f64;
    let mut sum_treb = 0.0f64;
    let mut sum_cent = 0.0f64;
    let mut min_e = 1.0f32;
    let mut max_e = 0.0f32;
    let mut prev_sub = 0.0f32;
    let mut last_onset_frame: Option<usize> = None;
    let mut bpm_sum = 0.0f64;
    let mut bpm_cnt = 0u64;
    let mut chroma_sum = [0.0f64; 12];

    let mag_to_unit = |m: f32| -> f32 {
        let db = 20.0 * m.max(1e-5).log10();
        ((db + 48.0) / 48.0).clamp(0.0, 1.0)
    };
    let band_avg = |mags: &[f32; FFT_N / 2], f_lo: f32, f_hi: f32| -> f32 {
        let b0 = ((f_lo / hz_per_bin).floor() as usize).clamp(1, FFT_N / 2 - 1);
        let b1 = ((f_hi / hz_per_bin).ceil() as usize).clamp(b0 + 1, FFT_N / 2);
        let mut s = 0.0f32;
        let mut p = 0.0f32;
        for b in b0..b1 {
            s += mags[b];
            if mags[b] > p {
                p = mags[b];
            }
        }
        mag_to_unit((s / (b1 - b0) as f32) * 0.45 + p * 0.55)
    };

    let b_lo = ((82.0 / hz_per_bin).floor() as usize).max(1);
    let b_hi = ((2093.0 / hz_per_bin).ceil() as usize).min(FFT_N / 2);

    while frames < max_frames {
        let mut acc = 0.0f32;
        let mut got = 0usize;
        for _ in 0..ch {
            if let Some(s) = src.next() {
                acc += s;
                got += 1;
            } else {
                break;
            }
        }
        if got < ch {
            break;
        }
        ring.buf[ring.write_pos] = acc / ch as f32;
        ring.write_pos = (ring.write_pos + 1) & (FFT_N - 1);
        frames += 1;
        since_hop += 1;

        if frames >= FFT_N && since_hop >= hop {
            since_hop = 0;
            compute_fft_mags(&ring, &mut mags);
            let sub = band_avg(&mags, 45.0, 140.0);
            let mid = band_avg(&mags, 260.0, 2000.0);
            let treb = band_avg(&mags, 2800.0, 12000.0);
            let energy = (sub * 0.45 + mid * 0.35 + treb * 0.20).clamp(0.0, 1.0);
            if energy < 0.02 {
                prev_sub = sub;
                continue;
            }
            samples += 1;
            sum_e += energy as f64;
            sum_sub += sub as f64;
            sum_mid += mid as f64;
            sum_treb += treb as f64;
            if energy < min_e {
                min_e = energy;
            }
            if energy > max_e {
                max_e = energy;
            }
            let mut num = 0.0f64;
            let mut den = 0.0f64;
            for b in b_lo..b_hi {
                let m = mags[b];
                if m > 1e-4 {
                    let freq = b as f32 * hz_per_bin;
                    let midi = (12.0 * (freq / 440.0).log2() + 69.0).round() as i32;
                    let pc = midi.rem_euclid(12) as usize;
                    chroma_sum[pc] += (m * m) as f64 * energy as f64;
                    num += m as f64 * freq as f64;
                    den += m as f64;
                }
            }
            if den > 1e-4 {
                sum_cent += ((num / den - 82.0) / 2011.0).clamp(0.0, 1.0);
            }
            let rise = sub - prev_sub;
            prev_sub = sub;
            if rise > 0.09 && sub > 0.42 {
                if let Some(prev_f) = last_onset_frame {
                    let dt = (frames - prev_f) as f64 / sr as f64;
                    if dt >= 0.28 {
                        let mut bpm = 60.0 / dt;
                        while bpm < 70.0 {
                            bpm *= 2.0;
                        }
                        while bpm > 175.0 {
                            bpm *= 0.5;
                        }
                        if (70.0..=175.0).contains(&bpm) {
                            bpm_sum += bpm;
                            bpm_cnt += 1;
                        }
                        last_onset_frame = Some(frames);
                    }
                } else {
                    last_onset_frame = Some(frames);
                }
            }
        }
    }

    if samples < 12 {
        return None;
    }
    let n = samples as f64;
    let (key_pc, key_minor) = estimate_key_from_chroma(&chroma_sum);
    let mut out_prof_opt = Some(crate::backend::db::AudioProfile {
        track_id: track_id.to_string(),
        energy: (sum_e / n) as f32,
        sub_bass: (sum_sub / n) as f32,
        mid: (sum_mid / n) as f32,
        treble: (sum_treb / n) as f32,
        centroid: (sum_cent / n) as f32,
        bpm: if bpm_cnt >= 3 {
            (bpm_sum / bpm_cnt as f64) as f32
        } else {
            0.0
        },
        dyn_range: (max_e - min_e).clamp(0.0, 1.0),
        outro_quiet_sec: 0.0,
        key_pc,
        key_minor,
        updated_at: 0,
    });
    out_prof_opt.take()
}

/// Pre-analyzes up to ~12 seconds of an upcoming track in background (local file OR
/// SoundCloud fMP4 HLS `init.mp4 + seg0`) so Key Match, BPM & radio stutter work even on FIRST play!
pub fn preanalyze_track_profile_async_impl(
    rt: &tokio::runtime::Runtime,
    http: Client,
    track: Track,
    local_path: Option<PathBuf>,
    url_cache: Arc<Mutex<std::collections::HashMap<String, (String, Instant)>>>,
) -> async_channel::Receiver<Option<crate::backend::db::AudioProfile>> {
    let (tx, rx) = async_channel::bounded(1);
    rt.spawn(async move {
        let tid_db = track.id.clone();
        if let Some(p) = local_path.filter(|p| p.exists()) {
            let prof = tokio::task::spawn_blocking(move || {
                let f = File::open(&p).ok()?;
                let dec = Decoder::new(BufReader::with_capacity(64 * 1024, f)).ok()?;
                analyze_decoder_profile(&tid_db, dec, 14.0)
            })
            .await
            .ok()
            .flatten();
            let _ = tx.send(prof).await;
            return;
        }
        if track.is_local {
            let _ = tx.send(None).await;
            return;
        }
        let sc_id = track.active_source.id.clone();
        let cached_url = url_cache.lock().get(&sc_id).and_then(|(u, ts)| {
            if ts.elapsed() < Duration::from_secs(AudioEngine::STREAM_URL_CACHE_TTL_SECS) {
                Some(u.clone())
            } else {
                None
            }
        });
        let url = match cached_url {
            Some(u) => u,
            None => match soundcloud::resolve_stream_url(&http, &sc_id, &track.active_source.url).await {
                Ok(u) => {
                    AudioEngine::cache_insert_url(&url_cache, sc_id, u.clone());
                    u
                }
                Err(_) => {
                    let _ = tx.send(None).await;
                    return;
                }
            },
        };
        if !url.contains(".m3u8") {
            let _ = tx.send(None).await;
            return;
        }
        let resp = match http.get(&url).send().await {
            Ok(r) if r.status().is_success() => r,
            _ => {
                let _ = tx.send(None).await;
                return;
            }
        };
        let Ok(txt) = resp.text().await else {
            let _ = tx.send(None).await;
            return;
        };
        let Some(plan) = parse_fmp4_m3u8(&txt, &url) else {
            let _ = tx.send(None).await;
            return;
        };
        let (init_opt, seg0_opt) = tokio::join!(
            fetch_bytes_fast(&http, &plan.init_url),
            fetch_bytes_fast(&http, &plan.segs[0].0),
        );
        let (Some(init_b), Some(seg0_b)) = (init_opt, seg0_opt) else {
            let _ = tx.send(None).await;
            return;
        };
        let chunk = concat_fmp4_segment(&init_b, &seg0_b);
        let prof = tokio::task::spawn_blocking(move || {
            let dec = Decoder::builder()
                .with_data(Cursor::new(chunk))
                .with_hint("mp4")
                .build()
                .ok()?;
            analyze_decoder_profile(&tid_db, dec, 12.0)
        })
        .await
        .ok()
        .flatten();
        let _ = tx.send(prof).await;
    });
    rx
}

impl AudioEngine {
    pub fn preanalyze_track_profile_async(
        &self,
        rt: &tokio::runtime::Runtime,
        http: Client,
        track: Track,
        local_path: Option<PathBuf>,
        url_cache: Arc<Mutex<std::collections::HashMap<String, (String, Instant)>>>,
    ) -> async_channel::Receiver<Option<crate::backend::db::AudioProfile>> {
        preanalyze_track_profile_async_impl(rt, http, track, local_path, url_cache)
    }

    /// Resolves local offline file or SoundCloud stream (with DRM-free mirror fallback)
    /// and spawns decoding OFF the audio control thread so track switching is always instant!
    #[allow(dead_code)]
    pub fn play_track_async(
        self: &Arc<Self>,
        rt: &tokio::runtime::Runtime,
        http: Client,
        track: Track,
        local_path: Option<PathBuf>,
        generation: u64,
    ) {
        self.play_track_with_mix_async(
            rt,
            http,
            track,
            local_path,
            generation,
            Arc::new(Mutex::new(std::collections::HashMap::new())),
            0.0,
            false,
            0,
            128.0,
            false,
        );
    }

    pub fn play_track_cached_async(
        self: &Arc<Self>,
        rt: &tokio::runtime::Runtime,
        http: Client,
        track: Track,
        local_path: Option<PathBuf>,
        generation: u64,
        url_cache: Arc<Mutex<std::collections::HashMap<String, (String, Instant)>>>,
    ) {
        self.play_track_with_mix_async(rt, http, track, local_path, generation, url_cache, 0.0, false, 0, 128.0, false);
    }

    /// Dual-deck DJ AutoMix transition: resolves incoming track in background, then smoothly
    /// crossfades outgoing deck -> incoming deck using punchy DJ curves, 160 Hz bass EQ-swap,
    /// early audible harmonic pitch ramp (`pitch_shift_st` in `-3..=+3`), and optional radio micro-stutter on hard tracks!
    pub fn play_track_with_mix_async(
        self: &Arc<Self>,
        rt: &tokio::runtime::Runtime,
        http: Client,
        track: Track,
        local_path: Option<PathBuf>,
        generation: u64,
        url_cache: Arc<Mutex<std::collections::HashMap<String, (String, Instant)>>>,
        crossfade_sec: f32,
        eq_swap: bool,
        pitch_shift_st: i8,
        out_bpm: f32,
        is_hard: bool,
    ) {
        if crossfade_sec <= 0.1 {
            self.set_loading(generation, track.duration_sec as f64);
        } else {
            // Keep outgoing deck alive and playing smoothly while incoming track resolves!
            let mut s = self.snap.lock();
            if s.generation <= generation {
                s.generation = generation;
                s.error_msg = None;
            }
        }
        let engine = self.clone();

        rt.spawn(async move {
            if engine.current_generation() != generation {
                return;
            }

            // 1. Offline-first: play local downloaded file directly from disk (instant)!
            if let Some(path) = local_path {
                if path.exists() {
                    let _ = engine.cmd_tx.send(AudioCmd::LoadLocal {
                        path,
                        duration_sec: track.duration_sec as f64,
                        generation,
                        crossfade_sec,
                        eq_swap,
                        pitch_shift_st,
                        out_bpm,
                        is_hard,
                    });
                    return;
                }
            }

            // 2. Check prefetched stream URL cache first (<=75s TTL, below CloudFront's 120s Policy!),
            //    and automatically evict + re-resolve fresh if a cached signed URL returns 403/404.
            let mut active_track = track.clone();
            let mut resolved_url = String::new();
            let mut used_cache = false;
            for attempt in 0..2 {
                let cached_url = if attempt == 0 {
                    let m = url_cache.lock();
                    m.get(&active_track.active_source.id)
                        .filter(|(_, ts)| ts.elapsed() < Duration::from_secs(Self::STREAM_URL_CACHE_TTL_SECS))
                        .map(|(u, _)| u.clone())
                } else {
                    url_cache.lock().remove(&active_track.active_source.id);
                    None
                };
                used_cache = cached_url.is_some();

                resolved_url = if let Some(u) = cached_url {
                    u
                } else {
                    let stream_res = soundcloud::resolve_stream_url(
                        &http,
                        &active_track.active_source.id,
                        &active_track.active_source.url,
                    )
                    .await;

                    match stream_res {
                        Ok(u) => {
                            Self::cache_insert_url(&url_cache, active_track.active_source.id.clone(), u.clone());
                            u
                        }
                        Err(err) if err.to_lowercase().contains("drm") => {
                            {
                                let mut s = engine.snap.lock();
                                if s.generation == generation {
                                    s.is_drm_mirror = true;
                                }
                            }
                            if let Some(mirror) = soundcloud::find_unencrypted_mirror(&http, &track).await
                            {
                                if engine.current_generation() != generation {
                                    return;
                                }
                                {
                                    let mut s = engine.snap.lock();
                                    if s.generation == generation {
                                        s.is_drm_mirror = true;
                                        s.active_mirror_id = Some(mirror.id.clone());
                                    }
                                }
                                active_track = mirror;
                                match soundcloud::resolve_stream_url(
                                    &http,
                                    &active_track.active_source.id,
                                    &active_track.active_source.url,
                                )
                                .await
                                {
                                    Ok(u) => {
                                        Self::cache_insert_url(&url_cache, active_track.active_source.id.clone(), u.clone());
                                        u
                                    }
                                    Err(e) => {
                                        engine.set_error(generation, e);
                                        return;
                                    }
                                }
                            } else {
                                engine.set_error(
                                    generation,
                                    "Трек защищён DRM, незашифрованный перезалив не найден".to_string(),
                                );
                                return;
                            }
                        }
                        Err(err) => {
                            engine.set_error(generation, err);
                            return;
                        }
                    }
                };

                if engine.current_generation() != generation {
                    return;
                }

                // Quick m3u8 probe: if a cached CloudFront signed URL expired early (403/404), re-resolve fresh!
                let is_hls_probe = resolved_url.contains(".m3u8") || resolved_url.contains("/playlist");
                if is_hls_probe && used_cache {
                    let ok = match http.get(&resolved_url).send().await {
                        Ok(r) => r.status().is_success(),
                        Err(_) => false,
                    };
                    if !ok {
                        continue;
                    }
                }
                break;
            }
            let _ = used_cache;

            if engine.current_generation() != generation {
                return;
            }

            let dur = if active_track.duration_sec > 0 {
                active_track.duration_sec as f64
            } else {
                track.duration_sec as f64
            };
            let is_hls = resolved_url.contains(".m3u8") || resolved_url.contains("/playlist");

            // 3. FAST PATH: Pure-Rust parallel fMP4 AAC HLS over warm reqwest keep-alive pool!
            // Zero ffmpeg spawn, fetches init.mp4 + data000.m4s in parallel (94ms TTFB vs 2.15s ffmpeg!).
            if is_hls {
                if let Ok(resp) = http.get(&resolved_url).send().await {
                    if resp.status().is_success() {
                        if let Ok(m3u8_text) = resp.text().await {
                            if let Some(plan) = parse_fmp4_m3u8(&m3u8_text, &resolved_url) {
                                if engine.current_generation() != generation {
                                    return;
                                }
                                let (init_opt, seg0_opt) = tokio::join!(
                                    fetch_bytes_fast(&http, &plan.init_url),
                                    fetch_bytes_fast(&http, &plan.segs[0].0),
                                );
                                if let (Some(init_bytes), Some(seg0_bytes)) = (init_opt, seg0_opt) {
                                    if engine.current_generation() != generation {
                                        return;
                                    }
                                    let eff_dur = if dur > 0.0 { dur } else { plan.total_dur };

                                    // 3a. TRUE GAPLESS fMP4 AAC STREAM:
                                    // Feed init.mp4 ONCE + seg0 + seg1 + ... into ONE continuous symphonia
                                    // decoder on a background thread -> PCM f32 ring buffer!
                                    // Zero MDCT decoder resets, zero 10-second segment clicks, 0 ffmpeg!
                                    let init_arc = Arc::new(init_bytes);
                                    let seek_seq = Arc::new(AtomicU64::new(0));
                                    let hls_state = ActiveHlsStream {
                                        http: http.clone(),
                                        rt: tokio::runtime::Handle::current(),
                                        init_bytes: init_arc.clone(),
                                        segs: plan.segs.clone(),
                                        seek_seq: seek_seq.clone(),
                                    };
                                    if let Some((pipe, pcm_shared, pcm_stop, sr, ch)) =
                                        spawn_hls_pipeline(
                                            Some(engine.clone()),
                                            http.clone(),
                                            init_arc.clone(),
                                            seg0_bytes.clone(),
                                            plan.segs.clone(),
                                            1,
                                            0.0,
                                            generation,
                                            seek_seq,
                                            0,
                                        )
                                    {
                                        let _ = engine.cmd_tx.send(AudioCmd::LoadContinuousStream {
                                            pipe,
                                            pcm_shared,
                                            pcm_stop,
                                            sample_rate: sr,
                                            channels: ch,
                                            duration_sec: eff_dur,
                                            seek_sec: 0.0,
                                            start_playing: true,
                                            generation,
                                            hls_state: Some(hls_state),
                                            expected_seek_seq: 0,
                                            bitrate_label: Some("160k AAC".to_string()),
                                            crossfade_sec,
                                            eq_swap,
                                            pitch_shift_st,
                                            out_bpm,
                                            is_hard,
                                        });
                                        return;
                                    }

                                    // 3b. Fallback: per-segment decode if symphonia refuses non-seekable probe
                                    let first_chunk = concat_fmp4_segment(&init_arc, &seg0_bytes);
                                    if Decoder::new(Cursor::new(first_chunk.clone())).is_ok() {
                                        let hls_done = Arc::new(AtomicBool::new(plan.segs.len() <= 1));
                                        let _ = engine.cmd_tx.send(AudioCmd::LoadHlsReady {
                                            first_chunk,
                                            duration_sec: eff_dur,
                                            generation,
                                            hls_done: hls_done.clone(),
                                            bitrate_label: Some("160k AAC".to_string()),
                                        });
                                        if plan.segs.len() > 1 {
                                            let eng_bg = engine.clone();
                                            let http_bg = http.clone();
                                            let init_fb = init_arc.clone();
                                            let segs = plan.segs;
                                            let done_bg = hls_done;
                                            tokio::spawn(async move {
                                                for (seg_url, _) in segs.into_iter().skip(1) {
                                                    if eng_bg.current_generation() != generation {
                                                        break;
                                                    }
                                                    if let Some(sb) = fetch_bytes_fast(&http_bg, &seg_url).await {
                                                        if eng_bg.current_generation() != generation {
                                                            break;
                                                        }
                                                        let chunk = concat_fmp4_segment(&init_fb, &sb);
                                                        let _ = eng_bg.cmd_tx.send(AudioCmd::AppendHlsSegment {
                                                            chunk,
                                                            generation,
                                                        });
                                                    }
                                                }
                                                done_bg.store(true, Ordering::Release);
                                            });
                                        }
                                        return;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if engine.current_generation() != generation {
                return;
            }

            // 4. Fallback for progressive MP3 / legacy TS HLS: spawn ffmpeg OFF cosmos-audio thread.
            let url_bg = resolved_url.clone();
            let spawn_res = tokio::task::spawn_blocking(move || spawn_ffmpeg_pcm_pipe(&url_bg, 0.0))
                .await
                .unwrap_or_else(|e| Err(format!("spawn error: {}", e)));

            match spawn_res {
                Ok((mut child, initial)) => {
                    if engine.current_generation() != generation {
                        std::thread::spawn(move || {
                            let _ = child.kill();
                            let _ = child.wait();
                        });
                        return;
                    }
                    let _ = engine.cmd_tx.send(AudioCmd::LoadReadyFfmpeg {
                        child,
                        initial,
                        url: resolved_url,
                        duration_sec: dur,
                        seek_sec: 0.0,
                        generation,
                        bitrate_label: Some(if is_hls {
                            "HLS".to_string()
                        } else {
                            "128k MP3".to_string()
                        }),
                    });
                }
                Err(e) => engine.set_error(generation, e),
            }
        });
    }

    pub fn toggle_pause(&self) {
        let is_playing = self.snap.lock().is_playing;
        if is_playing {
            self.pause();
        } else {
            self.resume();
        }
    }

    pub fn pause(&self) {
        let _ = self.cmd_tx.send(AudioCmd::Pause);
    }

    pub fn resume(&self) {
        let _ = self.cmd_tx.send(AudioCmd::Resume);
    }

    pub fn seek(&self, sec: f64) {
        let _ = self.cmd_tx.send(AudioCmd::Seek(sec.max(0.0)));
    }

    pub fn set_volume(&self, vol: f32) {
        let v = vol.clamp(0.0, 1.0);
        self.volume_bits.store(v.to_bits() as u64, Ordering::SeqCst);
        self.snap.lock().volume = v;
        let _ = self.cmd_tx.send(AudioCmd::SetVolume(v));
    }

    #[allow(dead_code)]
    pub fn stop(&self) {
        let gen = self.next_generation();
        let _ = self.cmd_tx.send(AudioCmd::Stop { generation: gen });
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
    }
}

fn spawn_ffmpeg_pcm_pipe(url: &str, seek_sec: f64) -> Result<(Child, Vec<u8>), String> {
    let ff = ffmpeg_path();
    let mut cmd = Command::new(ff);
    cmd.args(["-hide_banner", "-loglevel", "error"]);
    if seek_sec > 0.5 {
        cmd.args(["-ss", &format!("{:.2}", seek_sec)]);
    }
    if is_http_url(url) {
        // Prevent remote m3u8 playlists from reading local files via ffmpeg
        cmd.args(["-protocol_whitelist", "http,https,tcp,tls,crypto"]);
        cmd.args(["-http_persistent", "1", "-reconnect", "1", "-reconnect_delay_max", "2"]);
    }
    cmd.args([
        "-i",
        url,
        "-vn",
        "-ac",
        "2",
        "-ar",
        "44100",
        "-f",
        "s16le",
        "pipe:1",
    ]);
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить ffmpeg: {}", e))?;

    // Fast prebuffer (~90 ms) so audio begins immediately while background reader builds 3s cushion!
    let mut initial = Vec::with_capacity(24 * 1024);
    if let Some(stdout) = child.stdout.as_mut() {
        let mut buf = [0u8; 8192];
        let deadline = Instant::now() + Duration::from_secs(6);
        while initial.len() < 16384 && Instant::now() < deadline {
            match stdout.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => initial.extend_from_slice(&buf[..n]),
                Err(_) => break,
            }
        }
    }
    if initial.is_empty() {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Поток не вернул аудиоданные".to_string());
    }
    Ok((child, initial))
}

struct StreamPipeState {
    bytes: std::collections::VecDeque<u8>,
    eof: bool,
    aborted: bool,
}

#[derive(Clone)]
struct SharedStreamPipe {
    inner: Arc<(std::sync::Mutex<StreamPipeState>, std::sync::Condvar)>,
}

impl SharedStreamPipe {
    fn new(init: &[u8], seg0: &[u8]) -> Self {
        let mut bytes = std::collections::VecDeque::with_capacity(init.len() + seg0.len() + 65536);
        bytes.extend(init);
        bytes.extend(seg0);
        Self {
            inner: Arc::new((
                std::sync::Mutex::new(StreamPipeState {
                    bytes,
                    eof: false,
                    aborted: false,
                }),
                std::sync::Condvar::new(),
            )),
        }
    }

    fn push(&self, data: &[u8]) {
        let (lock, cv) = &*self.inner;
        if let Ok(mut st) = lock.lock() {
            if !st.aborted {
                st.bytes.extend(data);
                cv.notify_all();
            }
        }
    }

    fn finish_eof(&self) {
        let (lock, cv) = &*self.inner;
        if let Ok(mut st) = lock.lock() {
            st.eof = true;
            cv.notify_all();
        }
    }

    fn abort(&self) {
        let (lock, cv) = &*self.inner;
        if let Ok(mut st) = lock.lock() {
            st.aborted = true;
            st.eof = true;
            st.bytes.clear();
            cv.notify_all();
        }
    }

    fn buffered_len(&self) -> usize {
        self.inner.0.lock().map(|s| s.bytes.len()).unwrap_or(0)
    }
}

impl Read for SharedStreamPipe {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let (lock, cv) = &*self.inner;
        let mut st = lock
            .lock()
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "lock poisoned"))?;
        while st.bytes.is_empty() && !st.eof && !st.aborted {
            st = cv
                .wait(st)
                .map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "lock poisoned"))?;
        }
        if st.aborted || (st.bytes.is_empty() && st.eof) {
            return Ok(0);
        }
        let n = st.bytes.len().min(buf.len());
        let (a, b) = st.bytes.as_slices();
        let n1 = a.len().min(n);
        buf[..n1].copy_from_slice(&a[..n1]);
        if n > n1 {
            buf[n1..n].copy_from_slice(&b[..(n - n1)]);
        }
        st.bytes.drain(..n);
        Ok(n)
    }
}

impl std::io::Seek for SharedStreamPipe {
    fn seek(&mut self, _style: std::io::SeekFrom) -> std::io::Result<u64> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "continuous HLS stream is not seekable",
        ))
    }
}

struct PcmF32Buffer {
    samples: std::collections::VecDeque<f32>,
    eof: bool,
}

/// Non-blocking f32 PCM ring buffer drained by WASAPI in 4096-sample frame-aligned batches
/// (~21 locks/sec) and filled by `cosmos-hls-decode`.
struct BufferedF32Source {
    shared: Arc<Mutex<PcmF32Buffer>>,
    pipe: Option<SharedStreamPipe>,
    stop: Arc<AtomicBool>,
    sample_rate: u32,
    channels: u16,
    local: Vec<f32>,
    local_pos: usize,
    last_sample: f32,
    in_underrun: bool,
    recover_fade_pos: usize,
    recover_fade_total: usize,
    done: bool,
}

impl Drop for BufferedF32Source {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(p) = self.pipe.take() {
            p.abort();
        }
    }
}

impl Iterator for BufferedF32Source {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.local_pos < self.local.len() {
            let mut s = self.local[self.local_pos];
            self.local_pos += 1;
            if self.recover_fade_pos < self.recover_fade_total {
                s *= self.recover_fade_pos as f32 / self.recover_fade_total as f32;
                self.recover_fade_pos += 1;
            }
            self.last_sample = s;
            return Some(s);
        }
        if self.done {
            return None;
        }
        self.local.clear();
        self.local_pos = 0;
        let ch = self.channels.max(1) as usize;
        let mut st = self.shared.lock();
        let mut avail = st.samples.len().min(4096);
        avail -= avail % ch;
        if avail > 0 {
            self.local.extend(st.samples.drain(..avail));
            drop(st);
            if self.in_underrun {
                // Smooth ~5 ms fade-in after any buffer dip so recovery never clicks!
                self.in_underrun = false;
                self.recover_fade_pos = 0;
                self.recover_fade_total = 256 * ch;
            }
            let mut s = self.local[0];
            self.local_pos = 1;
            if self.recover_fade_pos < self.recover_fade_total {
                s *= self.recover_fade_pos as f32 / self.recover_fade_total as f32;
                self.recover_fade_pos += 1;
            }
            self.last_sample = s;
            return Some(s);
        }
        if st.eof {
            self.done = true;
            return None;
        }
        // Smooth exponential decay avoids audible pops if the network briefly stalls
        self.in_underrun = true;
        self.last_sample *= 0.992;
        Some(self.last_sample)
    }
}

impl rodio::Source for BufferedF32Source {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        std::num::NonZeroU16::new(self.channels.max(1)).unwrap()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        std::num::NonZeroU32::new(self.sample_rate.max(8000)).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

/// Spawns a dedicated background decoder thread (`cosmos-local-decode`) for local MP3/FLAC/M4A
/// files, filling a pre-allocated ~6.5s f32 PCM ring buffer (`BufferedF32Source`).
/// This keeps ALL `symphonia` decoding, disk reads, and seeking COMPLETELY OFF the real-time
/// WASAPI callback thread — eliminating 1-3s Bluetooth A2DP / scheduler audio dropouts!
fn spawn_local_bytes_pipeline(
    bytes: Arc<Vec<u8>>,
    seek_sec: f64,
) -> Option<(Arc<Mutex<PcmF32Buffer>>, Arc<AtomicBool>, u32, u16, f64)> {
    let pcm_shared = Arc::new(Mutex::new(PcmF32Buffer {
        samples: std::collections::VecDeque::with_capacity(640_000),
        eof: false,
    }));
    let pcm_bg = pcm_shared.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = stop.clone();
    let (ready_tx, ready_rx) = mpsc::channel::<Option<(u32, u16, f64)>>();

    std::thread::Builder::new()
        .name("cosmos-local-decode".to_string())
        .spawn(move || {
            let mut dec = match Decoder::new(ArcBytes::new(bytes)) {
                Ok(d) => d,
                Err(_) => {
                    let _ = ready_tx.send(None);
                    pcm_bg.lock().eof = true;
                    return;
                }
            };
            let sr = dec.sample_rate().get().max(8000);
            let ch = dec.channels().get().max(1);
            let total_dur = dec.total_duration().map(|d| d.as_secs_f64()).unwrap_or(0.0);
            if seek_sec > 0.05 {
                let target = Duration::from_secs_f64(seek_sec);
                if dec.try_seek(target).is_err() {
                    let to_skip = (seek_sec * sr as f64 * ch as f64) as usize;
                    for _ in 0..to_skip {
                        if stop_bg.load(Ordering::Relaxed) || dec.next().is_none() {
                            break;
                        }
                    }
                }
            }
            // Pre-decode ~280 ms (24576 interleaved samples) before playback starts!
            let mut pre = Vec::with_capacity(24576);
            for _ in 0..24576 {
                if stop_bg.load(Ordering::Relaxed) {
                    break;
                }
                if let Some(s) = dec.next() {
                    pre.push(s);
                } else {
                    break;
                }
            }
            if pre.is_empty() && !stop_bg.load(Ordering::Relaxed) {
                let _ = ready_tx.send(None);
                pcm_bg.lock().eof = true;
                return;
            }
            {
                let mut st = pcm_bg.lock();
                st.samples.extend(pre);
            }
            let _ = ready_tx.send(Some((sr, ch, total_dur)));

            let ch_usize = ch.max(1) as usize;
            let max_samples = ((sr as usize) * ch_usize * 6).min(620_000);
            let mut batch = Vec::with_capacity(4096);
            while !stop_bg.load(Ordering::Relaxed) {
                if pcm_bg.lock().samples.len() >= max_samples {
                    std::thread::sleep(Duration::from_millis(12));
                    continue;
                }
                batch.clear();
                let mut hit_eof = false;
                for _ in 0..4096 {
                    match dec.next() {
                        Some(s) => batch.push(s),
                        None => {
                            hit_eof = true;
                            break;
                        }
                    }
                }
                let aligned = batch.len() - (batch.len() % ch_usize);
                if aligned > 0 {
                    pcm_bg.lock().samples.extend(batch[..aligned].iter().copied());
                }
                if hit_eof {
                    break;
                }
            }
            pcm_bg.lock().eof = true;
        })
        .ok()?;

    match ready_rx.recv_timeout(Duration::from_millis(3000)).ok()? {
        Some((sr, ch, dur)) => Some((pcm_shared, stop, sr, ch, dur)),
        None => {
            stop.store(true, Ordering::Relaxed);
            None
        }
    }
}

fn spawn_local_file_pipeline(
    path: PathBuf,
    seek_sec: f64,
) -> Option<(Arc<Mutex<PcmF32Buffer>>, Arc<AtomicBool>, u32, u16, f64)> {
    let pcm_shared = Arc::new(Mutex::new(PcmF32Buffer {
        samples: std::collections::VecDeque::with_capacity(640_000),
        eof: false,
    }));
    let pcm_bg = pcm_shared.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = stop.clone();
    let (ready_tx, ready_rx) = mpsc::channel::<Option<(u32, u16, f64)>>();

    std::thread::Builder::new()
        .name("cosmos-local-decode".to_string())
        .spawn(move || {
            let f = match File::open(&path) {
                Ok(f) => f,
                Err(_) => {
                    let _ = ready_tx.send(None);
                    pcm_bg.lock().eof = true;
                    return;
                }
            };
            let mut dec = match Decoder::new(BufReader::with_capacity(128 * 1024, f)) {
                Ok(d) => d,
                Err(_) => {
                    let _ = ready_tx.send(None);
                    pcm_bg.lock().eof = true;
                    return;
                }
            };
            let sr = dec.sample_rate().get().max(8000);
            let ch = dec.channels().get().max(1);
            let total_dur = dec.total_duration().map(|d| d.as_secs_f64()).unwrap_or(0.0);
            if seek_sec > 0.05 {
                let target = Duration::from_secs_f64(seek_sec);
                if dec.try_seek(target).is_err() {
                    let to_skip = (seek_sec * sr as f64 * ch as f64) as usize;
                    for _ in 0..to_skip {
                        if stop_bg.load(Ordering::Relaxed) || dec.next().is_none() {
                            break;
                        }
                    }
                }
            }
            let mut pre = Vec::with_capacity(24576);
            for _ in 0..24576 {
                if stop_bg.load(Ordering::Relaxed) {
                    break;
                }
                if let Some(s) = dec.next() {
                    pre.push(s);
                } else {
                    break;
                }
            }
            if pre.is_empty() && !stop_bg.load(Ordering::Relaxed) {
                let _ = ready_tx.send(None);
                pcm_bg.lock().eof = true;
                return;
            }
            pcm_bg.lock().samples.extend(pre);
            let _ = ready_tx.send(Some((sr, ch, total_dur)));

            let ch_usize = ch.max(1) as usize;
            let max_samples = ((sr as usize) * ch_usize * 6).min(620_000);
            let mut batch = Vec::with_capacity(4096);
            while !stop_bg.load(Ordering::Relaxed) {
                if pcm_bg.lock().samples.len() >= max_samples {
                    std::thread::sleep(Duration::from_millis(12));
                    continue;
                }
                batch.clear();
                let mut hit_eof = false;
                for _ in 0..4096 {
                    match dec.next() {
                        Some(s) => batch.push(s),
                        None => {
                            hit_eof = true;
                            break;
                        }
                    }
                }
                let aligned = batch.len() - (batch.len() % ch_usize);
                if aligned > 0 {
                    pcm_bg.lock().samples.extend(batch[..aligned].iter().copied());
                }
                if hit_eof {
                    break;
                }
            }
            pcm_bg.lock().eof = true;
        })
        .ok()?;

    match ready_rx.recv_timeout(Duration::from_millis(3000)).ok()? {
        Some((sr, ch, dur)) => Some((pcm_shared, stop, sr, ch, dur)),
        None => {
            stop.store(true, Ordering::Relaxed);
            None
        }
    }
}

fn spawn_hls_pipeline(
    engine_opt: Option<Arc<AudioEngine>>,
    http: Client,
    init_bytes: Arc<Vec<u8>>,
    first_seg_bytes: Vec<u8>,
    segs: Vec<(String, f64)>,
    next_seg_idx: usize,
    skip_sec: f64,
    generation: u64,
    seek_seq: Arc<AtomicU64>,
    my_seek_seq: u64,
) -> Option<(SharedStreamPipe, Arc<Mutex<PcmF32Buffer>>, Arc<AtomicBool>, u32, u16)> {
    let pipe = SharedStreamPipe::new(&init_bytes, &first_seg_bytes);
    let pipe_dec = pipe.clone();
    let pipe_fetch = pipe.clone();
    let pcm_shared = Arc::new(Mutex::new(PcmF32Buffer {
        // Pre-allocate ~6.5s stereo 48kHz to guarantee ZERO VecDeque realloc under lock!
        samples: std::collections::VecDeque::with_capacity(640_000),
        eof: false,
    }));
    let pcm_bg = pcm_shared.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = stop.clone();
    let stop_fetch = stop.clone();
    let (ready_tx, ready_rx) = mpsc::channel::<Option<(u32, u16)>>();

    // Start background segment fetcher immediately so skipping near the end of a segment never stalls!
    if next_seg_idx >= segs.len() {
        pipe_fetch.finish_eof();
    } else {
        let eng_bg = engine_opt.clone();
        let seek_bg = seek_seq.clone();
        tokio::spawn(async move {
            for (seg_url, _) in segs.into_iter().skip(next_seg_idx) {
                let stale_gen = eng_bg
                    .as_ref()
                    .map(|e| e.current_generation() != generation)
                    .unwrap_or(false);
                if stale_gen
                    || stop_fetch.load(Ordering::Relaxed)
                    || seek_bg.load(Ordering::SeqCst) != my_seek_seq
                {
                    pipe_fetch.abort();
                    return;
                }
                while pipe_fetch.buffered_len() > 1_500_000 {
                    let stale_gen = eng_bg
                        .as_ref()
                        .map(|e| e.current_generation() != generation)
                        .unwrap_or(false);
                    if stale_gen
                        || stop_fetch.load(Ordering::Relaxed)
                        || seek_bg.load(Ordering::SeqCst) != my_seek_seq
                    {
                        pipe_fetch.abort();
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(80)).await;
                }
                let mut fetched = None;
                for attempt in 0..3 {
                    let stale_gen = eng_bg
                        .as_ref()
                        .map(|e| e.current_generation() != generation)
                        .unwrap_or(false);
                    if stale_gen
                        || stop_fetch.load(Ordering::Relaxed)
                        || seek_bg.load(Ordering::SeqCst) != my_seek_seq
                    {
                        pipe_fetch.abort();
                        return;
                    }
                    if let Some(sb) = fetch_bytes_fast(&http, &seg_url).await {
                        fetched = Some(sb);
                        break;
                    }
                    if attempt < 2 {
                        tokio::time::sleep(Duration::from_millis(150 * (attempt as u64 + 1))).await;
                    }
                }
                if let Some(sb) = fetched {
                    let stale_gen = eng_bg
                        .as_ref()
                        .map(|e| e.current_generation() != generation)
                        .unwrap_or(false);
                    if stale_gen
                        || stop_fetch.load(Ordering::Relaxed)
                        || seek_bg.load(Ordering::SeqCst) != my_seek_seq
                    {
                        pipe_fetch.abort();
                        return;
                    }
                    pipe_fetch.push(&sb);
                }
            }
            pipe_fetch.finish_eof();
        });
    }

    std::thread::Builder::new()
        .name("cosmos-hls-decode".to_string())
        .spawn(move || {
            let dec = Decoder::builder()
                .with_data(pipe_dec)
                .with_hint("mp4")
                .with_gapless(true)
                .build();
            let mut dec = match dec {
                Ok(d) => d,
                Err(_) => {
                    let _ = ready_tx.send(None);
                    pcm_bg.lock().eof = true;
                    return;
                }
            };
            let sr = dec.sample_rate().get().max(8000);
            let ch = dec.channels().get().max(1);
            // When seeking mid-segment, discard the short [0..seg_dur) prefix cleanly in RAM
            if skip_sec > 0.05 {
                let to_skip = (skip_sec * sr as f64 * ch as f64) as usize;
                for _ in 0..to_skip {
                    if stop_bg.load(Ordering::Relaxed) || dec.next().is_none() {
                        break;
                    }
                }
            }
            // Pre-decode ~140 ms (~12288 interleaved samples) before notifying ready so track start never stutters
            let mut pre = Vec::with_capacity(12288);
            for _ in 0..12288 {
                if let Some(s) = dec.next() {
                    pre.push(s);
                } else {
                    break;
                }
            }
            if pre.is_empty() {
                let _ = ready_tx.send(None);
                pcm_bg.lock().eof = true;
                return;
            }
            {
                let mut st = pcm_bg.lock();
                st.samples.extend(pre);
            }
            let _ = ready_tx.send(Some((sr, ch)));

            let ch_usize = ch.max(1) as usize;
            let max_samples = ((sr as usize) * ch_usize * 6).min(620_000);
            let mut batch = Vec::with_capacity(2048);
            while !stop_bg.load(Ordering::Relaxed) {
                if pcm_bg.lock().samples.len() >= max_samples {
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                }
                batch.clear();
                let mut hit_eof = false;
                for _ in 0..2048 {
                    match dec.next() {
                        Some(s) => batch.push(s),
                        None => {
                            hit_eof = true;
                            break;
                        }
                    }
                }
                // Keep pushed slices strictly frame-aligned so L/R channels can never swap
                let aligned = batch.len() - (batch.len() % ch_usize);
                if aligned > 0 {
                    pcm_bg.lock().samples.extend(batch[..aligned].iter().copied());
                }
                if hit_eof {
                    break;
                }
            }
            pcm_bg.lock().eof = true;
        })
        .ok()?;

    match ready_rx.recv_timeout(Duration::from_millis(2500)).ok()? {
        Some((sr, ch)) => Some((pipe, pcm_shared, stop, sr, ch)),
        None => {
            stop.store(true, Ordering::Relaxed);
            pipe.abort();
            None
        }
    }
}

struct PcmPipeBuffer {
    bytes: std::collections::VecDeque<u8>,
    eof: bool,
}

/// Non-blocking buffered PCM source: a dedicated background thread drains `ffmpeg.stdout`
/// into a 512 KB (~3 sec) ring buffer so the WASAPI audio callback NEVER stalls or clicks!
struct FfmpegPcmSource {
    shared: Arc<(Mutex<PcmPipeBuffer>, std::sync::Condvar)>,
    local: Vec<u8>,
    local_pos: usize,
    last_sample: f32,
    done: bool,
    stop: Arc<AtomicBool>,
}

impl FfmpegPcmSource {
    fn new(mut stdout: std::process::ChildStdout, initial: Vec<u8>) -> Self {
        let mut deque = std::collections::VecDeque::with_capacity(512 * 1024);
        deque.extend(initial);
        let shared = Arc::new((
            Mutex::new(PcmPipeBuffer {
                bytes: deque,
                eof: false,
            }),
            std::sync::Condvar::new(),
        ));
        let stop = Arc::new(AtomicBool::new(false));
        let shared_bg = shared.clone();
        let stop_bg = stop.clone();

        std::thread::Builder::new()
            .name("cosmos-pcm-pipe".to_string())
            .spawn(move || {
                let mut tmp = [0u8; 32768];
                let max_buf = 512 * 1024usize;
                loop {
                    if stop_bg.load(Ordering::Relaxed) {
                        break;
                    }
                    {
                        let (lock, _cv) = &*shared_bg;
                        if lock.lock().bytes.len() >= max_buf {
                            std::thread::sleep(Duration::from_millis(18));
                            continue;
                        }
                    }
                    match stdout.read(&mut tmp) {
                        Ok(0) | Err(_) => {
                            let (lock, _cv) = &*shared_bg;
                            lock.lock().eof = true;
                            break;
                        }
                        Ok(n) => {
                            let (lock, _cv) = &*shared_bg;
                            let mut st = lock.lock();
                            st.bytes.extend(&tmp[..n]);
                        }
                    }
                }
            })
            .ok();

        Self {
            shared,
            local: Vec::with_capacity(32768),
            local_pos: 0,
            last_sample: 0.0,
            done: false,
            stop,
        }
    }

    #[inline]
    fn next_sample(&mut self) -> Option<f32> {
        if self.local_pos + 1 < self.local.len() {
            let lo = self.local[self.local_pos];
            let hi = self.local[self.local_pos + 1];
            self.local_pos += 2;
            let s = i16::from_le_bytes([lo, hi]) as f32 / 32768.0;
            self.last_sample = s;
            return Some(s);
        }
        if self.done {
            return None;
        }
        self.local.clear();
        self.local_pos = 0;
        let (lock, _cv) = &*self.shared;
        let mut st = lock.lock();
        // Always align to full 4-byte stereo frame (2B L + 2B R) so channels never swap/click!
        let avail = (st.bytes.len() & !3).min(32768);
        if avail >= 4 {
            self.local.extend(st.bytes.drain(..avail));
            let lo = self.local[0];
            let hi = self.local[1];
            self.local_pos = 2;
            let s = i16::from_le_bytes([lo, hi]) as f32 / 32768.0;
            self.last_sample = s;
            return Some(s);
        }
        if st.eof {
            self.done = true;
            return None;
        }
        // Smooth exponential decay avoids audible hard POP on brief network dips!
        self.last_sample *= 0.992;
        Some(self.last_sample)
    }
}

impl Drop for FfmpegPcmSource {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Iterator for FfmpegPcmSource {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.next_sample()
    }
}

impl rodio::Source for FfmpegPcmSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> rodio::ChannelCount {
        std::num::NonZeroU16::new(2).unwrap()
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        std::num::NonZeroU32::new(44100).unwrap()
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

struct CrossfadeState {
    out_player: Player,
    out_mix: Arc<MixFilterParams>,
    in_mix: Arc<MixFilterParams>,
    out_child: Option<Child>,
    started_at: Instant,
    duration_sec: f32,
    eq_swap: bool,
    pitch_shift_st: i8,
    out_bpm: f32,
    is_hard: bool,
}

impl CrossfadeState {
    fn stop_and_cleanup(mut self) {
        self.out_player.stop();
        drop(self.out_player);
        self.in_mix.set(1.0, 1.0);
        if let Some(mut c) = self.out_child.take() {
            std::thread::spawn(move || {
                let _ = c.kill();
                let _ = c.wait();
            });
        }
    }
}

fn apply_dj_mix_curves(
    t: f32,
    elapsed_sec: f32,
    volume: f32,
    eq_swap: bool,
    pitch_shift_st: i8,
    out_bpm: f32,
    is_hard: bool,
    out_player: &Player,
    in_player: &Player,
    out_mix: &MixFilterParams,
    in_mix: &MixFilterParams,
) {
    let tc = t.clamp(0.0, 1.0);

    // 1. Snappy DJ volume curves:
    //    - Outgoing holds strong through t=0.42 so pitch ramp & stutter are CLEARLY AUDIBLE,
    //      then rolls down smoothly over [0.42..1.0].
    //    - Incoming punches in fast, hitting 100% by t=0.42 (no sluggish long fade-in!).
    let out_fade_t = ((tc - 0.42) / 0.58).clamp(0.0, 1.0);
    let mut out_vol = (out_fade_t * std::f32::consts::FRAC_PI_2).cos() * volume;
    let in_fade_t = (tc / 0.42).clamp(0.0, 1.0);
    let in_vol = (in_fade_t * std::f32::consts::FRAC_PI_2).sin() * volume;

    // 2. Subtle radio / club DJ micro-stutter gate on hard tracks right before the drop (t in [0.24..0.52])
    if is_hard && tc >= 0.24 && tc <= 0.52 {
        let bpm = if (70.0..=180.0).contains(&out_bpm) {
            out_bpm
        } else {
            128.0
        };
        let beat_sec = 60.0 / bpm;
        let eighth_sec = beat_sec * 0.5;
        let phase = (elapsed_sec / eighth_sec).fract();
        // Brief rhythmic dip (to 0.28, never dead zero -> clean radio chop without harsh clicks!)
        let gate = if phase > 0.62 && phase < 0.90 {
            0.28
        } else {
            1.0
        };
        out_vol *= gate;
    }

    out_player.set_volume(out_vol);
    in_player.set_volume(in_vol);

    // 3. Early, clearly audible S-curve harmonic pitch ramp on OUTGOING deck (completes by t=0.60!)
    if pitch_shift_st != 0 {
        let pt = (tc / 0.60).clamp(0.0, 1.0);
        let s = pt * pt * (3.0 - 2.0 * pt);
        let semitones = (pitch_shift_st.clamp(-3, 3) as f32) * s;
        let ratio = 2.0_f32.powf(semitones / 12.0);
        out_player.set_speed(ratio);
    }

    if eq_swap {
        // Outgoing bass (< 160 Hz) ducks cleanly over [0.22..0.46];
        // Incoming bass punches in right at [0.36..0.54] so kicks hand off crisply!
        let out_low = 1.0 - ((tc - 0.22) / 0.24).clamp(0.0, 1.0);
        let in_low = ((tc - 0.36) / 0.18).clamp(0.0, 1.0);
        let out_high = 1.0 - ((tc - 0.45) / 0.55).clamp(0.0, 1.0) * 0.40;
        let in_high = 0.72 + (tc / 0.32).clamp(0.0, 1.0) * 0.28;
        out_mix.set(out_low * out_low, out_high);
        in_mix.set(in_low, in_high);
    } else {
        out_mix.set(1.0, 1.0);
        in_mix.set(1.0, 1.0);
    }
}

fn audio_thread_main(
    cmd_rx: mpsc::Receiver<AudioCmd>,
    cmd_tx_self: mpsc::Sender<AudioCmd>,
    snap: Arc<Mutex<AudioSnapshot>>,
    ring: Arc<Mutex<SampleRing>>,
    eq_state: Arc<EqSharedState>,
    latest_gen: Arc<AtomicU64>,
    shutdown: Arc<AtomicBool>,
) {
    // Use a generous 12288-frame (~256-278ms) WASAPI shared-mode ring buffer so Bluetooth A2DP
    // headsets (CMF Buds 2a etc.), GPU/D3D11 spikes, and OS scheduler jitter NEVER cause 1-3s dropouts!
    // In WASAPI shared mode, this only enlarges the ring buffer (GetDevicePeriod() stays unchanged).
    let sink_handle = match DeviceSinkBuilder::from_default_device()
        .and_then(|b| b.with_buffer_size(rodio::cpal::BufferSize::Fixed(12288)).open_stream())
        .or_else(|_| {
            DeviceSinkBuilder::from_default_device()
                .and_then(|b| b.with_buffer_size(rodio::cpal::BufferSize::Fixed(8192)).open_stream())
        })
        .or_else(|_| DeviceSinkBuilder::open_default_sink())
    {
        Ok(s) => s,
        Err(e) => {
            let mut s = snap.lock();
            s.error_msg = Some(format!("Аудиоустройство недоступно: {}", e));
            return;
        }
    };
    let mut player = Player::connect_new(sink_handle.mixer());
    let mut deck_mix = Arc::new(MixFilterParams::unity());
    let mut xfade: Option<CrossfadeState> = None;
    let mut volume = 0.8f32;
    player.set_volume(volume);

    let replace_player = |p: &mut Player,
                          dm: &mut Arc<MixFilterParams>,
                          xf: &mut Option<CrossfadeState>,
                          vol: f32| {
        if let Some(prev_xf) = xf.take() {
            prev_xf.stop_and_cleanup();
        }
        // Atomically stop & replace the rodio Player so stale `to_clear` / `pause` / `sleep_until_end`
        // state from the previous track can NEVER pause, clip, or double-start the new track!
        let old = std::mem::replace(p, Player::connect_new(sink_handle.mixer()));
        *dm = Arc::new(MixFilterParams::unity());
        old.stop();
        drop(old);
        p.set_volume(vol);
    };

    let begin_crossfade_deck = |p: &mut Player,
                                dm: &mut Arc<MixFilterParams>,
                                xf: &mut Option<CrossfadeState>,
                                out_child: Option<Child>,
                                dur_sec: f32,
                                eq_swap: bool,
                                pitch_shift_st: i8,
                                out_bpm: f32,
                                is_hard: bool,
                                vol: f32| {
        if let Some(prev_xf) = xf.take() {
            prev_xf.stop_and_cleanup();
        }
        let out_player = std::mem::replace(p, Player::connect_new(sink_handle.mixer()));
        let out_mix = std::mem::replace(dm, Arc::new(MixFilterParams::unity()));
        let in_mix = dm.clone();
        p.set_speed(1.0);
        apply_dj_mix_curves(0.0, 0.0, vol, eq_swap, pitch_shift_st, out_bpm, is_hard, &out_player, p, &out_mix, &in_mix);
        *xf = Some(CrossfadeState {
            out_player,
            out_mix,
            in_mix,
            out_child,
            started_at: Instant::now(),
            duration_sec: dur_sec.max(1.0),
            eq_swap,
            pitch_shift_st: pitch_shift_st.clamp(-3, 3),
            out_bpm,
            is_hard,
        });
    };

    let mut active = ActivePlayback::new();

    while !shutdown.load(Ordering::Relaxed) {
        match cmd_rx.recv_timeout(Duration::from_millis(20)) {
            Ok(cmd) => match cmd {
                AudioCmd::LoadLocal {
                    path,
                    duration_sec,
                    generation,
                    crossfade_sec,
                    eq_swap,
                    pitch_shift_st,
                    out_bpm,
                    is_hard,
                } => {
                    if generation < latest_gen.load(Ordering::SeqCst) {
                        continue;
                    }
                    let use_xf = crossfade_sec > 0.1 && active.is_loaded && active.is_playing;
                    log_mix(&format!("LoadLocal gen={} use_xf={} xf={:.1}s st={} bpm={:.0} hard={} path={}", generation, use_xf, crossfade_sec, pitch_shift_st, out_bpm, is_hard, path.display()));
                    let old_child = if use_xf { active.child.take() } else { active.kill_child(); None };
                    if !use_xf {
                        active.stop_local_decoder();
                    }
                    active.hls_done = Arc::new(AtomicBool::new(true));
                    if let Some(h) = active.active_hls.take() {
                        h.seek_seq.fetch_add(1, Ordering::SeqCst);
                    }
                    let mut active_local_bytes: Option<Arc<Vec<u8>>> = None;
                    let dec_ok: Result<(f64, Option<Arc<Vec<u8>>>, Arc<AtomicBool>), String> = {
                        // Decode COMPLETELY off the WASAPI callback thread into a 6.5s f32 ring buffer!
                        let ram_bytes = std::fs::metadata(&path)
                            .ok()
                            .filter(|m| m.len() > 0 && m.len() < 32 * 1024 * 1024)
                            .and_then(|_| std::fs::read(&path).ok())
                            .map(Arc::new);
                        let pipe_res = if let Some(ref b) = ram_bytes {
                            spawn_local_bytes_pipeline(b.clone(), 0.0)
                        } else {
                            spawn_local_file_pipeline(path.clone(), 0.0)
                        };
                        if let Some((pcm_shared, pcm_stop, sr, ch, d)) = pipe_res {
                            let eff_d = if d > 0.0 { d } else { duration_sec };
                            if use_xf {
                                begin_crossfade_deck(&mut player, &mut deck_mix, &mut xfade, old_child, crossfade_sec, eq_swap, pitch_shift_st, out_bpm, is_hard, volume);
                            } else {
                                replace_player(&mut player, &mut deck_mix, &mut xfade, volume);
                            }
                            let src = BufferedF32Source {
                                shared: pcm_shared,
                                pipe: None,
                                stop: pcm_stop.clone(),
                                sample_rate: sr,
                                channels: ch,
                                local: Vec::with_capacity(4096),
                                local_pos: 0,
                                last_sample: 0.0,
                                in_underrun: false,
                                recover_fade_pos: 0,
                                recover_fade_total: 0,
                                done: false,
                            };
                            player.append(TapSource::new_with_mix(src, ring.clone(), eq_state.clone(), 440, Some(deck_mix.clone())));
                            player.play();
                            active_local_bytes = ram_bytes;
                            Ok((eff_d, active_local_bytes.take(), pcm_stop))
                        } else {
                            Err("Не удалось запустить фоновый декодер".to_string())
                        }
                    };
                    match dec_ok {
                        Ok((eff_d, bytes_opt, local_stop)) => {
                            active.generation = generation;
                            active.duration_sec = eff_d;
                            active.base_pos_sec = 0.0;
                            active.started_at = Some(Instant::now());
                            active.is_playing = true;
                            active.is_loaded = true;
                            active.active_local_path = Some(path);
                            active.active_url = None;
                            active.active_bytes = bytes_opt;
                            active.active_local_stop = Some(local_stop);
                            active.bitrate_label = Some("LOCAL".to_string());

                            let mut s = snap.lock();
                            s.generation = generation;
                            s.is_loading = false;
                            s.is_playing = true;
                            s.position_sec = 0.0;
                            s.position_updated_at = Instant::now();
                            s.duration_sec = eff_d;
                            s.error_msg = None;
                            s.active_bitrate_label = Some("LOCAL".to_string());
                            s.is_local_playback = true;
                        }
                        Err(e) => {
                            // Fallback to ffmpeg for local M4A/AAC/WebM files if needed.
                            let url = path.to_string_lossy().to_string();
                            match spawn_ffmpeg_pcm_pipe(&url, 0.0) {
                                Ok((mut child, initial)) => {
                                    if let Some(stdout) = child.stdout.take() {
                                        active.generation = generation;
                                        active.duration_sec = duration_sec;
                                        active.base_pos_sec = 0.0;
                                        active.started_at = Some(Instant::now());
                                        active.is_playing = true;
                                        active.is_loaded = true;
                                        active.active_local_path = Some(path);
                                        active.active_url = Some(url);
                                        active.active_bytes = None;
                                        active.bitrate_label = Some("LOCAL".to_string());
                                        active.child = Some(child);
                                        player.set_volume(volume);
                                        player.append(TapSource::new(
                                            FfmpegPcmSource::new(stdout, initial),
                                            ring.clone(),
                                            eq_state.clone(),
                                        ));
                                        player.play();

                                        let mut s = snap.lock();
                                        s.generation = generation;
                                        s.is_loading = false;
                                        s.is_playing = true;
                                        s.position_sec = 0.0;
                                        s.position_updated_at = Instant::now();
                                        s.duration_sec = duration_sec;
                                        s.error_msg = None;
                                        s.active_bitrate_label = Some("LOCAL".to_string());
                                        s.is_local_playback = true;
                                    }
                                }
                                Err(_) => {
                                    let mut s = snap.lock();
                                    if s.generation == generation {
                                        s.is_loading = false;
                                        s.is_playing = false;
                                        s.error_msg = Some(format!("Ошибка декодирования: {}", e));
                                    }
                                }
                            }
                        }
                    }
                }
                AudioCmd::LoadBytes {
                    bytes,
                    duration_sec,
                    generation,
                    bitrate_label,
                } => {
                    if generation < latest_gen.load(Ordering::SeqCst) {
                        continue;
                    }
                    active.kill_child();
                    active.stop_local_decoder();
                    active.hls_done = Arc::new(AtomicBool::new(true));
                    if let Some(h) = active.active_hls.take() {
                        h.seek_seq.fetch_add(1, Ordering::SeqCst);
                    }
                    replace_player(&mut player, &mut deck_mix, &mut xfade, volume);
                    let bytes_arc = Arc::new(bytes);
                    match Decoder::new(ArcBytes::new(bytes_arc.clone())) {
                        Ok(src) => {
                            let d = src
                                .total_duration()
                                .map(|x| x.as_secs_f64())
                                .unwrap_or(duration_sec);
                            active.generation = generation;
                            active.duration_sec = if d > 0.0 { d } else { duration_sec };
                            active.base_pos_sec = 0.0;
                            active.started_at = Some(Instant::now());
                            active.is_playing = true;
                            active.is_loaded = true;
                            active.active_bytes = Some(bytes_arc);
                            active.active_local_path = None;
                            active.active_url = None;
                            active.bitrate_label = bitrate_label.clone();
                            player.set_volume(volume);
                            player.append(TapSource::new(src, ring.clone(), eq_state.clone()));
                            player.play();

                            let mut s = snap.lock();
                            s.generation = generation;
                            s.is_loading = false;
                            s.is_playing = true;
                            s.position_sec = 0.0;
                            s.duration_sec = active.duration_sec;
                            s.error_msg = None;
                            s.active_bitrate_label = bitrate_label;
                            s.is_local_playback = false;
                        }
                        Err(e) => {
                            let mut s = snap.lock();
                            if s.generation == generation {
                                s.is_loading = false;
                                s.is_playing = false;
                                s.error_msg = Some(format!("Ошибка декодирования MP3: {}", e));
                            }
                        }
                    }
                }
                AudioCmd::LoadContinuousStream {
                    pipe,
                    pcm_shared,
                    pcm_stop,
                    sample_rate,
                    channels,
                    duration_sec,
                    seek_sec,
                    start_playing,
                    generation,
                    hls_state,
                    expected_seek_seq,
                    bitrate_label,
                    crossfade_sec,
                    eq_swap,
                    pitch_shift_st,
                    out_bpm,
                    is_hard,
                } => {
                    let stale_seek = hls_state
                        .as_ref()
                        .map(|h| h.seek_seq.load(Ordering::SeqCst) != expected_seek_seq)
                        .unwrap_or(false);
                    if generation < latest_gen.load(Ordering::SeqCst) || stale_seek {
                        pcm_stop.store(true, Ordering::Relaxed);
                        pipe.abort();
                        continue;
                    }
                    let use_xf = crossfade_sec > 0.1 && start_playing && active.is_loaded && active.is_playing;
                    log_mix(&format!("LoadHLS gen={} use_xf={} xf={:.1}s st={} bpm={:.0} hard={} dur={:.1}", generation, use_xf, crossfade_sec, pitch_shift_st, out_bpm, is_hard, duration_sec));
                    let old_child = if use_xf { active.child.take() } else { active.kill_child(); None };
                    // EOF is tracked directly by BufferedF32Source (`st.eof && samples.is_empty()`)
                    active.hls_done = Arc::new(AtomicBool::new(true));
                    if use_xf {
                        begin_crossfade_deck(&mut player, &mut deck_mix, &mut xfade, old_child, crossfade_sec, eq_swap, pitch_shift_st, out_bpm, is_hard, volume);
                    } else {
                        replace_player(&mut player, &mut deck_mix, &mut xfade, volume);
                    }

                    active.generation = generation;
                    active.duration_sec = duration_sec;
                    active.base_pos_sec = seek_sec;
                    active.started_at = if start_playing {
                        Some(Instant::now())
                    } else {
                        None
                    };
                    active.is_playing = start_playing;
                    active.is_loaded = true;
                    active.active_bytes = None;
                    active.active_local_path = None;
                    active.active_url = None;
                    active.active_hls = hls_state;
                    active.bitrate_label = bitrate_label.clone();

                    let src = BufferedF32Source {
                        shared: pcm_shared,
                        pipe: Some(pipe),
                        stop: pcm_stop,
                        sample_rate,
                        channels,
                        local: Vec::with_capacity(4096),
                        local_pos: 0,
                        last_sample: 0.0,
                        in_underrun: false,
                        recover_fade_pos: 0,
                        recover_fade_total: 0,
                        done: false,
                    };
                    player.append(TapSource::new_with_mix(src, ring.clone(), eq_state.clone(), 440, Some(deck_mix.clone())));
                    if start_playing {
                        player.play();
                    } else {
                        player.pause();
                    }

                    let mut s = snap.lock();
                    s.generation = generation;
                    s.is_loading = false;
                    s.is_playing = start_playing;
                    s.position_sec = seek_sec;
                    s.position_updated_at = Instant::now();
                    s.duration_sec = duration_sec;
                    s.error_msg = None;
                    s.active_bitrate_label = bitrate_label;
                    s.is_local_playback = false;
                }
                AudioCmd::LoadHlsReady {
                    first_chunk,
                    duration_sec,
                    generation,
                    hls_done,
                    bitrate_label,
                } => {
                    if generation < latest_gen.load(Ordering::SeqCst) {
                        continue;
                    }
                    active.kill_child();
                    replace_player(&mut player, &mut deck_mix, &mut xfade, volume);
                    if let Ok(src) = Decoder::new(Cursor::new(first_chunk)) {
                        active.generation = generation;
                        active.duration_sec = duration_sec;
                        active.base_pos_sec = 0.0;
                        active.started_at = Some(Instant::now());
                        active.is_playing = true;
                        active.is_loaded = true;
                        active.active_bytes = None;
                        active.active_local_path = None;
                        active.active_url = None;
                        active.bitrate_label = bitrate_label.clone();
                        active.hls_done = hls_done;
                        player.set_volume(volume);
                        player.append(TapSource::new(src, ring.clone(), eq_state.clone()));
                        player.play();

                        let mut s = snap.lock();
                        s.generation = generation;
                        s.is_loading = false;
                        s.is_playing = true;
                        s.position_sec = 0.0;
                        s.position_updated_at = Instant::now();
                        s.duration_sec = duration_sec;
                        s.error_msg = None;
                        s.active_bitrate_label = bitrate_label;
                        s.is_local_playback = false;
                    }
                }
                AudioCmd::AppendHlsSegment { chunk, generation } => {
                    if active.generation == generation && active.is_loaded {
                        if let Ok(src) = Decoder::new(Cursor::new(chunk)) {
                            // 96-frame (~2.1 ms) fade-in kills AAC segment-boundary clicks!
                            player.append(TapSource::new_with_fade(src, ring.clone(), eq_state.clone(), 96));
                        }
                    }
                }
                AudioCmd::LoadReadyFfmpeg {
                    mut child,
                    initial,
                    url,
                    duration_sec,
                    seek_sec,
                    generation,
                    bitrate_label,
                } => {
                    if generation < latest_gen.load(Ordering::SeqCst) {
                        std::thread::spawn(move || {
                            let _ = child.kill();
                            let _ = child.wait();
                        });
                        continue;
                    }
                    active.kill_child();
                    active.stop_local_decoder();
                    active.hls_done = Arc::new(AtomicBool::new(true));
                    if let Some(h) = active.active_hls.take() {
                        h.seek_seq.fetch_add(1, Ordering::SeqCst);
                    }
                    replace_player(&mut player, &mut deck_mix, &mut xfade, volume);
                    if let Some(stdout) = child.stdout.take() {
                        active.generation = generation;
                        active.duration_sec = duration_sec;
                        active.base_pos_sec = seek_sec;
                        active.started_at = Some(Instant::now());
                        active.is_playing = true;
                        active.is_loaded = true;
                        active.active_url = Some(url);
                        active.active_local_path = None;
                        active.active_bytes = None;
                        active.bitrate_label = bitrate_label.clone();
                        active.child = Some(child);
                        player.set_volume(volume);
                        player.append(TapSource::new(
                            FfmpegPcmSource::new(stdout, initial),
                            ring.clone(),
                            eq_state.clone(),
                        ));
                        player.play();

                        let mut s = snap.lock();
                        s.generation = generation;
                        s.is_loading = false;
                        s.is_playing = true;
                        s.position_sec = seek_sec;
                        s.position_updated_at = Instant::now();
                        s.duration_sec = duration_sec;
                        s.error_msg = None;
                        s.active_bitrate_label = bitrate_label;
                        s.is_local_playback = false;
                    }
                }
                AudioCmd::Pause => {
                    if active.is_playing {
                        active.base_pos_sec = active.current_pos();
                        active.started_at = None;
                        active.is_playing = false;
                        player.pause();
                        if let Some(xf) = xfade.as_ref() {
                            xf.out_player.pause();
                        }
                        let mut s = snap.lock();
                        s.is_playing = false;
                        s.position_sec = active.base_pos_sec;
                        s.position_updated_at = Instant::now();
                    }
                }
                AudioCmd::Resume => {
                    if active.is_loaded && !active.is_playing {
                        active.started_at = Some(Instant::now());
                        active.is_playing = true;
                        player.play();
                        if let Some(xf) = xfade.as_ref() {
                            xf.out_player.play();
                        }
                        snap.lock().is_playing = true;
                    }
                }
                AudioCmd::Seek(target_sec) => {
                    if !active.is_loaded {
                        continue;
                    }
                    let clamped = if active.duration_sec > 0.0 {
                        target_sec.clamp(0.0, active.duration_sec)
                    } else {
                        target_sec.max(0.0)
                    };
                    if let Some(hls) = active.active_hls.clone() {
                        // Instant fMP4 AAC seeking across warm keep-alive reqwest pool!
                        let my_seq = hls.seek_seq.fetch_add(1, Ordering::SeqCst) + 1;
                        let mut seg_idx = 0usize;
                        let mut acc_sec = 0.0f64;
                        for (i, (_, d)) in hls.segs.iter().enumerate() {
                            if clamped < acc_sec + *d || i + 1 == hls.segs.len() {
                                seg_idx = i;
                                break;
                            }
                            acc_sec += *d;
                        }
                        let in_seg_offset = (clamped - acc_sec).max(0.0);
                        let gen = active.generation;
                        let dur = active.duration_sec;
                        let was_playing = active.is_playing;
                        let br = active.bitrate_label.clone();
                        let tx_bg = cmd_tx_self.clone();
                        let latest_bg = latest_gen.clone();

                        // Silence old segment immediately & update playhead right away
                        active.hls_done = Arc::new(AtomicBool::new(false));
                        replace_player(&mut player, &mut deck_mix, &mut xfade, volume);
                        active.base_pos_sec = clamped;
                        active.started_at = if was_playing { Some(Instant::now()) } else { None };
                        {
                            let mut s = snap.lock();
                            s.position_sec = clamped;
                            s.position_updated_at = Instant::now();
                        }

                        let seg_url = hls.segs[seg_idx].0.clone();
                        let rt_handle = hls.rt.clone();
                        rt_handle.spawn(async move {
                            if latest_bg.load(Ordering::SeqCst) != gen
                                || hls.seek_seq.load(Ordering::SeqCst) != my_seq
                            {
                                return;
                            }
                            let Some(seg_bytes) = fetch_bytes_fast(&hls.http, &seg_url).await else {
                                return;
                            };
                            if latest_bg.load(Ordering::SeqCst) != gen
                                || hls.seek_seq.load(Ordering::SeqCst) != my_seq
                            {
                                return;
                            }
                            if let Some((pipe, pcm_shared, pcm_stop, sr, ch)) = spawn_hls_pipeline(
                                None,
                                hls.http.clone(),
                                hls.init_bytes.clone(),
                                seg_bytes,
                                hls.segs.clone(),
                                seg_idx + 1,
                                in_seg_offset,
                                gen,
                                hls.seek_seq.clone(),
                                my_seq,
                            ) {
                                let _ = tx_bg.send(AudioCmd::LoadContinuousStream {
                                    pipe,
                                    pcm_shared,
                                    pcm_stop,
                                    sample_rate: sr,
                                    channels: ch,
                                    duration_sec: dur,
                                    seek_sec: clamped,
                                    start_playing: was_playing,
                                    generation: gen,
                                    hls_state: Some(hls),
                                    expected_seek_seq: my_seq,
                                    bitrate_label: br,
                                    crossfade_sec: 0.0,
                                    eq_swap: false,
                                    pitch_shift_st: 0,
                                    out_bpm: 128.0,
                                    is_hard: false,
                                });
                            }
                        });
                    } else if active.child.is_some() {
                        if let Some(url) = active.active_url.clone() {
                            active.kill_child();
                            replace_player(&mut player, &mut deck_mix, &mut xfade, volume);
                            if let Ok((mut child, initial)) = spawn_ffmpeg_pcm_pipe(&url, clamped) {
                                if let Some(stdout) = child.stdout.take() {
                                    active.child = Some(child);
                                    player.set_volume(volume);
                                    player.append(TapSource::new(
                                        FfmpegPcmSource::new(stdout, initial),
                                        ring.clone(),
                                        eq_state.clone(),
                                    ));
                                    if active.is_playing {
                                        player.play();
                                        active.started_at = Some(Instant::now());
                                    } else {
                                        player.pause();
                                    }
                                    active.base_pos_sec = clamped;
                                    let mut s = snap.lock();
                    s.position_sec = clamped;
                    s.position_updated_at = Instant::now();
                                }
                            }
                        }
                    } else {
                        if let Some(bytes) = active.active_bytes.clone() {
                            // Seek cleanly on background decode thread with 6.5s f32 ring buffer!
                            active.stop_local_decoder();
                            if let Some((pcm_shared, pcm_stop, sr, ch, _)) = spawn_local_bytes_pipeline(bytes, clamped) {
                                replace_player(&mut player, &mut deck_mix, &mut xfade, volume);
                                active.active_local_stop = Some(pcm_stop.clone());
                                let src = BufferedF32Source {
                                    shared: pcm_shared,
                                    pipe: None,
                                    stop: pcm_stop,
                                    sample_rate: sr,
                                    channels: ch,
                                    local: Vec::with_capacity(4096),
                                    local_pos: 0,
                                    last_sample: 0.0,
                                    in_underrun: false,
                                    recover_fade_pos: 0,
                                    recover_fade_total: 0,
                                    done: false,
                                };
                                player.append(TapSource::new_with_mix(src, ring.clone(), eq_state.clone(), 220, Some(deck_mix.clone())));
                                if active.is_playing {
                                    player.play();
                                    active.started_at = Some(Instant::now());
                                } else {
                                    player.pause();
                                }
                                active.base_pos_sec = clamped;
                                let mut s = snap.lock();
                                s.position_sec = clamped;
                                s.position_updated_at = Instant::now();
                            }
                        } else if let Some(path) = active.active_local_path.clone() {
                            active.stop_local_decoder();
                            if let Some((pcm_shared, pcm_stop, sr, ch, _)) = spawn_local_file_pipeline(path, clamped) {
                                replace_player(&mut player, &mut deck_mix, &mut xfade, volume);
                                active.active_local_stop = Some(pcm_stop.clone());
                                let src = BufferedF32Source {
                                    shared: pcm_shared,
                                    pipe: None,
                                    stop: pcm_stop,
                                    sample_rate: sr,
                                    channels: ch,
                                    local: Vec::with_capacity(4096),
                                    local_pos: 0,
                                    last_sample: 0.0,
                                    in_underrun: false,
                                    recover_fade_pos: 0,
                                    recover_fade_total: 0,
                                    done: false,
                                };
                                player.append(TapSource::new_with_mix(src, ring.clone(), eq_state.clone(), 220, Some(deck_mix.clone())));
                                if active.is_playing {
                                    player.play();
                                    active.started_at = Some(Instant::now());
                                } else {
                                    player.pause();
                                }
                                active.base_pos_sec = clamped;
                                let mut s = snap.lock();
                                s.position_sec = clamped;
                                s.position_updated_at = Instant::now();
                            }
                        } else if player.try_seek(Duration::from_secs_f64(clamped)).is_ok() {
                            active.base_pos_sec = clamped;
                            if active.is_playing {
                                active.started_at = Some(Instant::now());
                            }
                            let mut s = snap.lock();
                            s.position_sec = clamped;
                            s.position_updated_at = Instant::now();
                        }
                    }
                }
                AudioCmd::SetVolume(v) => {
                    volume = v.clamp(0.0, 1.0);
                    if let Some(xf) = xfade.as_ref() {
                        let elapsed = xf.started_at.elapsed().as_secs_f32();
                        let t = (elapsed / xf.duration_sec).clamp(0.0, 1.0);
                        apply_dj_mix_curves(t, elapsed, volume, xf.eq_swap, xf.pitch_shift_st, xf.out_bpm, xf.is_hard, &xf.out_player, &player, &xf.out_mix, &xf.in_mix);
                    } else {
                        player.set_volume(volume);
                    }
                }
                AudioCmd::Stop { generation } => {
                    active.kill_child();
                    active.stop_local_decoder();
                    active.hls_done = Arc::new(AtomicBool::new(true));
                    if let Some(h) = active.active_hls.take() {
                        h.seek_seq.fetch_add(1, Ordering::SeqCst);
                    }
                    replace_player(&mut player, &mut deck_mix, &mut xfade, volume);
                    active.is_playing = false;
                    active.is_loaded = false;
                    active.active_bytes = None;
                    active.active_local_path = None;
                    active.active_url = None;
                    active.generation = generation;
                    active.base_pos_sec = 0.0;
                    active.started_at = None;
                    let mut s = snap.lock();
                    s.generation = generation;
                    s.is_playing = false;
                    s.is_loading = false;
                    s.position_sec = 0.0;
                    s.position_updated_at = Instant::now();
                }
            },
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        // Advance live dual-deck AutoMix DJ crossfade curves (early pitch ramp + punchy fade-in + hard-track stutter!)
        if let Some(xf_ref) = xfade.as_ref() {
            let elapsed = xf_ref.started_at.elapsed().as_secs_f32();
            let t = (elapsed / xf_ref.duration_sec).clamp(0.0, 1.0);
            if t >= 1.0 || xf_ref.out_player.empty() {
                if let Some(done_xf) = xfade.take() {
                    log_mix(&format!("MixDone t={:.2} out_empty={}", t, done_xf.out_player.empty()));
                    done_xf.stop_and_cleanup();
                }
                player.set_volume(volume);
                let mut s = snap.lock();
                s.is_automixing = false;
                s.automix_progress = 0.0;
                s.automix_semitones = 0;
            } else {
                let st_val = xf_ref.pitch_shift_st;
                apply_dj_mix_curves(
                    t,
                    elapsed,
                    volume,
                    xf_ref.eq_swap,
                    st_val,
                    xf_ref.out_bpm,
                    xf_ref.is_hard,
                    &xf_ref.out_player,
                    &player,
                    &xf_ref.out_mix,
                    &xf_ref.in_mix,
                );
                let mut s = snap.lock();
                s.is_automixing = true;
                s.automix_progress = t;
                s.automix_semitones = st_val;
            }
        } else {
            let mut s = snap.lock();
            if s.is_automixing {
                s.is_automixing = false;
                s.automix_progress = 0.0;
                s.automix_semitones = 0;
            }
        }

        // Update elapsed position and detect natural track end (guard against early startup empty()).
        if active.is_loaded && active.is_playing {
            let pos = active.current_pos();
            let played_long_enough = active
                .started_at
                .map(|t| t.elapsed() > Duration::from_millis(800))
                .unwrap_or(false);
            if played_long_enough && player.empty() && active.hls_done.load(Ordering::Acquire) {
                log_mix(&format!("TrackEnded active_gen={} pos={:.1}/{:.1}", active.generation, pos, active.duration_sec));
                active.kill_child();
                active.is_playing = false;
                active.is_loaded = false;
                active.base_pos_sec = active.duration_sec;
                active.started_at = None;
                let mut s = snap.lock();
                s.is_playing = false;
                s.position_sec = active.duration_sec;
                s.ended_generation = active.generation;
            } else {
                let mut s = snap.lock();
                s.position_sec = pos;
                s.position_updated_at = Instant::now();
            }
        }
    }

    if let Some(done_xf) = xfade.take() {
        done_xf.stop_and_cleanup();
    }
    active.kill_child();
    player.stop();
}

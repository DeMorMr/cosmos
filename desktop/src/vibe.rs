use gpui::Hsla;
#[cfg(target_os = "windows")]
use gpui_renderer_d3d11::{
    VIBE_SENTINEL_A_BACKDROP, VIBE_SENTINEL_A_EQ, VIBE_SENTINEL_A_HERO, VIBE_SENTINEL_H,
    VIBE_SENTINEL_L, VIBE_SENTINEL_S,
};
#[cfg(target_os = "linux")]
use gpui_renderer_wgpu::{
    VIBE_SENTINEL_A_BACKDROP, VIBE_SENTINEL_A_EQ, VIBE_SENTINEL_A_HERO, VIBE_SENTINEL_H,
    VIBE_SENTINEL_L, VIBE_SENTINEL_S,
};
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
const VIBE_SENTINEL_A_BACKDROP: f32 = 0.0;
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
const VIBE_SENTINEL_A_EQ: f32 = 0.0;
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
const VIBE_SENTINEL_A_HERO: f32 = 0.0;
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
const VIBE_SENTINEL_H: f32 = 0.0;
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
const VIBE_SENTINEL_L: f32 = 0.0;
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
const VIBE_SENTINEL_S: f32 = 0.0;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VibeStyle {
    Silk,
    Caustics,
    Aurora,
    Mercury,
    Nebula,
    Drift,
}

impl VibeStyle {
    pub const ALL: [VibeStyle; 6] = [
        VibeStyle::Silk,
        VibeStyle::Caustics,
        VibeStyle::Aurora,
        VibeStyle::Mercury,
        VibeStyle::Nebula,
        VibeStyle::Drift,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            VibeStyle::Silk => "silk",
            VibeStyle::Caustics => "caustics",
            VibeStyle::Aurora => "aurora",
            VibeStyle::Mercury => "mercury",
            VibeStyle::Nebula => "nebula",
            VibeStyle::Drift => "drift",
        }
    }

    pub fn index(self) -> f32 {
        match self {
            VibeStyle::Silk => 0.0,
            VibeStyle::Caustics => 1.0,
            VibeStyle::Aurora => 2.0,
            VibeStyle::Mercury => 3.0,
            VibeStyle::Nebula => 4.0,
            VibeStyle::Drift => 5.0,
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "caustics" => VibeStyle::Caustics,
            "aurora" => VibeStyle::Aurora,
            "mercury" => VibeStyle::Mercury,
            "nebula" => VibeStyle::Nebula,
            "drift" => VibeStyle::Drift,
            "silk" => VibeStyle::Silk,
            _ => VibeStyle::Mercury,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct VibePalette {
    pub track: [f32; 3],
    pub lumen: [f32; 3],
}

impl Default for VibePalette {
    fn default() -> Self {
        Self {
            // Default royal indigo (#2b2593) & soft periwinkle (#aeaeff) palette when no track is playing
            track: [0.1686, 0.1451, 0.5765],
            lumen: [0.6824, 0.6824, 1.0000],
        }
    }
}

/// Sentinel background colors intercepted by our native D3D11 HLSL shader in `shaders.hlsl`.
/// Exact IEEE-754 dyadic fractions — zero rounding error, zero CPU baking, true monitor-Hz!
#[inline]
pub fn vibe_hero_bg() -> Hsla {
    Hsla {
        h: VIBE_SENTINEL_H,
        s: VIBE_SENTINEL_S,
        l: VIBE_SENTINEL_L,
        a: VIBE_SENTINEL_A_HERO,
    }
}

#[inline]
pub fn vibe_backdrop_bg() -> Hsla {
    Hsla {
        h: VIBE_SENTINEL_H,
        s: VIBE_SENTINEL_S,
        l: VIBE_SENTINEL_L,
        a: VIBE_SENTINEL_A_BACKDROP,
    }
}

#[inline]
pub fn vibe_eq_bg() -> Hsla {
    Hsla {
        h: VIBE_SENTINEL_H,
        s: VIBE_SENTINEL_S,
        l: VIBE_SENTINEL_L,
        a: VIBE_SENTINEL_A_EQ,
    }
}

fn boost_rgb(r: f32, g: f32, b: f32) -> [f32; 3] {
    let max = r.max(g).max(b).max(0.001);
    let min = r.min(g).min(b);
    let avg = (r + g + b) / 3.0;
    let mut nr = avg + (r - avg) * 1.45;
    let mut ng = avg + (g - avg) * 1.45;
    let mut nb = avg + (b - avg) * 1.45;
    let lum = 0.299 * nr + 0.587 * ng + 0.114 * nb;
    if lum < 0.38 {
        let s = 0.52 / lum.max(0.12);
        nr *= s;
        ng *= s;
        nb *= s;
    }
    if max - min < 0.08 {
        return [0.22, 0.72, 0.98];
    }
    [nr.clamp(0.05, 1.0), ng.clamp(0.05, 1.0), nb.clamp(0.05, 1.0)]
}

pub fn extract_palette_from_file(path: &Path) -> Option<VibePalette> {
    let img = image::open(path).ok()?.thumbnail(32, 32).to_rgba8();
    let mut buckets: Vec<(f32, f32, f32, f32, f32)> = Vec::with_capacity(256);
    for p in img.pixels() {
        if p[3] < 160 {
            continue;
        }
        let r = p[0] as f32 / 255.0;
        let g = p[1] as f32 / 255.0;
        let b = p[2] as f32 / 255.0;
        let lum = 0.299 * r + 0.587 * g + 0.114 * b;
        if lum < 0.08 || lum > 0.94 {
            continue;
        }
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let sat = if max > 0.0 { (max - min) / max } else { 0.0 };
        let w = 0.2 + sat * 2.2;
        let hue = (3.0f32.sqrt() * (g - b)).atan2(2.0 * r - g - b);
        buckets.push((r, g, b, w, hue));
    }
    if buckets.is_empty() {
        return None;
    }
    buckets.sort_by(|a, b| b.3.partial_cmp(&a.3).unwrap_or(std::cmp::Ordering::Equal));
    let p = buckets[0];
    let track = boost_rgb(p.0, p.1, p.2);
    let mut best_sec = None;
    let mut best_score = 0.0f32;
    for q in buckets.iter().skip(1).take(120) {
        let mut dh = (q.4 - p.4).abs();
        if dh > std::f32::consts::PI {
            dh = std::f32::consts::TAU - dh;
        }
        let sc = q.3 * (0.35 + dh);
        if dh > 0.65 && sc > best_score {
            best_score = sc;
            best_sec = Some(*q);
        }
    }
    let lumen = if let Some(s) = best_sec {
        boost_rgb(s.0, s.1, s.2)
    } else {
        [
            (track[0] * 0.45 + 0.28).clamp(0.15, 0.95),
            (track[1] * 0.45 + 0.42).clamp(0.15, 0.95),
            (track[2] * 0.45 + 0.58).clamp(0.15, 0.95),
        ]
    };
    Some(VibePalette { track, lumen })
}

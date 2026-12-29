use gpui::{
    canvas, div, fill, point, prelude::*, px, size, svg, AssetSource, Bounds, Hsla, IntoElement,
    PathBuilder, Result, SharedString, Styled,
};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Instant;

/// Zero-copy embedded icon asset table so `svg().path(...)` never re-hashes XML bytes,
/// never copies SVG slices into `Arc<[u8]>`, and never allocates `__binary_svg__{hash}` strings.
pub struct CosmosIconAssets;

fn icon_table() -> &'static [(&'static str, &'static [u8])] {
    static TABLE: OnceLock<Vec<(&'static str, &'static [u8])>> = OnceLock::new();
    TABLE.get_or_init(|| {
        vec![
            ("icons/cosmos_star.svg", COSMOS_STAR),
            ("icons/home.svg", HOME),
            ("icons/search.svg", SEARCH),
            ("icons/heart.svg", HEART),
            ("icons/heart_filled.svg", HEART_FILLED),
            ("icons/library.svg", LIBRARY),
            ("icons/download.svg", DOWNLOAD),
            ("icons/radio.svg", RADIO),
            ("icons/sliders.svg", SLIDERS),
            ("icons/history.svg", HISTORY),
            ("icons/bar_chart.svg", BAR_CHART),
            ("icons/settings.svg", SETTINGS),
            ("icons/plus.svg", PLUS),
            ("icons/disc.svg", DISC),
            ("icons/wind.svg", WIND),
            ("icons/waves.svg", WAVES),
            ("icons/sparkles.svg", SPARKLES),
            ("icons/droplet.svg", DROPLET),
            ("icons/cloud_fog.svg", CLOUD_FOG),
            ("icons/infinity.svg", INFINITY),
            ("icons/play.svg", PLAY),
            ("icons/pause.svg", PAUSE),
            ("icons/skip_back.svg", SKIP_BACK),
            ("icons/skip_forward.svg", SKIP_FORWARD),
            ("icons/shuffle.svg", SHUFFLE),
            ("icons/repeat.svg", REPEAT),
            ("icons/repeat_1.svg", REPEAT_1),
            ("icons/volume_2.svg", VOLUME_2),
            ("icons/lyrics.svg", LYRICS),
            ("icons/thumbs_down.svg", THUMBS_DOWN),
            ("icons/chevron_right.svg", CHEVRON_RIGHT),
            ("icons/arrow_left.svg", ARROW_LEFT),
            ("icons/tl_close.svg", TL_CLOSE),
            ("icons/tl_min.svg", TL_MIN),
            ("icons/tl_max.svg", TL_MAX),
            ("icons/imp_sc.svg", IMP_SC),
            ("icons/imp_ym.svg", IMP_YM),
            ("icons/imp_sp.svg", IMP_SP),
            ("icons/import_in.svg", IMPORT_IN),
            ("icons/x_icon.svg", X_ICON),
            ("icons/headphones.svg", HEADPHONES),
            ("icons/check_circle.svg", CHECK_CIRCLE),
            ("icons/upload.svg", UPLOAD),
            ("icons/dock.svg", DOCK),
            ("icons/maximize_2.svg", MAXIMIZE_2),
            ("icons/folder_open.svg", FOLDER_OPEN),
            ("icons/sort_desc.svg", SORT_DESC),
            ("icons/rotate_ccw.svg", ROTATE_CCW),
            ("icons/text_quote.svg", TEXT_QUOTE),
            ("icons/refresh.svg", REFRESH),
            ("icons/discord.svg", DISCORD),
            ("icons/external_link.svg", EXTERNAL_LINK),
            ("icons/database.svg", DATABASE),
            ("icons/shield_off.svg", SHIELD_OFF),
            ("icons/globe.svg", GLOBE),
            ("icons/shuffle_mix.svg", SHUFFLE_MIX),
            ("icons/trash.svg", TRASH),
            ("icons/users.svg", USERS),
        ]
    })
}

fn path_for_icon(bytes: &'static [u8]) -> Option<&'static str> {
    static BY_PTR: OnceLock<HashMap<usize, &'static str>> = OnceLock::new();
    let map = BY_PTR.get_or_init(|| {
        icon_table()
            .iter()
            .map(|(path, data)| (data.as_ptr() as usize, *path))
            .collect()
    });
    map.get(&(bytes.as_ptr() as usize)).copied()
}

impl AssetSource for CosmosIconAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        static BY_PATH: OnceLock<HashMap<&'static str, &'static [u8]>> = OnceLock::new();
        let map = BY_PATH.get_or_init(|| icon_table().iter().copied().collect());
        Ok(map.get(path).copied().map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// Embedded vector icon helper: serves static SVGs via `CosmosIconAssets` (zero-copy, cached in
/// GPUI's atlas by `(path, size)`), with `stroke="#ffffff"` tinted crisply to `color` at any DPI.
pub fn icon(bytes: &'static [u8], size_px: f32, color: Hsla) -> impl IntoElement {
    let el = if let Some(path) = path_for_icon(bytes) {
        svg().path(SharedString::from(path))
    } else {
        svg().data(bytes)
    };
    el.size(px(size_px)).flex_shrink_0().text_color(color)
}

fn logo_start_time() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

#[inline]
fn css_ease_in_out(t: f32) -> f32 {
    // Fast analytical smoothstep matching CSS ease-in-out curve with zero loop overhead at 180 Hz
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Exact GPU-vector port of Tauri's `CosmosLogo.tsx` + `styles.css`:
/// calm 18s rotation + staggered 1.4s ease-in-out ray wave (`scaleY 0.76→1.06`, `scaleX 0.94→1.02`, `opacity 0.78→1.0`).
pub fn cosmos_logo_animated(size_px: f32, color: Hsla) -> impl IntoElement {
    div()
        .size(px(size_px))
        .flex_shrink_0()
        .child(
            canvas(
                |bounds, _, _| bounds,
                move |bounds, _, window, _| {
                    const RAYS: usize = 7;
                    const R_OUT: f32 = 17.5;
                    const R_IN: f32 = 6.0;
                    const HUB_R: f32 = R_IN * 0.92;
                    let half_step = std::f32::consts::PI / RAYS as f32;

                    let ox: f32 = bounds.origin.x.into();
                    let oy: f32 = bounds.origin.y.into();
                    let w: f32 = bounds.size.width.into();
                    let h: f32 = bounds.size.height.into();
                    let s = w.min(h) / 40.0;
                    let cx = ox + w * 0.5;
                    let cy = oy + h * 0.5;

                    let elapsed = logo_start_time().elapsed().as_secs_f32();
                    let rot_base = (elapsed / 18.0) * std::f32::consts::TAU;

                    // Central hub circle
                    let hr = HUB_R * s;
                    window.paint_quad(
                        fill(
                            Bounds::new(point(px(cx - hr), px(cy - hr)), size(px(hr * 2.0), px(hr * 2.0))),
                            color,
                        )
                        .corner_radii(px(hr)),
                    );

                    // Local wedge geometry matching CosmosLogo.tsx (pointing up -Y)
                    let lx = R_IN * (-half_step).sin();
                    let ly = -R_IN * (-half_step).cos();
                    let rx = R_IN * half_step.sin();
                    let ry = -R_IN * half_step.cos();
                    let base_pts = [(0.0f32, -R_OUT), (rx, ry), (0.0f32, 0.0f32), (lx, ly)];

                    for i in 0..RAYS {
                        // Exact staggered phase `-(i * (1.4 / 7))s` over 1.4s cycle
                        let p = (elapsed / 1.4 + i as f32 / RAYS as f32).rem_euclid(1.0);
                        let k = if p <= 0.45 {
                            css_ease_in_out(p / 0.45)
                        } else {
                            css_ease_in_out((1.0 - p) / 0.55)
                        };
                        let sy = 0.76 + (1.06 - 0.76) * k;
                        let sx = 0.94 + (1.02 - 0.94) * k;
                        let op = 0.78 + (1.0 - 0.78) * k;

                        let ang = rot_base + i as f32 * (std::f32::consts::TAU / RAYS as f32);
                        let (sa, ca) = ang.sin_cos();

                        let mut pb = PathBuilder::fill();
                        for (idx, (bx, by)) in base_pts.iter().enumerate() {
                            let xs = bx * sx;
                            let ys = by * sy;
                            let xr = xs * ca - ys * sa;
                            let yr = xs * sa + ys * ca;
                            let pt = point(px(cx + xr * s), px(cy + yr * s));
                            if idx == 0 {
                                pb.move_to(pt);
                            } else {
                                pb.line_to(pt);
                            }
                        }
                        pb.close();
                        if let Ok(path) = pb.build() {
                            let mut ray_col = color;
                            ray_col.a *= op;
                            window.paint_path(path, ray_col);
                        }
                    }
                },
            )
            .size_full(),
        )
}

pub static COSMOS_STAR: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40" fill="none">
<circle cx="20" cy="20" r="5.52" fill="#FFFFFF"/>
<g transform="rotate(0 20 20)"><polygon points="20.00,2.50 22.60,14.59 20,20 17.40,14.59" fill="#FFFFFF"/></g>
<g transform="rotate(51.43 20 20)"><polygon points="20.00,2.50 22.60,14.59 20,20 17.40,14.59" fill="#FFFFFF"/></g>
<g transform="rotate(102.86 20 20)"><polygon points="20.00,2.50 22.60,14.59 20,20 17.40,14.59" fill="#FFFFFF"/></g>
<g transform="rotate(154.29 20 20)"><polygon points="20.00,2.50 22.60,14.59 20,20 17.40,14.59" fill="#FFFFFF"/></g>
<g transform="rotate(205.71 20 20)"><polygon points="20.00,2.50 22.60,14.59 20,20 17.40,14.59" fill="#FFFFFF"/></g>
<g transform="rotate(257.14 20 20)"><polygon points="20.00,2.50 22.60,14.59 20,20 17.40,14.59" fill="#FFFFFF"/></g>
<g transform="rotate(308.57 20 20)"><polygon points="20.00,2.50 22.60,14.59 20,20 17.40,14.59" fill="#FFFFFF"/></g>
</svg>"##.as_bytes();

// Sidebar nav icons (Lucide 24x24, stroke 2)
pub static HOME: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>"##.as_bytes();

pub static SEARCH: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/></svg>"##.as_bytes();

pub static HEART: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"/></svg>"##.as_bytes();

pub static HEART_FILLED: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#FFFFFF" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"/></svg>"##.as_bytes();

pub static LIBRARY: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m16 6 4 14"/><path d="M12 6v14"/><path d="M8 8v12"/><path d="M4 4v16"/></svg>"##.as_bytes();

pub static DOWNLOAD: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" x2="12" y1="15" y2="3"/></svg>"##.as_bytes();

pub static RADIO: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4.9 19.1C1 15.2 1 8.8 4.9 4.9"/><path d="M7.8 16.2c-2.3-2.3-2.3-6.1 0-8.5"/><circle cx="12" cy="12" r="2"/><path d="M16.2 7.8c2.3 2.3 2.3 6.1 0 8.5"/><path d="M19.1 4.9C23 8.8 23 15.1 19.1 19"/></svg>"##.as_bytes();

pub static SLIDERS: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="21" x2="14" y1="4" y2="4"/><line x1="10" x2="3" y1="4" y2="4"/><line x1="21" x2="12" y1="12" y2="12"/><line x1="8" x2="3" y1="12" y2="12"/><line x1="21" x2="16" y1="20" y2="20"/><line x1="12" x2="3" y1="20" y2="20"/><line x1="14" x2="14" y1="2" y2="6"/><line x1="8" x2="8" y1="10" y2="14"/><line x1="16" x2="16" y1="18" y2="22"/></svg>"##.as_bytes();

pub static HISTORY: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/></svg>"##.as_bytes();

pub static BAR_CHART: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 3v16a2 2 0 0 0 2 2h16"/><path d="M18 17V9"/><path d="M13 17V5"/><path d="M8 17v-3"/></svg>"##.as_bytes();

pub static SETTINGS: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/></svg>"##.as_bytes();

pub static PLUS: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14"/><path d="M12 5v14"/></svg>"##.as_bytes();

pub static DISC: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><path d="M6 12c0-1.7.7-3.2 1.8-4.2"/><circle cx="12" cy="12" r="2"/><path d="M18 12c0 1.7-.7 3.2-1.8 4.2"/></svg>"##.as_bytes();

// Vibe style switcher icons (matches screenshot exact order: wind, waves, sparkles, droplet, cloud-fog, infinity)
pub static WIND: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17.7 7.7a2.5 2.5 0 1 1 1.8 4.3H2"/><path d="M9.6 4.6A2 2 0 1 1 11 8H2"/><path d="M12.6 19.4A2 2 0 1 0 14 16H2"/></svg>"##.as_bytes();

pub static WAVES: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 6c.6.5 1.2 1 2.5 1C7 7 7 5 9.5 5c2.6 0 2.4 2 5 2 2.5 0 2.5-2 5-2 1.3 0 1.9.5 2.5 1"/><path d="M2 12c.6.5 1.2 1 2.5 1 2.5 0 2.5-2 5-2 2.6 0 2.4 2 5 2 2.5 0 2.5-2 5-2 1.3 0 1.9.5 2.5 1"/><path d="M2 18c.6.5 1.2 1 2.5 1 2.5 0 2.5-2 5-2 2.6 0 2.4 2 5 2 2.5 0 2.5-2 5-2 1.3 0 1.9.5 2.5 1"/></svg>"##.as_bytes();

pub static SPARKLES: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z"/><path d="M20 3v4"/><path d="M22 5h-4"/></svg>"##.as_bytes();

pub static DROPLET: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 22a7 7 0 0 0 7-7c0-2-1-3.9-3-5.5s-3.5-4-4-6.5c-.5 2.5-2 4.9-4 6.5C6 11.1 5 13 5 15a7 7 0 0 0 7 7z"/></svg>"##.as_bytes();

pub static CLOUD_FOG: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242"/><path d="M16 17H7"/><path d="M17 21H9"/></svg>"##.as_bytes();

pub static INFINITY: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 12c-2-2.67-4-4-6-4a4 4 0 1 0 0 8c2 0 4-1.33 6-4Zm0 0c2 2.67 4 4 6 4a4 4 0 0 0 0-8c-2 0-4 1.33-6 4Z"/></svg>"##.as_bytes();

// Player & UI controls
pub static PLAY: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#FFFFFF" stroke="none"><polygon points="6 4 20 12 6 20 6 4"/></svg>"##.as_bytes();

pub static PAUSE: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#FFFFFF" stroke="none"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>"##.as_bytes();

pub static SKIP_BACK: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="19 20 9 12 19 4 19 20"/><line x1="5" x2="5" y1="19" y2="5"/></svg>"##.as_bytes();

pub static SKIP_FORWARD: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="5 4 15 12 5 20 5 4"/><line x1="19" x2="19" y1="5" y2="19"/></svg>"##.as_bytes();

pub static SHUFFLE: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 18h1.4c1.3 0 2.5-.6 3.3-1.7l6.1-8.6c.7-1.1 2-1.7 3.3-1.7H22"/><path d="m18 2 4 4-4 4"/><path d="M2 6h1.9c1.5 0 2.9.9 3.6 2.2"/><path d="M22 18h-5.9c-1.3 0-2.6-.7-3.3-1.8l-.5-.8"/><path d="m18 14 4 4-4 4"/></svg>"##.as_bytes();

pub static REPEAT: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m17 2 4 4-4 4"/><path d="M3 11v-1a4 4 0 0 1 4-4h14"/><path d="m7 22-4-4 4-4"/><path d="M21 13v1a4 4 0 0 1-4 4H3"/></svg>"##.as_bytes();

pub static REPEAT_1: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m17 2 4 4-4 4"/><path d="M3 11v-1a4 4 0 0 1 4-4h14"/><path d="m7 22-4-4 4-4"/><path d="M21 13v1a4 4 0 0 1-4 4H3"/><path d="M11 10h1v4"/></svg>"##.as_bytes();

pub static VOLUME_2: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>"##.as_bytes();

pub static LYRICS: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="21" x2="3" y1="6" y2="6"/><line x1="15" x2="3" y1="12" y2="12"/><line x1="17" x2="3" y1="18" y2="18"/></svg>"##.as_bytes();

pub static THUMBS_DOWN: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 14V2"/><path d="M9 18.12 10 14H4.17a2 2 0 0 1-1.92-2.56l2.33-8A2 2 0 0 1 6.5 2H20a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-2.76a2 2 0 0 0-1.79 1.11L12 22a3.13 3.13 0 0 1-3-3.88Z"/></svg>"##.as_bytes();

pub static CHEVRON_RIGHT: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="m9 18 6-6-6-6"/></svg>"##.as_bytes();

pub static ARROW_LEFT: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="m12 19-7-7 7-7"/><path d="M19 12H5"/></svg>"##.as_bytes();

pub static TL_CLOSE: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round"><line x1="3.2" y1="3.2" x2="8.8" y2="8.8"/><line x1="8.8" y1="3.2" x2="3.2" y2="8.8"/></svg>"##.as_bytes();
pub static TL_MIN: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round"><line x1="2.8" y1="6" x2="9.2" y2="6"/></svg>"##.as_bytes();
pub static TL_MAX: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="#ffffff"><polygon points="2.7,3.6 2.7,9.3 8.4,9.3"/><polygon points="9.3,8.4 9.3,2.7 3.6,2.7"/></svg>"##.as_bytes();

// Clean recognizable flat-white platform icons matching Cosmos style
// SoundCloud: classic cloud silhouette with crisp left equalizer bars
pub static IMP_SC: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><rect x="1.5" y="13.2" width="1.6" height="4.0" rx="0.8"/><rect x="4.1" y="11.2" width="1.6" height="6.0" rx="0.8"/><rect x="6.7" y="10.0" width="1.6" height="7.2" rx="0.8"/><path d="M9.7 17.2h9.0a3.4 3.4 0 0 0 .35-6.78 4.8 4.8 0 0 0-9.12-1.45A3.2 3.2 0 0 0 9.7 17.2z"/></svg>"##.as_bytes();
// Yandex Music: clean crisp 4-point rounded star sparkle
pub static IMP_YM: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path d="M12 2.2C12.7 7.6 16.4 11.3 21.8 12C16.4 12.7 12.7 16.4 12 21.8C11.3 16.4 7.6 12.7 2.2 12C7.6 11.3 11.3 7.6 12 2.2Z"/></svg>"##.as_bytes();
// Spotify: three clean tilted parallel curved arcs
pub static IMP_SP: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-linecap="round"><path d="M3.4 8.6C9.2 6.8 15.6 7.3 20.6 10.2" stroke-width="2.4"/><path d="M4.8 13.1C9.7 11.6 15.1 12.0 19.3 14.5" stroke-width="2.1"/><path d="M6.2 17.3C10.2 16.2 14.5 16.5 17.9 18.5" stroke-width="1.8"/></svg>"##.as_bytes();
pub static IMPORT_IN: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4"/><polyline points="10 17 15 12 10 7"/><line x1="15" x2="3" y1="12" y2="12"/></svg>"##.as_bytes();

pub static X_ICON: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>"##.as_bytes();

pub static HEADPHONES: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 18 0v7a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3"/></svg>"##.as_bytes();

pub static CHECK_CIRCLE: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><path d="m9 12 2 2 4-4"/></svg>"##.as_bytes();

pub static UPLOAD: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" x2="12" y1="3" y2="15"/></svg>"##.as_bytes();

pub static DOCK: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="20" height="16" x="2" y="4" rx="2"/><rect width="8" height="6" x="11" y="11" rx="1" fill="#FFFFFF" stroke="none"/></svg>"##.as_bytes();

pub static MAXIMIZE_2: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" x2="14" y1="3" y2="10"/><line x1="3" x2="10" y1="21" y2="14"/></svg>"##.as_bytes();

pub static FOLDER_OPEN: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"/></svg>"##.as_bytes();

pub static SORT_DESC: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m3 16 4 4 4-4"/><path d="M7 20V4"/><path d="M11 4h10"/><path d="M11 8h7"/><path d="M11 12h4"/></svg>"##.as_bytes();

pub static ROTATE_CCW: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/></svg>"##.as_bytes();

pub static TEXT_QUOTE: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 6H3"/><path d="M21 12H8"/><path d="M21 18H8"/><path d="M3 12v6"/></svg>"##.as_bytes();

pub static REFRESH: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/></svg>"##.as_bytes();

pub static DISCORD: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#FFFFFF"><path d="M20.317 4.37a19.79 19.79 0 0 0-4.885-1.515.074.074 0 0 0-.079.037c-.21.375-.444.864-.608 1.25a18.27 18.27 0 0 0-5.487 0 12.64 12.64 0 0 0-.617-1.25.077.077 0 0 0-.079-.037A19.736 19.736 0 0 0 3.677 4.37a.07.07 0 0 0-.032.027C.533 9.046-.32 13.58.099 18.057a.082.082 0 0 0 .031.057 19.9 19.9 0 0 0 5.993 3.03.078.078 0 0 0 .084-.028c.462-.63.874-1.295 1.226-1.994.021-.041.001-.09-.041-.106a13.107 13.107 0 0 1-1.872-.892.077.077 0 0 1-.008-.128 10.2 10.2 0 0 0 .372-.292.074.074 0 0 1 .077-.01c3.928 1.793 8.18 1.793 12.062 0a.074.074 0 0 1 .078.01c.12.098.246.198.373.292a.077.077 0 0 1-.006.127 12.299 12.299 0 0 1-1.873.892.077.077 0 0 0-.041.107c.36.698.772 1.362 1.225 1.993a.076.076 0 0 0 .084.028 19.839 19.839 0 0 0 6.002-3.03.077.077 0 0 0 .032-.054c.5-5.177-.838-9.674-3.549-13.66a.061.061 0 0 0-.031-.028ZM8.02 15.33c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.956-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.956 2.418-2.157 2.418Zm7.975 0c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.955-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.946 2.418-2.157 2.418Z"/></svg>"##.as_bytes();

pub static EXTERNAL_LINK: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/></svg>"##.as_bytes();

pub static DATABASE: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><ellipse cx="12" cy="5" rx="9" ry="3"/><path d="M3 5v14a9 3 0 0 0 18 0V5"/><path d="M3 12a9 3 0 0 0 18 0"/></svg>"##.as_bytes();

pub static SHIELD_OFF: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m2 2 20 20"/><path d="M5 5a1 1 0 0 0-1 1v7c0 5 3.5 7.5 7.67 8.94a1 1 0 0 0 .67.01c2.35-.82 4.48-1.97 5.9-3.71"/><path d="M9.309 3.652A12.252 12.252 0 0 0 11.24 2.28a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1v7a9.784 9.784 0 0 1-.08 1.264"/></svg>"##.as_bytes();

pub static GLOBE: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"/><path d="M2 12h20"/></svg>"##.as_bytes();

pub static SHUFFLE_MIX: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 12h4l3-7 6 14 3-7h4"/></svg>"##.as_bytes();

pub static TRASH: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/></svg>"##.as_bytes();

pub static USERS: &[u8] = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/></svg>"##.as_bytes();

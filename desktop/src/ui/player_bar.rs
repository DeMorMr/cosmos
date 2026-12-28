use crate::icons;
use crate::images::thumb_url;
use crate::ui::app::{CosmosApp, RepeatMode, Route};
use crate::ui::theme::{
    c, format_time, BG_PILL, BG_PILL_HOVER, DANGER, HEART, SUCCESS, TEXT_DARK, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, WHITE,
};
use gpui::{
    canvas, div, fill, img, linear_color_stop, linear_gradient, point, prelude::*, px, size,
    Bounds, Context, FontWeight, MouseButton, MouseDownEvent, ObjectFit,
};

/// Cached FNV-1a waveform bar heights matching PlayerBar.tsx (220 bars) — zero per-frame allocs at 180 Hz!
fn compute_wave_bars(track_id: &str, count: usize) -> std::rc::Rc<Vec<f32>> {
    use std::cell::RefCell;
    use std::rc::Rc;
    thread_local! {
        static CACHE: RefCell<(String, usize, Rc<Vec<f32>>)> = RefCell::new((String::new(), 0, Rc::new(Vec::new())));
    }
    CACHE.with(|cell| {
        let mut c = cell.borrow_mut();
        if c.1 == count && c.0 == track_id {
            return Rc::clone(&c.2);
        }
        let mut h: u32 = 2166136261;
        for b in track_id.bytes() {
            h ^= b as u32;
            h = h.wrapping_mul(16777619);
        }
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            h = (h ^ (i as u32).wrapping_mul(2654435761)).wrapping_mul(1597334677);
            let r = (h % 1000) as f32 / 1000.0;
            let env = ((i as f32 / count.max(1) as f32) * std::f32::consts::PI).sin() * 0.42 + 0.58;
            out.push(((0.28 + r * 0.72) * env).clamp(0.18, 1.0));
        }
        let rc = Rc::new(out);
        c.0.clear();
        c.0.push_str(track_id);
        c.1 = count;
        c.2 = Rc::clone(&rc);
        rc
    })
}

pub fn render_player_bar(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let Some(track) = app.current_track.clone() else {
        return div().into_any_element();
    };
    let snap = app.audio.snapshot();
    let liked = app.is_liked(&track.id);
    let is_offline = app.local_path_for_track(&track.id).is_some() || track.is_local;
    let dur = if snap.duration_sec > 0.0 {
        snap.duration_sec
    } else {
        track.duration_sec as f64
    };
    // Smooth 180 Hz playhead extrapolation between audio thread ticks (zero jerky stepping on skip!)
    let smooth_pos = if snap.is_playing && !snap.is_loading {
        (snap.position_sec + snap.position_updated_at.elapsed().as_secs_f64()).clamp(0.0, dur)
    } else if snap.is_loading {
        0.0
    } else {
        snap.position_sec.clamp(0.0, dur)
    };
    let pct = if dur > 0.0 {
        (smooth_pos / dur).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let cover_path = app.cover_path_for_track(&track);
    let t_like = track.clone();
    let t_add = track.clone();
    let t_dl = track.clone();
    let dl_prog = app.download_progress.get(&track.id).copied();
    let artist_block = track.artist.clone();
    let artist_id_nav = track.artist_id.clone();

    // Tall crisp FFT waveform bars sticking UP ABOVE the top edge of the rounded player card (no bounding box behind them!)
    let heights = compute_wave_bars(&track.id, 220);
    let is_playing = snap.is_playing;
    let fft_bars = app.audio_metrics.bars;
    let automix_zone_frac = if app.automix_enabled
        && app.repeat_mode != RepeatMode::One
        && app.queue.len() > 1
        && dur >= 25.0
    {
        (app.automix_seconds as f64 / dur).clamp(0.0, 0.35) as f32
    } else {
        0.0
    };
    let wb_store = app.waveform_bounds.clone();
    let wb_click = app.waveform_bounds.clone();

    let waveform = div()
        .id("waveform-scrubber-wrap")
        .w_full()
        .h(px(22.))
        .px(px(12.))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                let b = wb_click.get();
                let w: f32 = b.size.width.into();
                if w > 1.0 && dur > 0.0 {
                    let frac =
                        ((f32::from(ev.position.x) - f32::from(b.origin.x)) / w).clamp(0.0, 1.0);
                    this.audio.seek(dur * frac as f64);
                    cx.notify();
                }
            }),
        )
        .child(
            canvas(
                move |bounds, _, _| {
                    wb_store.set(bounds);
                    bounds
                },
                move |bounds, _, window, _| {
                    let total_w: f32 = bounds.size.width.into();
                    let total_h: f32 = bounds.size.height.into();
                    if total_w <= 2.0 || total_h <= 2.0 {
                        return;
                    }
                    let ox: f32 = bounds.origin.x.into();
                    let oy: f32 = bounds.origin.y.into();
                    let bar_w = 2.0f32;
                    let gap = 2.6f32;
                    let step = bar_w + gap;
                    let count = ((total_w / step).floor() as usize).max(1);
                    let played_col = c(0xebf4ffe6); // rgba(235, 244, 255, 0.90)
                    let unplayed_col = c(0xffffff2c); // rgba(255, 255, 255, 0.17)
                    let automix_start_frac = if automix_zone_frac > 0.01 {
                        (1.0 - automix_zone_frac).clamp(0.55, 0.99)
                    } else {
                        2.0
                    };
                    let mix_col = c(0xffffff52); // subtle neutral AutoMix cue zone (matches DESIGN.md)

                    for i in 0..count {
                        let u = i as f32 / (count - 1).max(1) as f32;
                        let hi = (u * (heights.len() - 1) as f32).floor() as usize;
                        let shape = heights[hi.min(heights.len() - 1)];
                        let live_boost = if is_playing && !snap.is_loading {
                            fft_bars[i % 48] * 0.55
                        } else {
                            0.0
                        };
                        let amp = (shape * 0.62 + live_boost).clamp(0.0, 1.0);
                        let bh = (amp * (total_h - 1.0)).max(2.0);
                        let x = ox + i as f32 * step;
                        let y = oy + (total_h - bh);
                        let bar_color = if u <= pct {
                            played_col
                        } else if u >= automix_start_frac {
                            mix_col
                        } else {
                            unplayed_col
                        };
                        window.paint_quad(
                            fill(
                                Bounds::new(point(px(x), px(y)), size(px(bar_w), px(bh))),
                                bar_color,
                            )
                            .corner_radii(px(1.0)),
                        );
                    }

                    // Crisp 2px white playhead cursor
                    if dur > 0.0 {
                        let px_pos = (ox + pct * total_w - 1.0).clamp(ox, ox + total_w - 2.0);
                        window.paint_quad(fill(
                            Bounds::new(point(px(px_pos), px(oy)), size(px(2.0), px(total_h))),
                            c(WHITE),
                        ));
                    }
                },
            )
            .size_full(),
        );

    // Exact Tauri `.skeuo-volume` slider (82px wide, 4px track, 12px white circular thumb)
    let vol = snap.volume.clamp(0.0, 1.0);
    let vb_store = app.vol_bounds.clone();
    let vb_click = app.vol_bounds.clone();
    let vol_slider = div()
        .id("vol-slider-wrap")
        .w(px(82.))
        .h(px(20.))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                let b = vb_click.get();
                let w: f32 = b.size.width.into();
                if w > 1.0 {
                    let v =
                        ((f32::from(ev.position.x) - f32::from(b.origin.x)) / w).clamp(0.0, 1.0);
                    this.audio.set_volume(v);
                    cx.notify();
                }
            }),
        )
        .child(
            canvas(
                move |bounds, _, _| {
                    vb_store.set(bounds);
                    bounds
                },
                move |bounds, _, window, _| {
                    let ox: f32 = bounds.origin.x.into();
                    let oy: f32 = bounds.origin.y.into();
                    let w: f32 = bounds.size.width.into();
                    let h: f32 = bounds.size.height.into();
                    let cy = oy + h * 0.5;
                    let track_h = 4.0f32;
                    let fill_w = (w * vol).clamp(0.0, w);
                    window.paint_quad(
                        fill(
                            Bounds::new(
                                point(bounds.origin.x, px(cy - track_h * 0.5)),
                                size(px(w), px(track_h)),
                            ),
                            c(0xffffff33),
                        )
                        .corner_radii(px(2.)),
                    );
                    if fill_w > 1.0 {
                        window.paint_quad(
                            fill(
                                Bounds::new(
                                    point(bounds.origin.x, px(cy - track_h * 0.5)),
                                    size(px(fill_w), px(track_h)),
                                ),
                                c(WHITE),
                            )
                            .corner_radii(px(2.)),
                        );
                    }
                    let thumb_d = 12.0f32;
                    let tx = (ox + fill_w - thumb_d * 0.5).clamp(ox, ox + w - thumb_d);
                    window.paint_quad(
                        fill(
                            Bounds::new(
                                point(px(tx), px(cy - thumb_d * 0.5)),
                                size(px(thumb_d), px(thumb_d)),
                            ),
                            c(WHITE),
                        )
                        .corner_radii(px(thumb_d * 0.5)),
                    );
                },
            )
            .size_full(),
        );

    let err_badge = snap.error_msg.clone();
    let show_analog_btn = snap.is_drm_mirror
        || err_badge
            .as_deref()
            .map(|e| e.to_lowercase().contains("drm"))
            .unwrap_or(false)
        || app.analog_active_mirror_id.as_deref() == Some(track.id.as_str());

    // Outer container: waveform rises freely ABOVE the rounded translucent deck card (pure neutral rgba(12,14,19,0.68), zero blue gradient!)
    div()
        .relative()
        .mx(px(10.))
        .mb(px(10.))
        .flex_shrink_0()
        .flex()
        .flex_col()
        // Bars sit directly above the top edge of the rounded player deck (overlapping slightly with no background box!)
        .child(
            div()
                .relative()
                .w_full()
                .mb(px(-2.))
                .child(waveform),
        )
        // Exact Tauri `.player-bar` card: neutral translucent rgba(12,14,19,0.68), soft shadow, no blue gradient!
        .child(
            div()
                .relative()
                .w_full()
                .h(px(58.))
                .px(px(16.))
                .rounded(px(crate::ui::theme::RADIUS_LG))
                .bg(c(crate::ui::theme::BG_PLAYER))
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(8.), c(0x0000005c))
                        .blur_radius(px(24.))
                        .spread_radius(px(-2.)),
                ])
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.))
                // Left column (`1fr`)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(12.))
                        .overflow_hidden()
                        .child(
                            div()
                                .id("player-cover-dock")
                                .size(px(44.))
                                .rounded(px(8.))
                                .overflow_hidden()
                                .flex_shrink_0()
                                .cursor_pointer()
                                .bg(c(0xffffff10))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_lyrics(cx);
                                }))
                                .child(if let Some(p) = cover_path {
                                    img(p)
                                        .w_full()
                                        .h_full()
                                        .rounded(px(8.))
                                        .object_fit(ObjectFit::Cover)
                                        .into_any_element()
                                } else {
                                    div()
                                        .size_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_color(c(TEXT_MUTED))
                                        .child("♪")
                                        .into_any_element()
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .gap(px(1.))
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c(TEXT_PRIMARY))
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(track.title.clone()),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_row()
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .id("player-artist-link")
                                                .max_w_full()
                                                .text_size(px(11.5))
                                                .text_color(c(TEXT_SECONDARY))
                                                .hover(|s| s.text_color(c(WHITE)))
                                                .cursor_pointer()
                                                .whitespace_nowrap()
                                                .text_ellipsis()
                                                .when_some(artist_id_nav, |el, aid| {
                                                    el.on_click(cx.listener(move |this, _, _, cx| {
                                                        this.navigate(Route::Artist(aid.clone()), cx);
                                                    }))
                                                })
                                                .child(track.artist.clone()),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .flex_shrink_0()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .id("player-like")
                                        .size(px(30.))
                                        .rounded(px(8.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .hover(|s| s.bg(c(BG_PILL)))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_like(t_like.clone(), cx);
                                        }))
                                        .child(icons::icon(
                                            if liked {
                                                icons::HEART_FILLED
                                            } else {
                                                icons::HEART
                                            },
                                            15.0,
                                            if liked { c(HEART) } else { c(TEXT_SECONDARY) },
                                        )),
                                )
                                .child(
                                    div()
                                        .id("player-add-pl")
                                        .size(px(30.))
                                        .rounded(px(8.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .hover(|s| s.bg(c(BG_PILL)))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_playlist_picker(t_add.clone(), cx);
                                        }))
                                        .child(icons::icon(icons::PLUS, 14.5, c(TEXT_SECONDARY))),
                                )
                                .when(!track.is_local, |el| {
                                    el.child(
                                        div()
                                            .id("player-block")
                                            .size(px(30.))
                                            .rounded(px(8.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .hover(|s| s.bg(c(BG_PILL)))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.block_artist(artist_block.clone(), cx);
                                            }))
                                            .child(icons::icon(
                                                icons::THUMBS_DOWN,
                                                14.0,
                                                c(TEXT_MUTED),
                                            )),
                                    )
                                })
                                .when(!is_offline, |el| {
                                    el.child(if let Some(p) = dl_prog {
                                        div()
                                            .size(px(30.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(crate::ui::views::render_dl_ring(p, 16.0))
                                            .into_any_element()
                                    } else {
                                        div()
                                            .id("player-dl-btn")
                                            .size(px(30.))
                                            .rounded(px(8.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(c(BG_PILL)))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.download_track(t_dl.clone(), cx);
                                            }))
                                            .child(icons::icon(
                                                icons::DOWNLOAD,
                                                15.0,
                                                c(TEXT_MUTED),
                                            ))
                                            .into_any_element()
                                    })
                                }),
                        ),
                )
                // Center column (`auto`) — fixed timer width prevents any pixel jitter!
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            div()
                                .id("btn-shuffle")
                                .size(px(30.))
                                .rounded(px(8.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(c(BG_PILL)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_shuffle(cx);
                                }))
                                .child(icons::icon(
                                    icons::SHUFFLE,
                                    15.0,
                                    if app.shuffle { c(WHITE) } else { c(TEXT_MUTED) },
                                )),
                        )
                        .child(
                            div()
                                .id("btn-prev")
                                .size(px(30.))
                                .rounded(px(8.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(c(BG_PILL)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.prev_track(cx);
                                }))
                                .child(icons::icon(icons::SKIP_BACK, 17.0, c(WHITE))),
                        )
                        .child(
                            div()
                                .id("btn-playpause")
                                .size(px(40.))
                                .rounded_full()
                                .bg(c(WHITE))
                                .hover(|s| s.opacity(0.90))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_play_pause(cx);
                                }))
                                .child(icons::icon(
                                    if snap.is_playing {
                                        icons::PAUSE
                                    } else {
                                        icons::PLAY
                                    },
                                    17.0,
                                    c(TEXT_DARK),
                                )),
                        )
                        .child(
                            div()
                                .id("btn-next")
                                .size(px(30.))
                                .rounded(px(8.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(c(BG_PILL)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.next_track(false, cx);
                                }))
                                .child(icons::icon(icons::SKIP_FORWARD, 17.0, c(WHITE))),
                        )
                        .child(
                            div()
                                .id("btn-repeat")
                                .size(px(30.))
                                .rounded(px(8.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(c(BG_PILL)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cycle_repeat(cx);
                                }))
                                .child(icons::icon(
                                    if app.repeat_mode == RepeatMode::One {
                                        icons::REPEAT_1
                                    } else {
                                        icons::REPEAT
                                    },
                                    15.0,
                                    if app.repeat_mode != RepeatMode::Off {
                                        c(WHITE)
                                    } else {
                                        c(TEXT_MUTED)
                                    },
                                )),
                        )
                        .child(
                            div()
                                .w(px(74.))
                                .flex_shrink_0()
                                .ml(px(6.))
                                .whitespace_nowrap()
                                .text_size(px(11.))
                                .text_color(if err_badge.is_some() {
                                    c(DANGER)
                                } else {
                                    c(TEXT_MUTED)
                                })
                                .child(if let Some(e) = err_badge {
                                    e
                                } else {
                                    format!(
                                        "{} / {}",
                                        format_time(smooth_pos),
                                        format_time(dur)
                                    )
                                }),
                        )
                        .when(show_analog_btn, |el| {
                            el.child(
                                div()
                                    .id("player-find-analog")
                                    .size(px(24.))
                                    .ml(px(4.))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(c(BG_PILL)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_analog_modal(cx);
                                    }))
                                    .child(icons::icon(icons::SEARCH, 12.5, c(TEXT_SECONDARY))),
                            )
                        }),
                )
                // Right column (`1fr`) — ZERO text badges (no HLS/LOCAL/MP3/192k)!
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .gap(px(6.))
                        .child(
                            div()
                                .id("btn-player-eq")
                                .size(px(30.))
                                .rounded(px(8.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(c(BG_PILL_HOVER)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.navigate(Route::Equalizer, cx);
                                }))
                                .child(icons::icon(
                                    icons::SLIDERS,
                                    15.0,
                                    if app.eq_enabled {
                                        c(SUCCESS)
                                    } else {
                                        c(TEXT_SECONDARY)
                                    },
                                )),
                        )
                        .child(
                            div()
                                .id("btn-dock-mode")
                                .size(px(30.))
                                .rounded(px(8.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .bg(if app.lyrics_open {
                                    c(0xffffff26)
                                } else {
                                    c(0x00000000)
                                })
                                .hover(|s| s.bg(c(BG_PILL_HOVER)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_lyrics(cx);
                                }))
                                .child(icons::icon(
                                    icons::LYRICS,
                                    15.0,
                                    if app.lyrics_open {
                                        c(WHITE)
                                    } else {
                                        c(TEXT_SECONDARY)
                                    },
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .id("btn-mute")
                                        .size(px(30.))
                                        .rounded(px(8.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(c(BG_PILL_HOVER)))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if vol > 0.01 {
                                                this.audio.set_volume(0.0);
                                            } else {
                                                this.audio.set_volume(0.8);
                                            }
                                            cx.notify();
                                        }))
                                        .child(icons::icon(
                                            icons::VOLUME_2,
                                            15.0,
                                            c(TEXT_SECONDARY),
                                        )),
                                )
                                .child(vol_slider),
                        ),
                ),
        )
        .into_any_element()
}

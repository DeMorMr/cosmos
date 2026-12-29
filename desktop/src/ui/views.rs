use crate::backend::models::{Platform, Track, TrackSource};
use crate::icons;
use crate::images::{hero_url, thumb_url};
use crate::ui::app::{CosmosApp, InsightsTab, Route};
use crate::ui::theme::{
    btn_danger_style, btn_primary_style, c, format_plays, format_time, BG_PILL, BG_SURFACE,
    BG_SURFACE_HOVER, DANGER, HEART, RADIUS_LG, RADIUS_MD, SUCCESS, SURFACE_2, SURFACE_3,
    SURFACE_ACTIVE, TEXT_DARK, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, TYPE_CAPTION, TYPE_SUB,
    WHITE,
};
use chrono::{Datelike, Local, TimeZone};
use gpui::{
    canvas, div, fill, img, linear_color_stop, linear_gradient, point, prelude::*, px, size,
    Bounds, Context, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit,
    SharedString,
};

pub const EQ_FREQS: [&str; 10] = ["32", "64", "125", "250", "500", "1K", "2K", "4K", "8K", "16K"];

pub const EQ_MIN_DB: f32 = -24.0;
pub const EQ_MAX_DB: f32 = 12.0;
pub const EQ_SPAN_DB: f32 = EQ_MAX_DB - EQ_MIN_DB;

pub const EQ_PRESETS: [(&str, [f32; 10]); 8] = [
    ("Flat", [0.0; 10]),
    ("Underground Rap", [4.5, 4.0, 2.0, 0.0, -1.0, 0.5, 1.5, 2.0, 1.5, 1.0]),
    ("Bass Boost", [6.0, 5.5, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Vocal", [-2.0, -1.0, 0.5, 2.5, 4.0, 4.0, 2.5, 1.0, 0.0, -1.0]),
    ("Club", [4.0, 3.0, 1.5, 0.0, 0.5, 1.5, 2.5, 3.0, 2.0, 1.0]),
    ("Warm Vinyl", [2.5, 2.0, 1.5, 1.0, 0.5, -0.5, -1.0, -2.0, -2.5, -3.0]),
    ("Под водой", [2.0, 1.5, 0.0, -4.0, -18.0, -24.0, -24.0, -24.0, -24.0, -24.0]),
    ("Радио", [-24.0, -24.0, -24.0, -18.0, 0.0, 4.0, 4.0, -8.0, -20.0, -24.0]),
];

fn format_dl_date(ts_sec: i64) -> String {
    if ts_sec <= 0 {
        return String::new();
    }
    let Some(dt) = Local.timestamp_opt(ts_sec, 0).single() else {
        return String::new();
    };
    let now = Local::now();
    if dt.year() == now.year() && dt.ordinal() == now.ordinal() {
        return "Сегодня".to_string();
    }
    if dt.year() == now.year() && dt.ordinal() + 1 == now.ordinal() {
        return "Вчера".to_string();
    }
    let month = match dt.month() {
        1 => "янв.",
        2 => "фев.",
        3 => "мар.",
        4 => "апр.",
        5 => "мая",
        6 => "июн.",
        7 => "июл.",
        8 => "авг.",
        9 => "сен.",
        10 => "окт.",
        11 => "ноя.",
        _ => "дек.",
    };
    format!("{} {}", dt.day(), month)
}

/// Clean vector circular download progress ring matching Tauri `DownloadButton.tsx` 1:1.
pub fn render_dl_ring(progress: f32, diameter: f32) -> impl IntoElement {
    let pct = progress.clamp(0.06, 1.0);
    gpui::canvas(
        |b, _, _| b,
        move |bounds, _, window, _| {
            let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
            let stroke_w = 1.9f32;
            let r = (diameter * 0.5 - stroke_w * 0.5 - 0.5).max(3.0);

            // Faint full background circle: rgba(255,255,255,0.20)
            let mut bg_pb = gpui::PathBuilder::stroke(px(stroke_w));
            let total_segs = 32usize;
            for i in 0..=total_segs {
                let a = (i as f32 / total_segs as f32) * std::f32::consts::TAU;
                let pt = gpui::point(px(cx + a.cos() * r), px(cy + a.sin() * r));
                if i == 0 {
                    bg_pb.move_to(pt);
                } else {
                    bg_pb.line_to(pt);
                }
            }
            if let Ok(path) = bg_pb.build() {
                window.paint_path(path, c(0xffffff33));
            }

            // Crisp pure white foreground progress arc sweeping clockwise from 12 o'clock (-90°)
            let arc_segs = ((total_segs as f32 * pct).ceil() as usize).max(2);
            let mut fg_pb = gpui::PathBuilder::stroke(px(stroke_w));
            for i in 0..=arc_segs {
                let t = i as f32 / arc_segs as f32;
                let a = -std::f32::consts::FRAC_PI_2 + t * pct * std::f32::consts::TAU;
                let pt = gpui::point(px(cx + a.cos() * r), px(cy + a.sin() * r));
                if i == 0 {
                    fg_pb.move_to(pt);
                } else {
                    fg_pb.line_to(pt);
                }
            }
            if let Ok(path) = fg_pb.build() {
                window.paint_path(path, c(0xffffffff));
            }
        },
    )
    .size(px(diameter))
}

/// Compact Tauri-matched track row (py 5.5px, 38px rounded cover, headphones plays, heart, +, download, duration)
pub fn render_track_row(
    app: &CosmosApp,
    track: &Track,
    idx: usize,
    queue: std::sync::Arc<Vec<Track>>,
    is_wave: bool,
    prefix: &'static str,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    render_track_row_ext(app, track, idx, queue, is_wave, prefix, None, cx)
}

pub fn render_track_row_ext(
    app: &CosmosApp,
    track: &Track,
    idx: usize,
    queue: std::sync::Arc<Vec<Track>>,
    is_wave: bool,
    prefix: &'static str,
    remove_from_pl_id: Option<String>,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let active = app
        .current_track
        .as_ref()
        .map(|ct| ct.id == track.id)
        .unwrap_or(false);
    let liked = app.is_liked(&track.id);
    let is_offline = app.local_path_for_track(&track.id).is_some() || track.is_local;
    let dl_prog = app.download_progress.get(&track.id).copied();
    let cover_path = app.cover_path_for_track(track);

    let t_play = track.clone();
    let t_like = track.clone();
    let t_add = track.clone();
    let t_dl = track.clone();
    let tid_rm = track.id.clone();
    let artist_id_nav = track.artist_id.clone();
    let q_clone = queue;

    div()
        .id(SharedString::from(format!("{}-{}-{}", prefix, idx, track.id)))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.))
        .px(px(10.))
        .py(px(5.5))
        .rounded(px(9.))
        .bg(if active { c(0xffffff1a) } else { c(0x00000000) })
        .hover(|s| s.bg(if active { c(0xffffff1e) } else { c(0xffffff12) }))
        .cursor_pointer()
        .w_full()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.play_from_queue_at(t_play.clone(), (*q_clone).clone(), Some(idx), is_wave, cx);
        }))
        .child(
            div()
                .w(px(22.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.))
                .text_color(if active { c(WHITE) } else { c(TEXT_MUTED) })
                .child(if active {
                    icons::icon(
                        if app.audio.snapshot().is_playing {
                            icons::PAUSE
                        } else {
                            icons::PLAY
                        },
                        11.0,
                        c(WHITE),
                    )
                    .into_any_element()
                } else {
                    (idx + 1).to_string().into_any_element()
                }),
        )
        .child(
            div()
                .size(px(38.))
                .flex_shrink_0()
                .rounded(px(7.))
                .overflow_hidden()
                .bg(c(BG_SURFACE))
                .child(if let Some(p) = cover_path {
                    img(p)
                        .w_full()
                        .h_full()
                        .rounded(px(7.))
                        .object_fit(ObjectFit::Cover)
                        .into_any_element()
                } else {
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.))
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
                .overflow_hidden()
                .gap(px(1.))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(5.))
                        .overflow_hidden()
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if active { c(WHITE) } else { c(TEXT_PRIMARY) })
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(track.title.clone()),
                        )
                        .when(is_offline, |el| {
                            el.child(icons::icon(icons::CHECK_CIRCLE, 12.0, c(SUCCESS)))
                        }),
                )
                .child(
                    // Wrap in flex_row so the artist link shrink-wraps strictly to the text glyphs
                    // instead of stretching across the entire empty row below the track title!
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .overflow_hidden()
                        .child(
                            div()
                                .id(SharedString::from(format!("{}-art-{}-{}", prefix, idx, track.id)))
                                .max_w_full()
                                .text_size(px(11.5))
                                .text_color(c(TEXT_SECONDARY))
                                .hover(|s| s.text_color(c(WHITE)))
                                .cursor_pointer()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .when_some(artist_id_nav, |el, aid| {
                                    el.on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.navigate(Route::Artist(aid.clone()), cx);
                                    }))
                                })
                                .child(track.artist.clone()),
                        ),
                ),
        )
        .when_some(track.playback_count, |el, pc| {
            el.child(
                div()
                    .min_w(px(62.))
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(px(5.))
                    .text_size(px(12.))
                    .text_color(c(TEXT_MUTED))
                    .child(icons::icon(icons::HEADPHONES, 12.0, c(TEXT_MUTED)))
                    .child(format_plays(pc)),
            )
        })
        .child(
            div()
                .id(SharedString::from(format!("{}-like-{}-{}", prefix, idx, track.id)))
                .size(px(26.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .justify_center()
                .hover(|s| s.bg(c(BG_PILL)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_like(t_like.clone(), cx);
                }))
                .child(icons::icon(
                    if liked { icons::HEART_FILLED } else { icons::HEART },
                    14.0,
                    if liked { c(HEART) } else { c(TEXT_MUTED) },
                )),
        )
        .child(
            div()
                .id(SharedString::from(format!("{}-addpl-{}-{}", prefix, idx, track.id)))
                .size(px(26.))
                .flex_shrink_0()
                .rounded(px(7.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(c(BG_PILL)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_playlist_picker(t_add.clone(), cx);
                }))
                .child(icons::icon(icons::PLUS, 13.0, c(TEXT_MUTED))),
        )
        .when_some(remove_from_pl_id, |el, pid_rm| {
            let tid_rm = tid_rm.clone();
            el.child(
                div()
                    .id(SharedString::from(format!("{}-rmpl-{}-{}", prefix, idx, track.id)))
                    .size(px(26.))
                    .flex_shrink_0()
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(c(0xff5b7726)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.remove_track_from_playlist(pid_rm.clone(), tid_rm.clone(), cx);
                    }))
                    .child(icons::icon(icons::TRASH, 12.5, c(TEXT_MUTED))),
            )
        })
        .when(!is_offline, |el| {
            el.child(if let Some(p) = dl_prog {
                div()
                    .size(px(26.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(render_dl_ring(p, 16.0))
                    .into_any_element()
            } else {
                div()
                    .id(SharedString::from(format!("{}-dl-{}-{}", prefix, idx, track.id)))
                    .size(px(26.))
                    .flex_shrink_0()
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(c(BG_PILL)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.download_track(t_dl.clone(), cx);
                    }))
                    .child(icons::icon(icons::DOWNLOAD, 13.0, c(TEXT_MUTED)))
                    .into_any_element()
            })
        })
        .child(
            div()
                .w(px(38.))
                .flex_shrink_0()
                .text_size(px(12.))
                .text_color(c(TEXT_MUTED))
                .flex()
                .justify_end()
                .child(if track.duration_sec > 0 {
                    format_time(track.duration_sec as f64)
                } else {
                    "MP3".to_string()
                }),
        )
}

fn soft_pill(
    id: &'static str,
    svg: &'static [u8],
    label: &'static str,
    on_click: impl Fn(&mut CosmosApp, &mut Context<CosmosApp>) + 'static,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    crate::ui::theme::btn_secondary_style(div().id(id))
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
        .child(icons::icon(svg, 13.0, c(TEXT_SECONDARY)))
        .child(label)
}

fn download_all_pill(
    id: &'static str,
    app: &CosmosApp,
    list_arc: std::sync::Arc<Vec<Track>>,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let (active_dl_count, avg_prog) = if app.download_progress.is_empty() {
        (0usize, 0.0f32)
    } else {
        let mut count = 0usize;
        let mut sum = 0.0f32;
        for t in list_arc.iter() {
            if let Some(&p) = app.download_progress.get(&t.id) {
                count += 1;
                sum += p;
            }
        }
        (count, if count > 0 { sum / count as f32 } else { 0.0 })
    };
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.))
        .px(px(13.))
        .py(px(7.))
        .rounded_full()
        .bg(c(BG_PILL))
        .hover(|s| s.bg(c(0xffffff24)))
        .cursor_pointer()
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(WHITE))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.download_all_tracks(list_arc.to_vec(), cx);
        }))
        .child(if active_dl_count > 0 {
            render_dl_ring(avg_prog, 15.0).into_any_element()
        } else {
            icons::icon(icons::DOWNLOAD, 13.0, c(WHITE)).into_any_element()
        })
        .child(if active_dl_count > 0 {
            format!("Скачивание ({})", active_dl_count)
        } else {
            "Скачать все".to_string()
        })
}

fn header_block(
    title: impl Into<SharedString>,
    subtitle: Option<String>,
    cover_path: Option<std::path::PathBuf>,
    tracks_for_play: Option<std::sync::Arc<Vec<Track>>>,
    round_cover: bool,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let play_btn = tracks_for_play.filter(|t| !t.is_empty()).map(|list| {
        crate::ui::theme::btn_primary_style(div().id("btn-header-play"))
            .px(px(20.))
            .py(px(8.))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(first) = list.first().cloned() {
                    this.play_from_queue(first, (*list).clone(), false, cx);
                }
            }))
            .child(icons::icon(icons::PLAY, 13.0, c(TEXT_DARK)))
            .child("Слушать")
    });

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(20.))
        .w_full()
        .pt(px(4.))
        .when_some(cover_path, |el, p| {
            let radius = if round_cover { px(68.) } else { px(14.) };
            let mut img_wrap = div()
                .size(px(136.))
                .overflow_hidden()
                .flex_shrink_0()
                .bg(c(BG_SURFACE));
            img_wrap = if round_cover {
                img_wrap.rounded_full()
            } else {
                img_wrap.rounded(px(14.))
            };
            el.child(
                img_wrap.child(
                    img(p)
                        .w_full()
                        .h_full()
                        .rounded(radius)
                        .object_fit(ObjectFit::Cover),
                ),
            )
        })
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(
                    div()
                        .text_size(px(crate::ui::theme::TYPE_PAGE))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(c(WHITE))
                        .child(title.into()),
                )
                .when_some(subtitle, |el, sub| {
                    el.child(
                        div()
                            .text_size(px(12.5))
                            .text_color(c(TEXT_SECONDARY))
                            .child(sub),
                    )
                })
                .when_some(play_btn, |el, b| {
                    el.child(div().pt(px(5.)).flex().flex_row().child(b))
                }),
        )
}

fn render_virtual_track_list(
    id: &'static str,
    tracks: std::sync::Arc<Vec<Track>>,
    prefix: &'static str,
    remove_from_pl_id: Option<String>,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let count = tracks.len();
    gpui::uniform_list(
        id,
        count,
        cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
            let mut out = Vec::with_capacity(range.len());
            for i in range {
                if let Some(t) = tracks.get(i) {
                    out.push(
                        div()
                            .w_full()
                            .pb(px(1.))
                            .child(render_track_row_ext(
                                this,
                                t,
                                i,
                                std::sync::Arc::clone(&tracks),
                                false,
                                prefix,
                                remove_from_pl_id.clone(),
                                cx,
                            ))
                            .into_any_element(),
                    );
                }
            }
            out
        }),
    )
    .flex_1()
    .w_full()
    .min_h_0()
    .pb(px(24.))
}

pub fn render_likes(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let visible = if app.likes_view_snapshot.is_empty() && !app.likes.is_empty() {
        &app.likes
    } else {
        &app.likes_view_snapshot
    };
    let list_arc = app.tracks_arc("likes", visible);
    let list_play = std::sync::Arc::clone(&list_arc);
    let rows = render_virtual_track_list("vlist-likes", std::sync::Arc::clone(&list_arc), "likes", None, cx);

    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .w_full()
        .pt(px(2.))
        .pb(px(8.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .text_size(px(crate::ui::theme::TYPE_PAGE))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(c(WHITE))
                        .child("Любимые"),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(c(TEXT_MUTED))
                        .child(format!("{} треков", app.likes.len())),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(7.))
                .when(!list_play.is_empty(), |el| {
                    el.child(
                        crate::ui::theme::btn_primary_style(div().id("likes-play-all"))
                            .px(px(18.))
                            .py(px(7.5))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(first) = list_play.first().cloned() {
                                    this.play_from_queue(first, (*list_play).clone(), false, cx);
                                }
                            }))
                            .child(icons::icon(icons::PLAY, 12.0, c(TEXT_DARK)))
                            .child("Слушать"),
                    )
                })
                .child(download_all_pill(
                    "likes-dl-all",
                    app,
                    std::sync::Arc::clone(&list_arc),
                    cx,
                ))
                .child(soft_pill(
                    "likes-export",
                    icons::UPLOAD,
                    "Экспорт",
                    |this, cx| this.open_export_likes(cx),
                    cx,
                ))
                .child(soft_pill(
                    "likes-import",
                    icons::IMPORT_IN,
                    "Импорт",
                    |this, cx| this.open_import_modal(true, cx),
                    cx,
                ))
                .child(soft_pill(
                    "likes-insights",
                    icons::BAR_CHART,
                    "Анализ",
                    |this, cx| this.navigate(Route::Insights, cx),
                    cx,
                )),
        );

    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .w_full()
        .h_full()
        .min_h_0()
        .child(header.flex_shrink_0())
        .child(rows)
}

pub fn render_history(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let list_arc = app.tracks_arc("history", &app.history);
    let rows = render_virtual_track_list("vlist-hist", std::sync::Arc::clone(&list_arc), "hist", None, cx);

    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .w_full()
        .h_full()
        .min_h_0()
        .child(div().flex_shrink_0().child(header_block("История", None, None, Some(std::sync::Arc::clone(&list_arc)), false, cx)))
        .child(rows)
}

/// Exact «Скачанные» view matching the uploaded screenshot 1-в-1!
pub fn render_downloads(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let mut sorted = app.downloads.clone();
    sorted.sort_by(|a, b| {
        if app.dl_sort_newest {
            b.downloaded_at.cmp(&a.downloaded_at)
        } else {
            a.downloaded_at.cmp(&b.downloaded_at)
        }
    });

    let tracks: Vec<Track> = sorted
        .iter()
        .map(|d| Track {
            id: d.track_id.clone(),
            title: d.title.clone(),
            artist: d.artist.clone(),
            artist_id: None,
            album: if d.album.is_empty() {
                None
            } else {
                Some(d.album.clone())
            },
            cover_url: d.cover_path.clone(),
            duration_sec: d.duration_sec,
            playback_count: None,
            likes_count: None,
            genre: None,
            created_at: None,
            active_source: TrackSource {
                platform: Platform::from_str(&d.platform),
                id: d
                    .track_id
                    .strip_prefix("sc_")
                    .unwrap_or(&d.track_id)
                    .to_string(),
                url: d.file_path.clone(),
                stream_url: None,
                duration_sec: Some(d.duration_sec),
                bitrate_label: Some(d.quality.clone()),
            },
            sources: vec![],
            explicit: false,
            is_local: true,
            local_path: Some(d.file_path.clone()),
        })
        .collect();

    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .pt(px(2.))
        .pb(px(10.))
        .child(
            div()
                .text_size(px(crate::ui::theme::TYPE_PAGE))
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_color(c(WHITE))
                .child("Скачанные"),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .id("dl-sort-toggle")
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.))
                        .px(px(14.))
                        .py(px(6.5))
                        .rounded_full()
                        .bg(c(WHITE))
                        .hover(|s| s.bg(c(0xffffffff)))
                        .cursor_pointer()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(TEXT_DARK))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.dl_sort_newest = !this.dl_sort_newest;
                            cx.notify();
                        }))
                        .child(icons::icon(icons::SORT_DESC, 13.0, c(TEXT_DARK)))
                        .child(if app.dl_sort_newest {
                            "Сначала новые"
                        } else {
                            "Сначала старые"
                        }),
                )
                .child(soft_pill(
                    "dl-open-folder",
                    icons::FOLDER_OPEN,
                    "Папка",
                    |this, _| {
                        let _ = std::process::Command::new(r"C:\Windows\explorer.exe")
                            .arg(this.state.current_downloads_dir())
                            .spawn();
                    },
                    cx,
                )),
        );

    let mut rows = div().flex().flex_col().gap(px(1.)).w_full();
    for (i, (rec, t)) in sorted.iter().zip(tracks.iter()).enumerate() {
        let active = app
            .current_track
            .as_ref()
            .map(|ct| ct.id == t.id)
            .unwrap_or(false);
        let cov = t
            .cover_url
            .as_deref()
            .and_then(|u| app.images.path_if_cached(u));
        let t_play = t.clone();
        let q = tracks.clone();
        let date_str = format_dl_date(rec.downloaded_at);

        rows = rows.child(
            div()
                .id(SharedString::from(format!("dl-{}-{}", i, rec.id)))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.))
                .px(px(10.))
                .py(px(5.5))
                .rounded(px(9.))
                .bg(if active { c(0xffffff1a) } else { c(0x00000000) })
                .hover(|s| s.bg(if active { c(0xffffff1e) } else { c(0xffffff12) }))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.play_from_queue_at(t_play.clone(), q.clone(), Some(i), false, cx);
                }))
                .child(
                    div()
                        .w(px(22.))
                        .flex_shrink_0()
                        .flex()
                        .justify_center()
                        .text_size(px(12.))
                        .text_color(c(TEXT_MUTED))
                        .child((i + 1).to_string()),
                )
                .child(
                    div()
                        .size(px(38.))
                        .flex_shrink_0()
                        .rounded(px(7.))
                        .overflow_hidden()
                        .bg(c(BG_SURFACE))
                        .child(if let Some(p) = cov {
                            img(p)
                                .w_full()
                                .h_full()
                                .rounded(px(7.))
                                .object_fit(ObjectFit::Cover)
                                .into_any_element()
                        } else {
                            div()
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(12.))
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
                        .overflow_hidden()
                        .gap(px(1.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if active { c(WHITE) } else { c(TEXT_PRIMARY) })
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(rec.title.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(c(TEXT_SECONDARY))
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(rec.artist.clone()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(c(TEXT_MUTED))
                        .flex_shrink_0()
                        .child(date_str),
                )
                .child(
                    div()
                        .w(px(42.))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .text_size(px(12.))
                        .text_color(c(TEXT_MUTED))
                        .child(if rec.duration_sec > 0 {
                            format_time(rec.duration_sec as f64)
                        } else {
                            "MP3".to_string()
                        }),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .w_full()
        .child(header)
        .child(rows)
}

pub fn render_library(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let mut grid = div().grid().grid_cols(4).gap(px(14.)).w_full();

    grid = grid.child(
        div()
            .id("lib-likes")
            .p(px(18.))
            .rounded(px(16.))
            .bg(c(BG_SURFACE))
            .hover(|s| s.bg(c(BG_SURFACE_HOVER)))
            .cursor_pointer()
            .flex()
            .flex_col()
            .gap(px(6.))
            .on_click(cx.listener(|this, _, _, cx| this.navigate(Route::Likes, cx)))
            .child(icons::icon(icons::HEART_FILLED, 20.0, c(HEART)))
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(c(TEXT_PRIMARY))
                    .child("Любимые"),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(c(TEXT_SECONDARY))
                    .child(format!("{} треков", app.likes.len())),
            ),
    );

    for pl in app.playlists.iter() {
        let pid = pl.id.clone();
        grid = grid.child(
            div()
                .id(SharedString::from(format!("lib-pl-{}", pl.id)))
                .p(px(18.))
                .rounded(px(16.))
                .bg(c(BG_SURFACE))
                .hover(|s| s.bg(c(BG_SURFACE_HOVER)))
                .cursor_pointer()
                .flex()
                .flex_col()
                .gap(px(6.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.navigate(Route::Playlist(pid.clone()), cx);
                }))
                .child(icons::icon(icons::DISC, 20.0, c(TEXT_SECONDARY)))
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(c(TEXT_PRIMARY))
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(pl.name.clone()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(c(TEXT_SECONDARY))
                        .child(format!("{} треков", pl.track_count)),
                ),
        );
    }

    let lib_header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .w_full()
        .child(
            div()
                .text_size(px(28.))
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_color(c(WHITE))
                .child("Медиатека"),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .child(soft_pill(
                    "lib-export",
                    icons::UPLOAD,
                    "Экспорт",
                    |this, cx| this.open_export_library(cx),
                    cx,
                ))
                .child(soft_pill(
                    "lib-import",
                    icons::IMPORT_IN,
                    "Импорт",
                    |this, cx| this.open_import_modal(false, cx),
                    cx,
                )),
        );

    div()
        .flex()
        .flex_col()
        .gap(px(18.))
        .w_full()
        .child(lib_header)
        .child(grid)
}

/// Exact «Эквалайзер» view matching the uploaded screenshot 1-в-1!
pub fn render_equalizer(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .pt(px(2.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(28.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(c(WHITE))
                        .child("Эквалайзер"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .size(px(6.))
                                .rounded_full()
                                .bg(if app.eq_enabled {
                                    c(SUCCESS)
                                } else {
                                    c(TEXT_MUTED)
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(TYPE_CAPTION))
                                .text_color(c(TEXT_MUTED))
                                .child("10-band RBJ Biquad DSP · −24…+12 dB · preamp + limiter"),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .id("eq-toggle")
                        .px(px(15.))
                        .py(px(6.5))
                        .rounded_full()
                        .cursor_pointer()
                        .bg(if app.eq_enabled { c(WHITE) } else { c(SURFACE_3) })
                        .hover(|s| s.opacity(0.90))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if app.eq_enabled {
                            c(TEXT_DARK)
                        } else {
                            c(TEXT_PRIMARY)
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_eq_enabled(cx);
                        }))
                        .child(if app.eq_enabled { "Включён" } else { "Выключен" }),
                )
                .child(soft_pill(
                    "eq-reset",
                    icons::ROTATE_CCW,
                    "Сброс",
                    |this, cx| this.select_eq_preset("Flat", [0.0; 10], cx),
                    cx,
                )),
        );

    // Spectrum banner: native 180 Hz D3D11 HLSL shader + REAL 48-band 1024-pt FFT bars!
    let fft_bars = app.audio_metrics.bars;
    let playing = app.audio.snapshot().is_playing;
    let spec_canvas = gpui::canvas(
        |bounds, _, _| bounds,
        move |bounds, _, window, _| {
            let count = 48usize;
            let gap = 4.0f32;
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w < 10.0 || h < 10.0 {
                return;
            }
            let bw = ((w - gap * (count - 1) as f32) / count as f32).max(2.0);
            for i in 0..count {
                let amp = if playing {
                    fft_bars[i].clamp(0.0, 1.0)
                } else {
                    fft_bars[i].clamp(0.0, 1.0) * 0.6
                };
                let bh = 4.0 + amp * (h - 22.0);
                let x = ox + i as f32 * (bw + gap);
                let y = oy + h - bh;
                window.paint_quad(
                    gpui::fill(
                        gpui::Bounds::new(gpui::point(px(x), px(y)), gpui::size(px(bw), px(bh))),
                        c(0xffffffdc),
                    )
                    .corner_radii(px(2.)),
                );
            }
        },
    )
    .size_full();

    let spectrum_panel = div()
        .relative()
        .w_full()
        .h(px(144.))
        .rounded(px(RADIUS_LG))
        .overflow_hidden()
        .bg(crate::vibe::vibe_eq_bg())
        .child(
            div()
                .relative()
                .size_full()
                .px(px(16.))
                .pb(px(14.))
                .child(spec_canvas),
        );

    // 6 Preset pills
    let mut preset_row = div().flex().flex_row().flex_wrap().gap(px(6.));
    for (name, bands) in EQ_PRESETS {
        let active = app.eq_preset == name;
        preset_row = preset_row.child(
            div()
                .id(SharedString::from(format!("eq-pr-{}", name)))
                .px(px(13.))
                .py(px(6.))
                .rounded_full()
                .cursor_pointer()
                .bg(if active { c(WHITE) } else { c(0xffffff14) })
                .hover(|s| s.bg(if active { c(WHITE) } else { c(0xffffff24) }))
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if active { c(TEXT_DARK) } else { c(TEXT_SECONDARY) })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_eq_preset(name, bands, cx);
                }))
                .child(name),
        );
    }

    // 10-band vertical matte DSP console — click or drag directly along each fader (-24..+12 dB)
    let mut console = div()
        .grid()
        .grid_cols(10)
        .gap(px(8.))
        .p(px(20.))
        .rounded(px(RADIUS_LG))
        .bg(c(SURFACE_2))
        .w_full();

    for i in 0..10 {
        let val = app.eq_bands[i].clamp(EQ_MIN_DB, EQ_MAX_DB);
        let pct = ((val - EQ_MIN_DB) / EQ_SPAN_DB).clamp(0.0, 1.0);
        let label = if val > 0.05 {
            format!("+{:.1}", val)
        } else {
            format!("{:.1}", val)
        };
        let track_h = 180.0f32;
        let eq_on = app.eq_enabled;
        let b_store = app.eq_band_bounds[i].clone();
        let b_down = app.eq_band_bounds[i].clone();
        let b_move = app.eq_band_bounds[i].clone();

        console = console.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(if eq_on && val.abs() > 0.05 {
                            c(WHITE)
                        } else {
                            c(TEXT_SECONDARY)
                        })
                        .child(label),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("eq-band-{}", i)))
                        .w(px(32.))
                        .h(px(track_h))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                let b = b_down.get();
                                let h: f32 = b.size.height.into();
                                if h > 4.0 {
                                    let pad = 10.0f32;
                                    let rel = ((f32::from(ev.position.y)
                                        - (f32::from(b.origin.y) + pad))
                                        / (h - pad * 2.0).max(1.0))
                                    .clamp(0.0, 1.0);
                                    let db = (1.0 - rel) * EQ_SPAN_DB + EQ_MIN_DB;
                                    this.set_eq_band(i, db, cx);
                                }
                            }),
                        )
                        .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                            if ev.pressed_button != Some(MouseButton::Left) {
                                return;
                            }
                            let b = b_move.get();
                            let h: f32 = b.size.height.into();
                            if h > 4.0 {
                                let pad = 10.0f32;
                                let rel = ((f32::from(ev.position.y)
                                    - (f32::from(b.origin.y) + pad))
                                    / (h - pad * 2.0).max(1.0))
                                .clamp(0.0, 1.0);
                                let db = (1.0 - rel) * EQ_SPAN_DB + EQ_MIN_DB;
                                this.set_eq_band_live(i, db, cx);
                            }
                        }))
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(|this, _, _, _| {
                                this.commit_eq_settings();
                            }),
                        )
                        .child(
                            canvas(
                                move |bounds, _, _| {
                                    b_store.set(bounds);
                                    bounds
                                },
                                move |bounds, _, window, _| {
                                    let ox: f32 = bounds.origin.x.into();
                                    let oy: f32 = bounds.origin.y.into();
                                    let w: f32 = bounds.size.width.into();
                                    let h: f32 = bounds.size.height.into();
                                    let cx_pos = ox + w * 0.5;
                                    let pad = 10.0f32;
                                    let usable = (h - pad * 2.0).max(1.0);
                                    let rail_w = 4.0f32;

                                    // Background rail
                                    window.paint_quad(
                                        fill(
                                            Bounds::new(
                                                point(px(cx_pos - rail_w * 0.5), px(oy + pad)),
                                                size(px(rail_w), px(usable)),
                                            ),
                                            c(0x00000066),
                                        )
                                        .corner_radii(px(2.)),
                                    );

                                    // Subtle 0 dB notch (at 2/3 height for -24..+12 dB range)
                                    let zero_pct = (0.0 - EQ_MIN_DB) / EQ_SPAN_DB;
                                    let zero_y = oy + pad + (1.0 - zero_pct) * usable;
                                    window.paint_quad(fill(
                                        Bounds::new(
                                            point(px(cx_pos - 7.0), px(zero_y - 0.5)),
                                            size(px(14.0), px(1.0)),
                                        ),
                                        c(0xffffff22),
                                    ));

                                    // Active fill anchored at 0 dB center
                                    let thumb_y = oy + pad + (1.0 - pct) * usable;
                                    let fill_top = thumb_y.min(zero_y);
                                    let fill_h = (thumb_y - zero_y).abs();
                                    if fill_h > 0.5 {
                                        window.paint_quad(
                                            fill(
                                                Bounds::new(
                                                    point(px(cx_pos - rail_w * 0.5), px(fill_top)),
                                                    size(px(rail_w), px(fill_h)),
                                                ),
                                                if eq_on { c(WHITE) } else { c(0xffffff55) },
                                            )
                                            .corner_radii(px(2.)),
                                        );
                                    }

                                    // Clean matte flat thumb
                                    let tw = 16.0f32;
                                    let th = 16.0f32;
                                    window.paint_quad(
                                        fill(
                                            Bounds::new(
                                                point(px(cx_pos - tw * 0.5), px(thumb_y - th * 0.5)),
                                                size(px(tw), px(th)),
                                            ),
                                            if eq_on { c(WHITE) } else { c(0xffffffaa) },
                                        )
                                        .corner_radii(px(th * 0.5)),
                                    );
                                },
                            )
                            .size_full(),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(TEXT_MUTED))
                        .child(EQ_FREQS[i]),
                ),
        );
    }

    // Quality cards (128 / 192 kbps)
    let qualities = [
        ("128", "128 kbps", "SoundCloud стандарт"),
        ("192", "192 kbps", "Макс. MP3 экспорт"),
    ];
    let mut q_grid = div().grid().grid_cols(2).gap(px(10.)).w_full();
    for (id, title, sub) in qualities {
        let active = app.mp3_quality == id;
        q_grid = q_grid.child(
            div()
                .id(SharedString::from(format!("eq-q-{}", id)))
                .p(px(14.))
                .rounded(px(14.))
                .cursor_pointer()
                .bg(if active { c(WHITE) } else { c(0xffffff0b) })
                .hover(|s| s.bg(if active { c(WHITE) } else { c(0xffffff16) }))
                .flex()
                .flex_col()
                .gap(px(2.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_mp3_quality(id, cx);
                }))
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if active { c(TEXT_DARK) } else { c(TEXT_PRIMARY) })
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(if active {
                            c(0x0b0d11a6)
                        } else {
                            c(TEXT_MUTED)
                        })
                        .child(sub),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .w_full()
        .child(header)
        .child(spectrum_panel)
        .child(preset_row)
        .child(console)
        .child(
            div()
                .pt(px(4.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(c(TEXT_PRIMARY))
                        .child("Качество MP3"),
                )
                .child(q_grid),
        )
}

pub fn render_playlist(
    app: &CosmosApp,
    playlist_id: &str,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let Some(pl) = app.playlists.iter().find(|p| p.id == playlist_id) else {
        return div()
            .text_size(px(13.))
            .text_color(c(TEXT_MUTED))
            .child("Плейлист не найден")
            .into_any_element();
    };
    let list_arc = app.tracks_arc(&format!("pl:{}", pl.id), &pl.tracks);
    let armed_delete = app.confirm_delete_playlist.as_deref() == Some(pl.id.as_str());
    let pl_id_export = pl.id.clone();
    let pl_id_delete = pl.id.clone();
    let list_len = list_arc.len();
    let rows = render_virtual_track_list(
        "vlist-pl",
        std::sync::Arc::clone(&list_arc),
        "pl",
        Some(pl.id.clone()),
        cx,
    );
    let body = if list_len == 0 {
        div()
            .w_full()
            .p(px(28.))
            .rounded(px(RADIUS_LG))
            .bg(c(SURFACE_2))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(TEXT_PRIMARY))
                    .child("Плейлист пуст"),
            )
            .child(
                div()
                    .text_size(px(TYPE_SUB))
                    .text_color(c(TEXT_MUTED))
                    .child("Нажми + у любого трека или в плеере, чтобы добавить его сюда"),
            )
            .into_any_element()
    } else {
        rows.into_any_element()
    };

    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .w_full()
        .h_full()
        .min_h_0()
        .child(
            div()
                .flex()
                .flex_row()
                .items_end()
                .justify_between()
                .gap(px(16.))
                .w_full()
                .flex_shrink_0()
                .child(header_block(
                    pl.name.clone(),
                    Some(format!("{} треков", list_len)),
                    None,
                    Some(std::sync::Arc::clone(&list_arc)),
                    false,
                    cx,
                ))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.))
                        .flex_shrink_0()
                        .when(!list_arc.is_empty(), |el| {
                            el.child(download_all_pill(
                                "pl-dl-all",
                                app,
                                std::sync::Arc::clone(&list_arc),
                                cx,
                            ))
                        })
                        .child(soft_pill(
                            "pl-export",
                            icons::UPLOAD,
                            "Экспорт",
                            move |this, cx| this.open_export_playlist(&pl_id_export, cx),
                            cx,
                        ))
                        .child(
                            btn_danger_style(div().id("pl-delete"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.arm_or_confirm_delete_playlist(pl_id_delete.clone(), cx);
                                }))
                                .child(icons::icon(icons::TRASH, 12.5, c(DANGER)))
                                .child(if armed_delete {
                                    "Точно удалить?"
                                } else {
                                    "Удалить"
                                }),
                        ),
                ),
        )
        .child(body)
        .into_any_element()
}

pub fn render_playlist_picker_modal(
    app: &CosmosApp,
    track: &Track,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let mut list_el = div()
        .id("pl-picker-scroll")
        .flex()
        .flex_col()
        .gap(px(6.))
        .w_full()
        .max_h(px(260.))
        .overflow_y_scroll();

    if app.playlists.is_empty() {
        list_el = list_el.child(
            div()
                .w_full()
                .py(px(18.))
                .rounded(px(RADIUS_MD))
                .bg(c(SURFACE_2))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(TYPE_SUB))
                .text_color(c(TEXT_MUTED))
                .child("Пока нет плейлистов — создай первый выше"),
        );
    } else {
        for (i, pl) in app.playlists.iter().enumerate() {
            let pid = pl.id.clone();
            let t_clone = track.clone();
            let in_pl = pl.tracks.iter().any(|t| t.id == track.id);
            let count = pl.tracks.len();
            list_el = list_el.child(
                div()
                    .id(SharedString::from(format!("pick-pl-{}", i)))
                    .w_full()
                    .px(px(12.))
                    .py(px(9.))
                    .rounded(px(RADIUS_MD))
                    .bg(if in_pl { c(SURFACE_ACTIVE) } else { c(SURFACE_2) })
                    .hover(|s| s.bg(c(SURFACE_ACTIVE)))
                    .cursor_pointer()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_track_in_playlist(pid.clone(), t_clone.clone(), cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .overflow_hidden()
                            .gap(px(1.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(c(TEXT_PRIMARY))
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(pl.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(TYPE_CAPTION))
                                    .text_color(c(TEXT_MUTED))
                                    .child(format!("{} треков", count)),
                            ),
                    )
                    .child(if in_pl {
                        div()
                            .flex_shrink_0()
                            .px(px(10.))
                            .py(px(4.))
                            .rounded_full()
                            .bg(c(SURFACE_3))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.))
                            .text_size(px(TYPE_CAPTION))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(SUCCESS))
                            .child(icons::icon(icons::CHECK_CIRCLE, 12.0, c(SUCCESS)))
                            .child("В списке")
                            .into_any_element()
                    } else {
                        div()
                            .flex_shrink_0()
                            .px(px(10.))
                            .py(px(4.))
                            .rounded_full()
                            .bg(c(SURFACE_3))
                            .text_size(px(TYPE_CAPTION))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(TEXT_SECONDARY))
                            .child("Добавить")
                            .into_any_element()
                    }),
            );
        }
    }

    let can_create = !app.picker_new_pl_name.trim().is_empty();
    let input_text = if app.picker_new_pl_name.is_empty() {
        "Новый плейлист...".to_string()
    } else {
        app.picker_new_pl_name.clone()
    };

    let card = div()
        .id("pl-picker-card")
        .occlude()
        .w(px(380.))
        .p(px(20.))
        .rounded(px(20.))
        .bg(c(0x141720f2))
        .shadow(vec![gpui::BoxShadow::new(px(0.), px(18.), c(0x00000090)).blur_radius(px(40.))])
        .flex()
        .flex_col()
        .gap(px(14.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .child(
            div()
                .flex()
                .flex_row()
                .items_start()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .overflow_hidden()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(WHITE))
                                .child("В плейлист"),
                        )
                        .child(
                            div()
                                .text_size(px(TYPE_SUB))
                                .text_color(c(TEXT_MUTED))
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(format!("{} — {}", track.artist, track.title)),
                        ),
                )
                .child(
                    div()
                        .id("pl-picker-close")
                        .size(px(28.))
                        .rounded_full()
                        .flex_shrink_0()
                        .bg(c(SURFACE_3))
                        .hover(|s| s.bg(c(SURFACE_ACTIVE)))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.close_playlist_picker(cx);
                        }))
                        .child(icons::icon(icons::X_ICON, 13.0, c(TEXT_SECONDARY))),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .w_full()
                .child(
                    div()
                        .flex_1()
                        .h(px(34.))
                        .px(px(12.))
                        .rounded_full()
                        .bg(c(SURFACE_2))
                        .flex()
                        .items_center()
                        .overflow_hidden()
                        .text_size(px(12.5))
                        .text_color(if app.picker_new_pl_name.is_empty() {
                            c(TEXT_MUTED)
                        } else {
                            c(WHITE)
                        })
                        .whitespace_nowrap()
                        .child(input_text),
                )
                .child(
                    btn_primary_style(div().id("pl-picker-create"))
                        .when(!can_create, |el| el.opacity(0.45))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.create_playlist_and_add_picker_track(cx);
                        }))
                        .child("Создать"),
                ),
        )
        .child(list_el);

    div()
        .id("pl-picker-backdrop")
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .bg(c(0x0000008c))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.close_playlist_picker(cx);
            }),
        )
        .child(card)
}

pub fn render_analog_modal(
    app: &CosmosApp,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let subtitle = app
        .analog_source_track
        .as_ref()
        .map(|t| format!("{} — {}", t.artist, t.title))
        .unwrap_or_default();
    let active_mirror_id = app
        .audio
        .snapshot()
        .active_mirror_id
        .or_else(|| app.analog_active_mirror_id.clone());

    let mut list_el = div()
        .id("analog-list-scroll")
        .flex()
        .flex_col()
        .gap(px(5.))
        .w_full()
        .max_h(px(340.))
        .overflow_y_scroll();

    if app.analog_loading {
        list_el = list_el.child(
            div()
                .w_full()
                .py(px(28.))
                .rounded(px(RADIUS_MD))
                .bg(c(SURFACE_2))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(TYPE_SUB))
                .text_color(c(TEXT_MUTED))
                .child("Ищем незашифрованные аналоги..."),
        );
    } else if app.analog_candidates.is_empty() {
        list_el = list_el.child(
            div()
                .w_full()
                .py(px(24.))
                .rounded(px(RADIUS_MD))
                .bg(c(SURFACE_2))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(TYPE_SUB))
                .text_color(c(TEXT_MUTED))
                .child("Подходящих аналогов не найдено"),
        );
    } else {
        for (i, cand) in app.analog_candidates.iter().enumerate() {
            let is_cur = active_mirror_id.as_deref() == Some(cand.id.as_str());
            let cov = app.cover_path_for_track(cand);
            let c_play = cand.clone();
            list_el = list_el.child(
                div()
                    .id(SharedString::from(format!("analog-cand-{}", i)))
                    .w_full()
                    .px(px(10.))
                    .py(px(7.))
                    .rounded(px(RADIUS_MD))
                    .bg(if is_cur { c(SURFACE_ACTIVE) } else { c(SURFACE_2) })
                    .hover(|s| s.bg(c(SURFACE_ACTIVE)))
                    .cursor_pointer()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.play_analog_candidate(c_play.clone(), cx);
                    }))
                    .child(
                        div()
                            .size(px(36.))
                            .rounded(px(7.))
                            .flex_shrink_0()
                            .overflow_hidden()
                            .bg(c(SURFACE_3))
                            .child(if let Some(p) = cov {
                                img(p)
                                    .w_full()
                                    .h_full()
                                    .rounded(px(7.))
                                    .object_fit(ObjectFit::Cover)
                                    .into_any_element()
                            } else {
                                div()
                                    .size_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.))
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
                            .overflow_hidden()
                            .gap(px(1.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if is_cur { c(WHITE) } else { c(TEXT_PRIMARY) })
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(cand.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(c(TEXT_SECONDARY))
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(cand.artist.clone()),
                            ),
                    )
                    .when_some(cand.playback_count, |el, pc| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(4.))
                                .text_size(px(11.))
                                .text_color(c(TEXT_MUTED))
                                .child(icons::icon(icons::HEADPHONES, 11.0, c(TEXT_MUTED)))
                                .child(format_plays(pc)),
                        )
                    })
                    .child(
                        div()
                            .w(px(36.))
                            .flex_shrink_0()
                            .flex()
                            .justify_end()
                            .text_size(px(11.5))
                            .text_color(if is_cur { c(SUCCESS) } else { c(TEXT_MUTED) })
                            .child(if is_cur {
                                "Играет".to_string()
                            } else if cand.duration_sec > 0 {
                                format_time(cand.duration_sec as f64)
                            } else {
                                "—".to_string()
                            }),
                    ),
            );
        }
    }

    let card = div()
        .id("analog-modal-card")
        .occlude()
        .w(px(440.))
        .p(px(20.))
        .rounded(px(20.))
        .bg(c(0x141720f2))
        .shadow(vec![gpui::BoxShadow::new(px(0.), px(18.), c(0x00000090)).blur_radius(px(40.))])
        .flex()
        .flex_col()
        .gap(px(12.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .child(
            div()
                .flex()
                .flex_row()
                .items_start()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .overflow_hidden()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(WHITE))
                                .child("Аналоги для DRM-трека"),
                        )
                        .child(
                            div()
                                .text_size(px(TYPE_SUB))
                                .text_color(c(TEXT_MUTED))
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(subtitle),
                        ),
                )
                .child(
                    div()
                        .id("analog-modal-close")
                        .size(px(28.))
                        .rounded_full()
                        .flex_shrink_0()
                        .bg(c(SURFACE_3))
                        .hover(|s| s.bg(c(SURFACE_ACTIVE)))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.close_analog_modal(cx);
                        }))
                        .child(icons::icon(icons::X_ICON, 13.0, c(TEXT_SECONDARY))),
                ),
        )
        .child(list_el);

    div()
        .id("analog-modal-backdrop")
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .bg(c(0x0000008c))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.close_analog_modal(cx);
            }),
        )
        .child(card)
}

pub fn render_collection(
    app: &CosmosApp,
    idx: usize,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let Some(col) = app
        .home_feed
        .as_ref()
        .and_then(|f| f.collections.get(idx))
    else {
        return div()
            .text_size(px(13.))
            .text_color(c(TEXT_MUTED))
            .child("Подборка не найдена")
            .into_any_element();
    };
    let cover_path = col
        .cover_url
        .as_deref()
        .or_else(|| col.tracks.first().and_then(|t| t.cover_url.as_deref()))
        .map(hero_url)
        .and_then(|u| app.images.path_if_cached(&u));
    let list_arc = app.tracks_arc(&format!("col:{}", idx), &col.tracks);
    let rows = render_virtual_track_list("vlist-col", std::sync::Arc::clone(&list_arc), "col", None, cx);
    let list_len = list_arc.len();

    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .w_full()
        .h_full()
        .min_h_0()
        .child(div().flex_shrink_0().child(header_block(
            col.title.clone(),
            Some(format!("{} · {} треков", col.subtitle, list_len)),
            cover_path,
            Some(std::sync::Arc::clone(&list_arc)),
            false,
            cx,
        )))
        .child(rows)
        .into_any_element()
}

pub fn render_artist(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    if app.artist_loading {
        return div()
            .text_size(px(13.))
            .text_color(c(TEXT_MUTED))
            .child("Загружаем профиль артиста...")
            .into_any_element();
    }
    let Some(prof) = &app.artist_profile else {
        return div()
            .text_size(px(13.))
            .text_color(c(TEXT_MUTED))
            .child("Профиль артиста не загружен")
            .into_any_element();
    };
    let avatar = prof
        .artist
        .avatar_url
        .as_deref()
        .map(hero_url)
        .and_then(|u| app.images.path_if_cached(&u));
    let list_arc = std::sync::Arc::new(if !prof.top_tracks.is_empty() {
        prof.top_tracks.clone()
    } else {
        prof.tracks.clone()
    });
    let list_play = (*list_arc).clone();
    let artist_id_wave = prof.artist.id.clone();
    let mut rows = div().flex().flex_col().gap(px(1.)).w_full();
    for (i, t) in list_arc.iter().enumerate() {
        rows = rows.child(render_track_row(app, t, i, std::sync::Arc::clone(&list_arc), false, "art", cx));
    }

    // Tauri-parity animated shader hero banner with circular icon-only back button inside top-left!
    let hero = div()
        .relative()
        .w_full()
        .rounded(px(22.))
        .overflow_hidden()
        .bg(crate::vibe::vibe_hero_bg())
        .shadow(vec![
            gpui::BoxShadow::new(px(0.), px(10.), c(0x0000004d)).blur_radius(px(26.)),
            gpui::BoxShadow::new(px(0.), px(1.), c(0xffffff1a)).inset(),
        ])
        .child(
            div()
                .w_full()
                .rounded(px(22.))
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(c(0x00000028), 0.0),
                    linear_color_stop(c(0x00000066), 1.0),
                ))
                .px(px(28.))
                .pt(px(50.))
                .pb(px(26.))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(24.))
                .child(
                    div()
                        .size(px(128.))
                        .rounded_full()
                        .overflow_hidden()
                        .flex_shrink_0()
                        .bg(c(0xffffff14))
                        .shadow(vec![
                            gpui::BoxShadow::new(px(0.), px(8.), c(0x00000066)).blur_radius(px(22.)),
                            gpui::BoxShadow::new(px(0.), px(0.), c(0xffffff38)).spread_radius(px(1.)),
                        ])
                        .child(if let Some(p) = avatar {
                            img(p)
                                .w_full()
                                .h_full()
                                .rounded_full()
                                .object_fit(ObjectFit::Cover)
                                .into_any_element()
                        } else {
                            div()
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(40.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(WHITE))
                                .child(prof.artist.name.chars().next().unwrap_or('?').to_string())
                                .into_any_element()
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .gap(px(6.))
                        .overflow_hidden()
                        .child(
                            div()
                                .text_size(px(36.))
                                .font_weight(FontWeight::EXTRA_BOLD)
                                .text_color(c(WHITE))
                                .line_height(px(40.))
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(prof.artist.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(13.5))
                                .text_color(c(0xffffffcc))
                                .child(format!(
                                    "{} подписчиков · {} треков",
                                    format_plays(prof.artist.followers_count),
                                    prof.artist.track_count
                                )),
                        )
                        .child(
                            div()
                                .pt(px(8.))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(10.))
                                .when(!list_play.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .id("artist-play-all")
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(7.))
                                            .px(px(22.))
                                            .py(px(8.5))
                                            .rounded_full()
                                            .bg(c(WHITE))
                                            .hover(|s| s.opacity(0.90))
                                            .cursor_pointer()
                                            .text_size(px(13.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(c(TEXT_DARK))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Some(first) = list_play.first().cloned() {
                                                    this.play_from_queue(
                                                        first,
                                                        list_play.clone(),
                                                        false,
                                                        cx,
                                                    );
                                                }
                                            }))
                                            .child(icons::icon(icons::PLAY, 12.0, c(TEXT_DARK)))
                                            .child("Слушать"),
                                    )
                                })
                                .child(
                                    div()
                                        .id("artist-wave")
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(7.))
                                        .px(px(17.))
                                        .py(px(8.5))
                                        .rounded_full()
                                        .bg(c(0x141720aa))
                                        .hover(|s| s.bg(c(0xffffff24)))
                                        .cursor_pointer()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c(WHITE))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.start_artist_wave(artist_id_wave.clone(), cx);
                                        }))
                                        .child(icons::icon(icons::RADIO, 14.0, c(WHITE)))
                                        .child("Волна по артисту"),
                                ),
                        ),
                ),
        )
        .when(!app.nav_history.is_empty(), |el| {
            el.child(
                div()
                    .id("artist-back-circle")
                    .absolute()
                    .top(px(14.))
                    .left(px(16.))
                    .size(px(30.))
                    .rounded_full()
                    .bg(c(0x00000068))
                    .hover(|s| s.bg(c(0x00000099)))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.go_back(cx);
                    }))
                    .child(icons::icon(icons::ARROW_LEFT, 14.0, c(WHITE))),
            )
        });

    let mut content = div()
        .flex()
        .flex_col()
        .gap(px(20.))
        .w_full()
        .child(hero)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(c(WHITE))
                        .child("Популярные треки"),
                )
                .child(rows),
        );

    if !prof.albums.is_empty() {
        let mut alb_row = div().grid().grid_cols(5).gap(px(12.)).w_full();
        for al in &prof.albums {
            let aid = al.id.clone();
            let cov = al
                .cover_url
                .as_deref()
                .map(hero_url)
                .and_then(|u| app.images.path_if_cached(&u));
            alb_row = alb_row.child(
                div()
                    .id(SharedString::from(format!("art-alb-{}", al.id)))
                    .p(px(9.))
                    .rounded(px(14.))
                    .bg(c(0xffffff07))
                    .hover(|s| s.bg(c(BG_SURFACE_HOVER)))
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .overflow_hidden()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.navigate(Route::Album(aid.clone()), cx);
                    }))
                    .child(
                        div()
                            .w_full()
                            .aspect_square()
                            .rounded(px(11.))
                            .overflow_hidden()
                            .bg(c(BG_SURFACE))
                            .child(if let Some(p) = cov {
                                img(p)
                                    .w_full()
                                    .h_full()
                                    .rounded(px(11.))
                                    .object_fit(ObjectFit::Cover)
                                    .into_any_element()
                            } else {
                                div().size_full().into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(TEXT_PRIMARY))
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(al.title.clone()),
                    ),
            );
        }
        let has_more_alb = prof.albums_next_href.is_some();
        let more_alb_loading = app.artist_albums_more_loading;
        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(c(TEXT_PRIMARY))
                        .child(format!("Релизы ({})", prof.albums.len())),
                )
                .child(alb_row)
                .when(has_more_alb, |el| {
                    el.child(
                        div().pt(px(2.)).flex().flex_row().child(
                            crate::ui::theme::btn_secondary_style(div().id("art-alb-more"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.load_more_artist_albums(cx);
                                }))
                                .child(if more_alb_loading {
                                    "Загрузка..."
                                } else {
                                    "Ещё"
                                }),
                        ),
                    )
                }),
        );
    }

    if !prof.playlists.is_empty() {
        let mut pl_row = div().grid().grid_cols(5).gap(px(12.)).w_full();
        for pl in &prof.playlists {
            let pid = pl.id.clone();
            let cov = pl
                .cover_url
                .as_deref()
                .map(hero_url)
                .and_then(|u| app.images.path_if_cached(&u));
            pl_row = pl_row.child(
                div()
                    .id(SharedString::from(format!("art-pl-{}", pl.id)))
                    .p(px(9.))
                    .rounded(px(14.))
                    .bg(c(0xffffff07))
                    .hover(|s| s.bg(c(BG_SURFACE_HOVER)))
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .overflow_hidden()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.navigate(Route::Album(pid.clone()), cx);
                    }))
                    .child(
                        div()
                            .w_full()
                            .aspect_square()
                            .rounded(px(11.))
                            .overflow_hidden()
                            .bg(c(BG_SURFACE))
                            .child(if let Some(p) = cov {
                                img(p)
                                    .w_full()
                                    .h_full()
                                    .rounded(px(11.))
                                    .object_fit(ObjectFit::Cover)
                                    .into_any_element()
                            } else {
                                div().size_full().into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(TEXT_PRIMARY))
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(pl.title.clone()),
                    ),
            );
        }
        let has_more_pl = prof.playlists_next_href.is_some();
        let more_pl_loading = app.artist_playlists_more_loading;
        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(c(TEXT_PRIMARY))
                        .child(format!("Плейлисты ({})", prof.playlists.len())),
                )
                .child(pl_row)
                .when(has_more_pl, |el| {
                    el.child(
                        div().pt(px(2.)).flex().flex_row().child(
                            crate::ui::theme::btn_secondary_style(div().id("art-pl-more"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.load_more_artist_playlists(cx);
                                }))
                                .child(if more_pl_loading {
                                    "Загрузка..."
                                } else {
                                    "Ещё"
                                }),
                        ),
                    )
                }),
        );
    }

    if !prof.tracks.is_empty() {
        let all_arc = std::sync::Arc::new(prof.tracks.clone());
        let mut all_rows = div().flex().flex_col().gap(px(1.)).w_full();
        for (i, t) in all_arc.iter().enumerate() {
            all_rows = all_rows.child(render_track_row(
                app,
                t,
                i,
                std::sync::Arc::clone(&all_arc),
                false,
                "art-all",
                cx,
            ));
        }
        let has_more_tr = prof.tracks_next_href.is_some();
        let more_tr_loading = app.artist_tracks_more_loading;
        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(c(TEXT_PRIMARY))
                        .child(format!("Треки ({})", prof.tracks.len())),
                )
                .child(all_rows)
                .when(has_more_tr, |el| {
                    el.child(
                        div().pt(px(2.)).flex().flex_row().child(
                            crate::ui::theme::btn_secondary_style(div().id("art-tr-more"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.load_more_artist_tracks(cx);
                                }))
                                .child(if more_tr_loading {
                                    "Загрузка..."
                                } else {
                                    "Ещё"
                                }),
                        ),
                    )
                }),
        );
    }

    content.into_any_element()
}

pub fn render_album(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    if app.album_loading {
        return div()
            .text_size(px(13.))
            .text_color(c(TEXT_MUTED))
            .child("Загружаем альбом...")
            .into_any_element();
    }
    let Some(alb) = &app.album_detail else {
        return div()
            .text_size(px(13.))
            .text_color(c(TEXT_MUTED))
            .child("Альбом не найден")
            .into_any_element();
    };
    let cov = alb
        .album
        .cover_url
        .as_deref()
        .map(hero_url)
        .and_then(|u| app.images.path_if_cached(&u));
    let list_arc = app.tracks_arc(&format!("alb:{}", alb.album.id), &alb.tracks);
    let rows = render_virtual_track_list("vlist-alb", std::sync::Arc::clone(&list_arc), "alb", None, cx);
    let list_len = list_arc.len();
    let alb_clone = alb.clone();
    let already_cloned = app.cloned_album_ids.contains(&alb.album.id);
    let save_label = if already_cloned {
        "Сохранено"
    } else if alb.album.is_album {
        "Сохранить альбом"
    } else {
        "Сохранить плейлист"
    };

    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .w_full()
        .h_full()
        .min_h_0()
        .child(
            div()
                .flex()
                .flex_row()
                .items_end()
                .justify_between()
                .gap(px(16.))
                .w_full()
                .flex_shrink_0()
                .child(header_block(
                    alb.album.title.clone(),
                    Some(format!("{} · {} треков", alb.album.artist, list_len)),
                    cov,
                    Some(std::sync::Arc::clone(&list_arc)),
                    false,
                    cx,
                ))
                .when(!alb.tracks.is_empty(), |el| {
                    el.child(
                        crate::ui::theme::btn_secondary_style(div().id("alb-clone-sidebar"))
                            .flex_shrink_0()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.clone_album_to_playlist(alb_clone.clone(), cx);
                            }))
                            .child(icons::icon(
                                if already_cloned {
                                    icons::CHECK_CIRCLE
                                } else {
                                    icons::PLUS
                                },
                                13.0,
                                if already_cloned {
                                    c(SUCCESS)
                                } else {
                                    c(TEXT_SECONDARY)
                                },
                            ))
                            .child(save_label),
                    )
                }),
        )
        .child(rows)
        .into_any_element()
}

pub fn render_insights(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let tab = app.insights_tab;
    let ins = &app.insights;

    let tabs = div()
        .flex()
        .flex_row()
        .gap(px(6.))
        .child(insight_tab_btn("ins-cleanup", format!("К чистке ({})", ins.cleanup_candidates.len()), InsightsTab::Cleanup, tab, cx))
        .child(insight_tab_btn("ins-cooling", format!("Остывает ({})", ins.cooling_off.len()), InsightsTab::Cooling, tab, cx))
        .child(insight_tab_btn("ins-top", format!("Топ по времени ({})", ins.top_listened.len()), InsightsTab::Top, tab, cx));

    let sound_card = app.taste_audio.avg.as_ref().map(|avg| {
        let mut vibe_tags: Vec<&'static str> = Vec::new();
        if avg.sub_bass > 0.48 {
            vibe_tags.push("Плотный бас");
        }
        if avg.bpm >= 128.0 {
            vibe_tags.push("Бодрый темп");
        } else if avg.bpm > 55.0 && avg.bpm < 98.0 {
            vibe_tags.push("Медленный вайб");
        }
        if avg.centroid > 0.56 {
            vibe_tags.push("Яркий верх");
        } else if avg.centroid > 0.01 && avg.centroid < 0.40 {
            vibe_tags.push("Тёмное звучание");
        }
        if avg.energy > 0.58 {
            vibe_tags.push("Энергично");
        }
        let stat_box = |label: &'static str, value: String, pct: f32| {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .text_size(px(11.5))
                        .child(div().text_color(c(TEXT_MUTED)).child(label))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c(TEXT_PRIMARY))
                                .child(value),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(4.))
                        .rounded_full()
                        .bg(c(0xffffff16))
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(pct.clamp(0.04, 1.0)))
                                .rounded_full()
                                .bg(c(0xffffffff)),
                        ),
                )
        };
        let mut tags_row = div().flex().flex_row().flex_wrap().gap(px(6.));
        for tg in vibe_tags {
            tags_row = tags_row.child(
                div()
                    .px(px(10.))
                    .py(px(3.))
                    .rounded_full()
                    .bg(c(0xffffff18))
                    .text_size(px(11.))
                    .text_color(c(TEXT_PRIMARY))
                    .child(tg),
            );
        }
        div()
            .w_full()
            .p(px(16.))
            .rounded(px(14.))
            .bg(c(BG_SURFACE))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(TEXT_PRIMARY))
                                    .child("Звуковой профиль вкуса"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(c(TEXT_MUTED))
                                    .child(format!(
                                        "Проанализировано {} треков · используется в «Моей волне»",
                                        app.taste_audio.profiled_count
                                    )),
                            ),
                    )
                    .child(tags_row),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(16.))
                    .child(stat_box(
                        "Ср. BPM",
                        if avg.bpm > 55.0 {
                            format!("{:.0}", avg.bpm)
                        } else {
                            "—".to_string()
                        },
                        ((avg.bpm - 60.0) / 120.0).clamp(0.05, 1.0),
                    ))
                    .child(stat_box("Энергия", format!("{:.0}%", avg.energy * 100.0), avg.energy))
                    .child(stat_box("Бас", format!("{:.0}%", avg.sub_bass * 100.0), avg.sub_bass))
                    .child(stat_box("Яркость", format!("{:.0}%", avg.centroid * 100.0), avg.centroid))
                    .child(stat_box("Динамика", format!("{:.0}%", avg.dyn_range * 100.0), avg.dyn_range)),
            )
    });

    let items = match tab {
        InsightsTab::Cleanup => &ins.cleanup_candidates,
        InsightsTab::Cooling => &ins.cooling_off,
        InsightsTab::Top => &ins.top_listened,
    };

    let mut rows = div().flex().flex_col().gap(px(5.)).w_full();
    for (i, it) in items.iter().enumerate() {
        let t_keep = it.track.clone();
        let t_remove = it.track.clone();
        let t_play = it.track.clone();
        let q: Vec<Track> = items.iter().map(|x| x.track.clone()).collect();
        let bpm_badge = app
            .audio_profiles
            .get(&it.track.id)
            .map(|p| {
                let mut parts = Vec::new();
                if p.bpm > 55.0 {
                    parts.push(format!("{:.0} BPM", p.bpm));
                }
                if let Some(k) = p.key_label() {
                    parts.push(k);
                }
                if parts.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", parts.join(" · "))
                }
            })
            .unwrap_or_default();
        rows = rows.child(
            div()
                .id(SharedString::from(format!("ins-row-{}-{}", i, it.track.id)))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .px(px(14.))
                .py(px(9.))
                .rounded(px(12.))
                .bg(c(BG_SURFACE))
                .hover(|s| s.bg(c(BG_SURFACE_HOVER)))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.play_from_queue_at(t_play.clone(), q.clone(), Some(i), false, cx);
                }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .overflow_hidden()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c(TEXT_PRIMARY))
                                .child(format!("{} — {}", it.track.artist, it.track.title)),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(c(TEXT_MUTED))
                                .child(format!(
                                    "{} · {}с · скипов {}{}",
                                    it.reason,
                                    it.total_listen_sec.round() as u64,
                                    it.skip_count,
                                    bpm_badge
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(6.))
                        .child(
                            div()
                                .id(SharedString::from(format!("ins-keep-{}", i)))
                                .px(px(12.))
                                .py(px(5.))
                                .rounded_full()
                                .bg(c(BG_PILL))
                                .hover(|s| s.bg(c(0xffffff24)))
                                .text_size(px(12.))
                                .text_color(c(TEXT_PRIMARY))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.keep_liked_track(t_keep.clone(), cx);
                                }))
                                .child("Оставить"),
                        )
                        .when(tab != InsightsTab::Top, |el| {
                            el.child(
                                crate::ui::theme::btn_danger_style(div().id(SharedString::from(format!("ins-rm-{}", i))))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.toggle_like(t_remove.clone(), cx);
                                    }))
                                    .child("Убрать"),
                            )
                        }),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .w_full()
        .child(header_block(
            "Анализ",
            Some(format!("{} любимых треков", ins.total_likes)),
            None,
            None,
            false,
            cx,
        ))
        .when_some(sound_card, |el, sc| el.child(sc))
        .child(tabs)
        .child(if items.is_empty() {
            div()
                .text_size(px(13.))
                .text_color(c(TEXT_MUTED))
                .child("В этой вкладке пока пусто")
                .into_any_element()
        } else {
            rows.into_any_element()
        })
}

fn insight_tab_btn(
    id: &'static str,
    label: String,
    target: InsightsTab,
    current: InsightsTab,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let active = target == current;
    div()
        .id(id)
        .px(px(13.))
        .py(px(6.))
        .rounded_full()
        .cursor_pointer()
        .bg(if active { c(WHITE) } else { c(BG_SURFACE) })
        .hover(|s| s.bg(if active { c(WHITE) } else { c(BG_SURFACE_HOVER) }))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if active { c(TEXT_DARK) } else { c(TEXT_PRIMARY) })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.insights_tab = target;
            cx.notify();
        }))
        .child(label)
}

pub fn render_settings(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    use crate::discord_rpc::DiscordStatus;
    use crate::ui::app::SettingsFieldFocus;
    use crate::ui::theme::{
        btn_primary_style, btn_secondary_style, group_card, seg_option, settings_row,
        toggle_switch, RADIUS_LG, RADIUS_MD, RADIUS_SM, STATUS_WARN, SURFACE_1, SURFACE_3,
        TYPE_CAPTION, TYPE_PAGE, TYPE_SUB,
    };
    use crate::updater::{UpdateState, CURRENT_VERSION};

    let discord_status = app.discord_rpc.status();
    let status_dot_color = match discord_status {
        DiscordStatus::Connected => c(SUCCESS),
        DiscordStatus::WaitingForDiscord | DiscordStatus::NeedsAppId => c(STATUS_WARN),
        DiscordStatus::Disabled => c(TEXT_MUTED),
        DiscordStatus::Error(_) => c(DANGER),
    };

    // 1. Live modern Discord Rich Presence preview card (matches Cosmos aesthetic + Discord Listening 2.0 layout!)
    let snap = app.audio.snapshot();
    let preview_title = app
        .current_track
        .as_ref()
        .map(|t| t.title.clone())
        .unwrap_or_else(|| "Midnight City".to_string());
    let preview_artist = app
        .current_track
        .as_ref()
        .map(|t| t.artist.clone())
        .unwrap_or_else(|| "M83".to_string());
    let preview_album = app
        .mb_current
        .as_ref()
        .filter(|m| {
            app.current_track
                .as_ref()
                .map(|t| t.id == m.track_id)
                .unwrap_or(false)
        })
        .and_then(|m| match (m.release_title.as_deref(), m.release_year.as_deref()) {
            (Some(r), Some(y)) => Some(format!("{} · {}", r, y)),
            (Some(r), None) => Some(r.to_string()),
            (None, Some(y)) => Some(y.to_string()),
            _ => None,
        })
        .or_else(|| {
            app.current_track
                .as_ref()
                .and_then(|t| t.album.clone())
        })
        .unwrap_or_default();
    let preview_cov = app
        .current_track
        .as_ref()
        .and_then(|t| app.cover_path_for_track(t));
    let preview_dur = if snap.duration_sec > 0.0 {
        snap.duration_sec
    } else {
        243.0
    };
    let preview_pos = if app.current_track.is_some() {
        snap.position_sec.clamp(0.0, preview_dur)
    } else {
        87.0
    };
    let preview_pct = (preview_pos / preview_dur).clamp(0.05, 1.0) as f32;
    let member_badge = match app.discord_display_mode {
        0 => "Слушает Cosmos".to_string(),
        2 => format!("Слушает {}", preview_title),
        _ => format!("Слушает {}", preview_artist),
    };

    let discord_preview = div()
        .w_full()
        .p(px(14.))
        .rounded(px(RADIUS_MD))
        .bg(c(0x00000030))
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.))
                        .child(icons::icon(icons::DISCORD, 13.0, c(TEXT_SECONDARY)))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c(TEXT_MUTED))
                                .child("СЛУШАЕТ COSMOS"),
                        ),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(c(TEXT_MUTED))
                        .child(member_badge),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(13.))
                .child(
                    div()
                        .relative()
                        .size(px(64.))
                        .rounded(px(10.))
                        .overflow_hidden()
                        .flex_shrink_0()
                        .bg(c(SURFACE_3))
                        .child(if let Some(p) = preview_cov {
                            img(p)
                                .w_full()
                                .h_full()
                                .rounded(px(10.))
                                .object_fit(ObjectFit::Cover)
                                .into_any_element()
                        } else {
                            div()
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icons::cosmos_logo_animated(26.0, c(WHITE)))
                                .into_any_element()
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(WHITE))
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(preview_title),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(c(TEXT_SECONDARY))
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(preview_artist),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(c(TEXT_MUTED))
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(preview_album),
                        )
                        .child(
                            div()
                                .pt(px(3.))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(c(TEXT_MUTED))
                                        .child(format_time(preview_pos)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .h(px(3.5))
                                        .rounded_full()
                                        .bg(c(0xffffff20))
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .rounded_full()
                                                .bg(c(WHITE))
                                                .w(gpui::relative(preview_pct)),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(c(TEXT_MUTED))
                                        .child(format_time(preview_dur)),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .px(px(12.))
                        .py(px(6.))
                        .rounded_full()
                        .bg(c(SURFACE_3))
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(TEXT_PRIMARY))
                        .child("Открыть трек"),
                ),
        );

    // 2. Playback & AutoMix section
    let mut mix_seg = div()
        .flex()
        .flex_row()
        .p(px(2.))
        .rounded_full()
        .bg(c(0x00000044));
    for secs in [4.0f32, 6.0, 8.0, 10.0, 12.0] {
        let active = (app.automix_seconds - secs).abs() < 0.5;
        mix_seg = mix_seg.child(
            seg_option(
                format!("set-mix-{}", secs as u32),
                format!("{}с", secs as u32),
                active,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_automix_seconds(secs, cx);
            })),
        );
    }

    let mut q_seg = div()
        .flex()
        .flex_row()
        .p(px(2.))
        .rounded_full()
        .bg(c(0x00000044));
    for q in ["128", "192", "320"] {
        let active = app.mp3_quality == q;
        let q_s = q;
        q_seg = q_seg.child(
            seg_option(format!("set-q-{}", q), format!("{}k", q), active).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.set_mp3_quality(q_s, cx);
                },
            )),
        );
    }

    let playback_group = group_card(
        "Воспроизведение и AutoMix",
        Some("DJ-движок с двумя деками"),
        vec![
            settings_row(
                icons::SHUFFLE_MIX,
                "AutoMix (DJ-сведение)",
                "Плавный equal-power переход между треками на двух деках",
                toggle_switch("set-automix", app.automix_enabled)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_automix(cx)))
                    .into_any_element(),
            ),
            settings_row(
                icons::SLIDERS,
                "Длительность кроссфейда",
                "Сколько секунд треки перекрываются при сведении",
                mix_seg.into_any_element(),
            ),
            settings_row(
                icons::WAVES,
                "EQ-сведение баса (160 Гц)",
                "Убирает низкие частоты у старого трека до входа нового баса",
                toggle_switch("set-eq-swap", app.automix_eq_swap)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_automix_eq_swap(cx)))
                    .into_any_element(),
            ),
            settings_row(
                icons::SPARKLES,
                "Подстройка тональности (Key Match)",
                "Плавно ведёт питч уходящего трека в штатную тональность следующего (±3 пт)",
                toggle_switch("set-key-match", app.automix_key_match)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_automix_key_match(cx)))
                    .into_any_element(),
            ),
            settings_row(
                icons::WIND,
                "Умный переход по тихому аутро",
                "Досрочно переключает трек, если в конце слышна тишина",
                toggle_switch("set-smart-fade", app.smart_fade)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_smart_fade(cx)))
                    .into_any_element(),
            ),
            settings_row(
                icons::DOWNLOAD,
                "Качество MP3 загрузок",
                "Битрейт при сохранении треков на диск",
                q_seg.into_any_element(),
            ),
        ],
    );

    // 3. Discord Rich Presence section
    let mut rpc_mode_seg = div()
        .flex()
        .flex_row()
        .p(px(2.))
        .rounded_full()
        .bg(c(0x00000044));
    for (m, lbl) in [(0u8, "Cosmos"), (1u8, "Артист"), (2u8, "Трек")] {
        let active = app.discord_display_mode == m;
        rpc_mode_seg = rpc_mode_seg.child(
            seg_option(format!("set-rpc-mode-{}", m), lbl, active).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.set_discord_display_mode(m, cx);
                },
            )),
        );
    }

    let discord_group = group_card(
        "Discord Rich Presence",
        Some("Modern Listening · live progress"),
        vec![
            div().p(px(14.)).child(discord_preview).into_any_element(),
            settings_row(
                icons::DISCORD,
                "Показывать статус в Discord",
                discord_status.label(),
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .child(div().size(px(7.)).rounded_full().bg(status_dot_color))
                    .child(
                        toggle_switch("set-rpc-toggle", app.discord_rpc_enabled)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_discord_rpc(cx))),
                    )
                    .into_any_element(),
            ),
            settings_row(
                icons::RADIO,
                "Отображение в списке участников",
                "Что Discord выделяет в строке статуса рядом с ником",
                rpc_mode_seg.into_any_element(),
            ),
            settings_row(
                icons::USERS,
                "Приглашение в чат (Join)",
                "Эксперимент: нативный инвайт через + (заголовок — трек, без кнопки «Открыть трек»)",
                toggle_switch("set-rpc-invite", app.discord_invite_mode)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_discord_invite_mode(cx)))
                    .into_any_element(),
            ),
        ],
    );

    // 4. Metadata & Genius
    let meta_group = group_card(
        "Метаданные и поиск",
        Some("Открытые API без ключей"),
        vec![
            settings_row(
                icons::GLOBE,
                "Обогащение MusicBrainz",
                "Подтягивает релиз, год, лейбл и ISRC (1 req/sec + кэш SQLite)",
                toggle_switch("set-mb-toggle", app.musicbrainz_enabled)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_musicbrainz(cx)))
                    .into_any_element(),
            ),
            settings_row(
                icons::TEXT_QUOTE,
                "Поиск по строчке (Genius)",
                "Доступен во вкладке «По строчке» в разделе Поиск (RU / EN)",
                div()
                    .px(px(10.))
                    .py(px(4.))
                    .rounded_full()
                    .bg(c(SURFACE_3))
                    .text_size(px(TYPE_CAPTION))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(TEXT_SECONDARY))
                    .child("Активно")
                    .into_any_element(),
            ),
        ],
    );

    // 5. GitHub Auto-Updater
    let repo_focused = app.settings_focus == Some(SettingsFieldFocus::GithubRepo);
    let repo_input = div()
        .id("set-gh-repo")
        .w(px(210.))
        .px(px(11.))
        .py(px(6.))
        .rounded(px(RADIUS_SM))
        .bg(if repo_focused { c(SURFACE_3) } else { c(0x00000038) })
        .cursor_text()
        .text_size(px(TYPE_SUB))
        .text_color(if app.github_repo.is_empty() {
            c(TEXT_MUTED)
        } else {
            c(TEXT_PRIMARY)
        })
        .whitespace_nowrap()
        .overflow_hidden()
        .on_click(cx.listener(|this, _, window, cx| {
            this.settings_focus = Some(SettingsFieldFocus::GithubRepo);
            this.search_focused = false;
            window.focus(&this.focus_handle, cx);
            cx.notify();
        }))
        .child(if app.github_repo.is_empty() {
            "owner/repo (напр. you/cosmos)".to_string()
        } else if repo_focused {
            format!("{}|", app.github_repo)
        } else {
            app.github_repo.clone()
        });

    let (upd_desc, upd_ctrl) = match &app.update_state {
        UpdateState::Idle => (
            format!("Установлена версия v{}", CURRENT_VERSION),
            btn_primary_style(div().id("set-upd-check"))
                .on_click(cx.listener(|this, _, _, cx| this.check_github_update(cx)))
                .child(icons::icon(icons::REFRESH, 12.0, c(TEXT_DARK)))
                .child("Проверить")
                .into_any_element(),
        ),
        UpdateState::Checking => (
            "Проверяем GitHub Releases...".to_string(),
            div()
                .text_size(px(TYPE_CAPTION))
                .text_color(c(TEXT_MUTED))
                .child("Проверка...")
                .into_any_element(),
        ),
        UpdateState::UpToDate(v) => (
            format!("Актуальная версия v{}", v),
            btn_secondary_style(div().id("set-upd-recheck"))
                .on_click(cx.listener(|this, _, _, cx| this.check_github_update(cx)))
                .child("Проверить снова")
                .into_any_element(),
        ),
        UpdateState::Available(rel) => {
            let rel_c = rel.clone();
            let has_exe = rel.asset_url.is_some();
            (
                format!(
                    "Доступна новая версия v{} {}",
                    rel.version,
                    if has_exe { "(готово к установке)" } else { "(открой релиз)" }
                ),
                btn_primary_style(div().id("set-upd-install"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if rel_c.asset_url.is_some() {
                            this.install_github_update(rel_c.clone(), cx);
                        } else if rel_c.html_url.starts_with("https://github.com/") {
                            let _ = std::process::Command::new(r"C:\Windows\explorer.exe")
                                .arg(&rel_c.html_url)
                                .spawn();
                        }
                    }))
                    .child(icons::icon(icons::DOWNLOAD, 12.0, c(TEXT_DARK)))
                    .child(if has_exe { "Установить" } else { "Открыть" })
                    .into_any_element(),
            )
        }
        UpdateState::Downloading { version, progress } => (
            format!("Загрузка v{}... {}%", version, (progress * 100.0).round() as u32),
            div()
                .w(px(120.))
                .h(px(6.))
                .rounded_full()
                .bg(c(SURFACE_3))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(c(WHITE))
                        .w(gpui::relative(progress.clamp(0.04, 1.0))),
                )
                .into_any_element(),
        ),
        UpdateState::Installing(v) => (
            format!("Перезапуск в v{}...", v),
            div()
                .text_size(px(TYPE_CAPTION))
                .text_color(c(SUCCESS))
                .child("Установка...")
                .into_any_element(),
        ),
        UpdateState::Error(e) => (
            e.clone(),
            btn_secondary_style(div().id("set-upd-retry"))
                .on_click(cx.listener(|this, _, _, cx| this.check_github_update(cx)))
                .child("Повторить")
                .into_any_element(),
        ),
    };

    let updates_group = group_card(
        "Обновления",
        Some("GitHub Releases"),
        vec![
            settings_row(
                icons::REFRESH,
                "Авто-апдейтер Cosmos",
                upd_desc,
                upd_ctrl,
            ),
            settings_row(
                icons::FOLDER_OPEN,
                "Репозиторий GitHub",
                "Формат owner/repo для проверки релизов и загрузки .exe",
                repo_input.into_any_element(),
            ),
        ],
    );

    // 6. Shortcuts & Storage sections
    let shortcut_hint = match &app.shortcut_status {
        Some((true, msg)) => msg.clone(),
        Some((false, msg)) => msg.clone(),
        None => "Быстрый запуск текущего приложения Cosmos с иконкой".to_string(),
    };
    let shortcuts_group = group_card(
        "Ярлыки Windows",
        Some("Меню Пуск и рабочий стол"),
        vec![settings_row(
            icons::PLUS,
            "Создать ярлыки запуска",
            shortcut_hint,
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .child(
                    btn_secondary_style(div().id("set-lnk-start"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.create_windows_shortcut(true, cx);
                        }))
                        .child("В меню Пуск"),
                )
                .child(
                    btn_primary_style(div().id("set-lnk-desktop"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.create_windows_shortcut(false, cx);
                        }))
                        .child("На рабочий стол"),
                )
                .into_any_element(),
        )],
    );

    let dl_dir = app.state.current_downloads_dir();
    let dl_dir_open = dl_dir.clone();
    let cover_dir = app.images.cache_dir();
    let cover_dir_open = cover_dir.clone();
    let db_path = app
        .pending_db_path
        .clone()
        .unwrap_or_else(|| app.state.db_path.clone());
    let db_dir_open = db_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| db_path.clone());
    let storage_note = app.storage_status.as_ref().map(|(ok, msg)| {
        if *ok {
            msg.clone()
        } else {
            format!("Ошибка: {}", msg)
        }
    });

    let storage_group = group_card(
        "Хранилище",
        storage_note.as_deref(),
        vec![
            settings_row(
                icons::FOLDER_OPEN,
                "Папка музыки (MP3)",
                dl_dir.to_string_lossy().to_string(),
                div()
                    .flex()
                    .flex_row()
                    .gap(px(6.))
                    .child(
                        btn_secondary_style(div().id("set-pick-dl"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.choose_downloads_dir(cx);
                            }))
                            .child("Выбрать"),
                    )
                    .child(
                        btn_secondary_style(div().id("set-open-dl"))
                            .on_click(cx.listener(move |_, _, _, _| {
                                let _ = std::process::Command::new(r"C:\Windows\explorer.exe")
                                    .arg(&dl_dir_open)
                                    .spawn();
                            }))
                            .child("Открыть"),
                    )
                    .into_any_element(),
            ),
            settings_row(
                icons::DISC,
                "Кэш обложек",
                cover_dir.to_string_lossy().to_string(),
                div()
                    .flex()
                    .flex_row()
                    .gap(px(6.))
                    .child(
                        btn_secondary_style(div().id("set-pick-covers"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.choose_cover_cache_dir(cx);
                            }))
                            .child("Выбрать"),
                    )
                    .child(
                        btn_secondary_style(div().id("set-open-covers"))
                            .on_click(cx.listener(move |_, _, _, _| {
                                let _ = std::process::Command::new(r"C:\Windows\explorer.exe")
                                    .arg(&cover_dir_open)
                                    .spawn();
                            }))
                            .child("Открыть"),
                    )
                    .into_any_element(),
            ),
            settings_row(
                icons::DATABASE,
                "База данных SQLite",
                db_path.to_string_lossy().to_string(),
                div()
                    .flex()
                    .flex_row()
                    .gap(px(6.))
                    .child(
                        btn_secondary_style(div().id("set-pick-db"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.choose_db_dir(cx);
                            }))
                            .child("Выбрать"),
                    )
                    .child(
                        btn_secondary_style(div().id("set-open-db"))
                            .on_click(cx.listener(move |_, _, _, _| {
                                let _ = std::process::Command::new(r"C:\Windows\explorer.exe")
                                    .arg(&db_dir_open)
                                    .spawn();
                            }))
                            .child("Открыть"),
                    )
                    .into_any_element(),
            ),
        ],
    );

    // 7. Blocked artists
    let mut blocked_rows: Vec<gpui::AnyElement> = Vec::new();
    for (i, b) in app.blocked_artists.iter().enumerate() {
        let key = b.artist_key.clone();
        blocked_rows.push(settings_row(
            icons::SHIELD_OFF,
            b.artist_name.clone(),
            "Скрыт из рекомендаций и «Моей волны»",
            btn_secondary_style(div().id(SharedString::from(format!("unblk-{}", i))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.unblock_artist(key.clone(), cx);
                }))
                .child("Вернуть")
                .into_any_element(),
        ));
    }
    let blocked_group = if blocked_rows.is_empty() {
        div()
            .w_full()
            .px(px(16.))
            .py(px(13.))
            .rounded(px(RADIUS_LG))
            .bg(c(SURFACE_1))
            .text_size(px(TYPE_SUB))
            .text_color(c(TEXT_MUTED))
            .child("Скрытых артистов нет")
            .into_any_element()
    } else {
        group_card(
            &format!("Скрытые артисты ({})", blocked_rows.len()),
            None,
            blocked_rows,
        )
        .into_any_element()
    };

    div()
        .flex()
        .flex_col()
        .gap(px(18.))
        .w_full()
        .max_w(px(820.))
        .pb(px(18.))
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .gap(px(10.))
                .pt(px(2.))
                .child(
                    div()
                        .text_size(px(TYPE_PAGE))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(c(WHITE))
                        .child("Настройки"),
                )
                .child(
                    div()
                        .text_size(px(TYPE_CAPTION))
                        .text_color(c(TEXT_MUTED))
                        .child(format!("v{}", CURRENT_VERSION)),
                ),
        )
        .child(playback_group)
        .child(discord_group)
        .child(meta_group)
        .child(updates_group)
        .child(shortcuts_group)
        .child(storage_group)
        .child(blocked_group)
}

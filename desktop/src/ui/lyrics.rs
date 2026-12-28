use crate::icons;
use crate::ui::app::{CosmosApp, LyricsTab, RepeatMode, Route};
use crate::ui::theme::{
    c, format_time, BG_PILL, BG_SIDEBAR, BG_SURFACE, HEART, TEXT_DARK, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY, WHITE,
};
use crate::ui::views::render_track_row;
use crate::vibe::vibe_backdrop_bg;
use gpui::{
    div, img, linear_color_stop, linear_gradient, prelude::*, px, Bounds, Context, FontWeight,
    MouseButton, MouseDownEvent, ObjectFit, Pixels, SharedString,
};
use std::cell::Cell;
use std::rc::Rc;

pub fn parse_lrc(lrc: &str) -> Vec<(f64, String)> {
    use std::cell::RefCell;
    // Fast FNV-1a cache so 180 Hz lyrics rendering never re-parses the entire LRC string!
    let mut h: u64 = 0xcbf29ce484222325;
    for b in lrc.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let len = lrc.len();
    thread_local! {
        static LRC_CACHE: RefCell<(u64, usize, Vec<(f64, String)>)> = RefCell::new((0, 0, Vec::new()));
    }
    LRC_CACHE.with(|cell| {
        let mut c = cell.borrow_mut();
        if c.0 == h && c.1 == len {
            return c.2.clone();
        }
        let parsed = parse_lrc_uncached(lrc);
        c.0 = h;
        c.1 = len;
        c.2 = parsed.clone();
        parsed
    })
}

fn parse_lrc_uncached(lrc: &str) -> Vec<(f64, String)> {
    let mut lines = Vec::new();
    for raw in lrc.lines() {
        let trimmed = raw.trim();
        if let Some(rest) = trimmed.strip_prefix('[') {
            if let Some((ts, text)) = rest.split_once(']') {
                let mut parts = ts.split(':');
                if let (Some(m_s), Some(s_s)) = (parts.next(), parts.next()) {
                    if let (Ok(m), Ok(s)) = (m_s.parse::<f64>(), s_s.parse::<f64>()) {
                        let t = text.trim().to_string();
                        if !t.is_empty() {
                            lines.push((m * 60.0 + s, t));
                        }
                    }
                }
            }
        }
    }
    lines
}

/// Full-screen Track + Synced Lyrics / Similar overlay matching Tauri `LyricsDock.tsx` 1:1.
pub fn render_lyrics_dock(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let snap = app.audio.snapshot();
    let pos = snap.position_sec;
    let dur = if snap.duration_sec > 0.0 {
        snap.duration_sec
    } else {
        app.current_track
            .as_ref()
            .map(|t| t.duration_sec as f64)
            .unwrap_or(0.0)
    };
    let pct = if dur > 0.0 {
        (pos / dur).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    let track = app.current_track.clone();
    let cover_path = track.as_ref().and_then(|t| app.cover_path_for_track(t));
    let liked = track.as_ref().map(|t| app.is_liked(&t.id)).unwrap_or(false);
    let is_offline = track
        .as_ref()
        .map(|t| t.is_local || app.local_path_for_track(&t.id).is_some())
        .unwrap_or(false);
    let dl_prog = track
        .as_ref()
        .and_then(|t| app.download_progress.get(&t.id).copied());
    let seek_bounds: Rc<Cell<Bounds<Pixels>>> = Rc::new(Cell::new(Bounds::default()));
    let sb_down = seek_bounds.clone();
    let sb_canvas = seek_bounds;

    // Left column: big rounded cover + meta + seekbar + transport + soft chips
    let left = div()
        .w(px(360.))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(18.))
        .child(
            div()
                .size(px(296.))
                .rounded(px(20.))
                .overflow_hidden()
                .bg(c(0xffffff10))
                .shadow(vec![gpui::BoxShadow::new(px(0.), px(20.), c(0x00000080))
                    .blur_radius(px(40.))])
                .flex()
                .items_center()
                .justify_center()
                .child(if let Some(p) = cover_path {
                    img(p)
                        .w_full()
                        .h_full()
                        .rounded(px(20.))
                        .object_fit(ObjectFit::Cover)
                        .into_any_element()
                } else {
                    div()
                        .text_size(px(64.))
                        .text_color(c(0xffffff40))
                        .child("♪")
                        .into_any_element()
                }),
        )
        .when_some(track.clone(), |el, t| {
            let t_like = t.clone();
            let t_dl = t.clone();
            let t_block = t.clone();
            let artist_id = t.artist_id.clone();
            el.child(
                div()
                    .w(px(296.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .w_full()
                            .text_size(px(21.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(WHITE))
                            .text_center()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(t.title.clone()),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .justify_center()
                            .overflow_hidden()
                            .child(
                                div()
                                    .id("dock-fs-artist")
                                    .max_w_full()
                                    .text_size(px(14.))
                                    .text_color(c(TEXT_SECONDARY))
                                    .hover(|s| s.text_color(c(WHITE)))
                                    .cursor_pointer()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .when_some(artist_id, |el, aid| {
                                        el.on_click(cx.listener(move |this, _, _, cx| {
                                            this.lyrics_open = false;
                                            this.navigate(Route::Artist(aid.clone()), cx);
                                        }))
                                    })
                                    .child(t.artist.clone()),
                            ),
                    )
                    .when_some(
                        app.mb_current.as_ref().filter(|m| m.track_id == t.id),
                        |el, mb| {
                            let mut parts = Vec::new();
                            if let Some(rel) = mb.release_title.as_deref().filter(|s| !s.is_empty()) {
                                parts.push(rel.to_string());
                            }
                            if let Some(yr) = mb.release_year.as_deref().filter(|s| !s.is_empty()) {
                                parts.push(yr.to_string());
                            }
                            if let Some(lbl) = mb.label.as_deref().filter(|s| !s.is_empty()) {
                                parts.push(lbl.to_string());
                            }
                            if parts.is_empty() {
                                el
                            } else {
                                el.child(
                                    div()
                                        .mt(px(4.))
                                        .px(px(10.))
                                        .py(px(3.))
                                        .rounded_full()
                                        .bg(c(0xffffff12))
                                        .text_size(px(11.))
                                        .text_color(c(TEXT_MUTED))
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .max_w(px(290.))
                                        .child(parts.join(" · ")),
                                )
                            }
                        },
                    ),
            )
            .child(
                div()
                    .w(px(296.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .id("dock-fs-seek")
                            .relative()
                            .w_full()
                            .h(px(18.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                    let b = sb_down.get();
                                    let w = f32::from(b.size.width);
                                    if w > 1.0 && dur > 0.0 {
                                        let frac = (f32::from(ev.position.x - b.origin.x) / w)
                                            .clamp(0.0, 1.0)
                                            as f64;
                                        this.audio.seek(dur * frac);
                                        cx.notify();
                                    }
                                }),
                            )
                            .child(
                                gpui::canvas(
                                    move |b, _, _| {
                                        sb_canvas.set(b);
                                    },
                                    |_, _, _, _| {},
                                )
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .bottom_0(),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(px(4.))
                                    .rounded_full()
                                    .bg(c(0xffffff28))
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .rounded_full()
                                            .bg(c(WHITE))
                                            .w(gpui::relative(pct)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .text_size(px(11.5))
                            .text_color(c(TEXT_MUTED))
                            .child(format_time(pos))
                            .child(format_time(dur)),
                    ),
            )
            .child(
                div()
                    .w(px(296.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(px(16.))
                    .child(
                        div()
                            .id("dock-fs-shuf")
                            .p(px(7.))
                            .rounded_full()
                            .cursor_pointer()
                            .hover(|s| s.bg(c(BG_PILL)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_shuffle(cx);
                            }))
                            .child(icons::icon(
                                icons::SHUFFLE,
                                16.0,
                                if app.shuffle { c(WHITE) } else { c(TEXT_MUTED) },
                            )),
                    )
                    .child(
                        div()
                            .id("dock-fs-prev")
                            .p(px(8.))
                            .rounded_full()
                            .cursor_pointer()
                            .hover(|s| s.bg(c(BG_PILL)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.prev_track(cx);
                            }))
                            .child(icons::icon(icons::SKIP_BACK, 20.0, c(WHITE))),
                    )
                    .child(
                        div()
                            .id("dock-fs-play")
                            .size(px(50.))
                            .rounded_full()
                            .cursor_pointer()
                            .bg(linear_gradient(
                                180.0,
                                linear_color_stop(c(0xffffffff), 0.0),
                                linear_color_stop(c(0xd8dde8ff), 1.0),
                            ))
                            .shadow(vec![gpui::BoxShadow::new(px(0.), px(6.), c(0x00000060))
                                .blur_radius(px(16.))])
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
                                20.0,
                                c(TEXT_DARK),
                            )),
                    )
                    .child(
                        div()
                            .id("dock-fs-next")
                            .p(px(8.))
                            .rounded_full()
                            .cursor_pointer()
                            .hover(|s| s.bg(c(BG_PILL)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.next_track(false, cx);
                            }))
                            .child(icons::icon(icons::SKIP_FORWARD, 20.0, c(WHITE))),
                    )
                    .child(
                        div()
                            .id("dock-fs-rep")
                            .p(px(7.))
                            .rounded_full()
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
                                16.0,
                                if app.repeat_mode != RepeatMode::Off {
                                    c(WHITE)
                                } else {
                                    c(TEXT_MUTED)
                                },
                            )),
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
                            .id("dock-fs-like")
                            .px(px(12.))
                            .py(px(6.))
                            .rounded_full()
                            .cursor_pointer()
                            .bg(if liked { c(0xff4d6d30) } else { c(0xffffff14) })
                            .hover(|s| s.bg(if liked { c(0xff4d6d44) } else { c(0xffffff22) }))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .text_color(if liked { c(HEART) } else { c(TEXT_PRIMARY) })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_like(t_like.clone(), cx);
                            }))
                            .child(icons::icon(
                                if liked {
                                    icons::HEART_FILLED
                                } else {
                                    icons::HEART
                                },
                                13.0,
                                if liked { c(HEART) } else { c(TEXT_PRIMARY) },
                            ))
                            .child(if liked { "В любимых" } else { "Лайк" }),
                    )
                    .when(!t.is_local, |el| {
                        el.child(
                            div()
                                .id("dock-fs-block")
                                .px(px(12.))
                                .py(px(6.))
                                .rounded_full()
                                .cursor_pointer()
                                .bg(c(0xffffff14))
                                .hover(|s| s.bg(c(0xffffff22)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.))
                                .text_size(px(12.))
                                .text_color(c(TEXT_PRIMARY))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.block_artist(t_block.artist.clone(), cx);
                                    this.next_track(false, cx);
                                }))
                                .child(icons::icon(icons::THUMBS_DOWN, 13.0, c(TEXT_SECONDARY)))
                                .child("Скрыть"),
                        )
                    })
                    .when(!is_offline && !t.is_local, |el| {
                        el.child(
                            div()
                                .id("dock-fs-dl")
                                .px(px(12.))
                                .py(px(6.))
                                .rounded_full()
                                .cursor_pointer()
                                .bg(c(0xffffff14))
                                .hover(|s| s.bg(c(0xffffff22)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.))
                                .text_size(px(12.))
                                .text_color(c(TEXT_PRIMARY))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.download_track(t_dl.clone(), cx);
                                }))
                                .child(icons::icon(icons::DOWNLOAD, 13.0, c(TEXT_SECONDARY)))
                                .child(if let Some(p) = dl_prog {
                                    format!("{}%", (p * 100.0).round() as u32)
                                } else {
                                    "MP3".to_string()
                                }),
                        )
                    }),
            )
        });

    let tab_bar = div()
        .flex()
        .flex_row()
        .gap(px(8.))
        .child(
            div()
                .id("dock-tab-lyr")
                .px(px(16.))
                .py(px(7.))
                .rounded_full()
                .cursor_pointer()
                .bg(if app.lyrics_tab == LyricsTab::Lyrics {
                    c(WHITE)
                } else {
                    c(0xffffff14)
                })
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if app.lyrics_tab == LyricsTab::Lyrics {
                    c(TEXT_DARK)
                } else {
                    c(TEXT_SECONDARY)
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.lyrics_tab = LyricsTab::Lyrics;
                    cx.notify();
                }))
                .child("Текст"),
        )
        .child(
            div()
                .id("dock-tab-sim")
                .px(px(16.))
                .py(px(7.))
                .rounded_full()
                .cursor_pointer()
                .bg(if app.lyrics_tab == LyricsTab::Similar {
                    c(WHITE)
                } else {
                    c(0xffffff14)
                })
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if app.lyrics_tab == LyricsTab::Similar {
                    c(TEXT_DARK)
                } else {
                    c(TEXT_SECONDARY)
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.lyrics_tab = LyricsTab::Similar;
                    cx.notify();
                }))
                .child("Похожие"),
        );

    let mut auto_scroll_active_idx: Option<usize> = None;
    let right_is_synced = app.lyrics_tab == LyricsTab::Lyrics
        && !app.lyrics_loading
        && app
            .lyrics_result
            .as_ref()
            .and_then(|r| r.synced_lyrics.as_ref())
            .is_some();

    let right_scroll = if right_is_synced {
        let parsed = parse_lrc(
            app.lyrics_result
                .as_ref()
                .unwrap()
                .synced_lyrics
                .as_deref()
                .unwrap_or(""),
        );
        let active_idx = parsed
            .iter()
            .rposition(|(t, _)| *t <= pos + 0.25)
            .unwrap_or(0);
        auto_scroll_active_idx = Some(active_idx);

        // Smoothly glide scroll offset so the active line stays near 40% from viewport top!
        let user_scrolling = app
            .lyrics_user_scroll_until
            .get()
            .map(|until| std::time::Instant::now() < until)
            .unwrap_or(false);
        if !user_scrolling {
            let vp = app.lyrics_scroll.bounds();
            let vp_h: f32 = vp.size.height.into();
            if vp_h > 40.0 {
                if let Some(item_b) = app.lyrics_scroll.bounds_for_item(active_idx) {
                    // `child_bounds` in GPUI ScrollHandle are unshifted content coordinates
                    // (screen_y = item_b.origin.y + offset.y), where `offset.y <= 0` scrolls down.
                    let item_mid_content =
                        f32::from(item_b.origin.y) + f32::from(item_b.size.height) * 0.5;
                    let target_mid_screen = f32::from(vp.origin.y) + vp_h * 0.40;
                    let cur = app.lyrics_scroll.offset();
                    let cur_y: f32 = cur.y.into();
                    let max_y: f32 = app.lyrics_scroll.max_offset().y.into();
                    let desired_y = (target_mid_screen - item_mid_content).clamp(-max_y.max(0.0), 0.0);
                    let diff = desired_y - cur_y;
                    if diff.abs() > 0.75 {
                        // Fast smooth glide on track/seek jumps, calm silky drift on next line
                        let k = if diff.abs() > 260.0 { 0.35 } else { 0.14 };
                        app.lyrics_scroll
                            .set_offset(gpui::point(cur.x, px(cur_y + diff * k)));
                    }
                }
            }
        }

        let pause_flag = app.lyrics_user_scroll_until.clone();
        let mut sc = div()
            .id("dock-lyrics-scroll")
            .track_scroll(&app.lyrics_scroll)
            .flex_1()
            .w_full()
            .overflow_y_scroll()
            .pr(px(12.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .pt(px(120.))
            .pb(px(220.))
            .on_scroll_wheel(move |_, _, _| {
                pause_flag.set(Some(std::time::Instant::now() + std::time::Duration::from_secs(4)));
            });

        for (i, (ts, line)) in parsed.into_iter().enumerate() {
            let is_active = i == active_idx;
            let is_past = i < active_idx;
            let pause_clear = app.lyrics_user_scroll_until.clone();
            sc = sc.child(
                div()
                    .id(SharedString::from(format!("dock-lrc-{}", i)))
                    .cursor_pointer()
                    .px(px(10.))
                    .py(px(4.))
                    .rounded(px(10.))
                    .hover(|s| s.bg(c(0xffffff10)))
                    .text_size(if is_active { px(26.) } else { px(20.) })
                    .line_height(if is_active { px(34.) } else { px(28.) })
                    .font_weight(if is_active {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if is_active {
                        c(WHITE)
                    } else if is_past {
                        c(0xffffff60)
                    } else {
                        c(0xffffff9e)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        pause_clear.set(None);
                        this.audio.seek(ts);
                        cx.notify();
                    }))
                    .child(line),
            );
        }
        let _ = auto_scroll_active_idx;
        sc.into_any_element()
    } else {
        let right_body = match app.lyrics_tab {
            LyricsTab::Lyrics => {
                if app.lyrics_loading {
                    div()
                        .pt(px(40.))
                        .text_size(px(16.))
                        .text_color(c(TEXT_MUTED))
                        .child("Ищем текст...")
                        .into_any_element()
                } else if let Some(plain) = app
                    .lyrics_result
                    .as_ref()
                    .and_then(|r| r.plain_lyrics.as_ref())
                {
                    div()
                        .py(px(16.))
                        .text_size(px(18.))
                        .line_height(px(30.))
                        .text_color(c(0xffffffd8))
                        .child(plain.clone())
                        .into_any_element()
                } else {
                    div()
                        .pt(px(40.))
                        .text_size(px(16.))
                        .text_color(c(TEXT_MUTED))
                        .child("Текст не найден")
                        .into_any_element()
                }
            }
            LyricsTab::Similar => {
                if app.similar_loading {
                    div()
                        .pt(px(40.))
                        .text_size(px(15.))
                        .text_color(c(TEXT_MUTED))
                        .child("Подбираем похожие...")
                        .into_any_element()
                } else if app.similar_tracks.is_empty() {
                    div()
                        .pt(px(40.))
                        .text_size(px(15.))
                        .text_color(c(TEXT_MUTED))
                        .child("Похожих треков пока нет")
                        .into_any_element()
                } else {
                    let mut rows = div().flex().flex_col().gap(px(2.)).w_full().py(px(8.));
                    let list_arc = std::sync::Arc::new(app.similar_tracks.clone());
                    for (i, t) in list_arc.iter().enumerate() {
                        rows = rows.child(render_track_row(app, t, i, std::sync::Arc::clone(&list_arc), false, "dsim", cx));
                    }
                    rows.into_any_element()
                }
            }
        };
        div()
            .id("dock-lyrics-scroll")
            .track_scroll(&app.lyrics_scroll)
            .flex_1()
            .w_full()
            .overflow_y_scroll()
            .pr(px(12.))
            .child(right_body)
            .into_any_element()
    };

    let right = div()
        .flex_1()
        .h_full()
        .flex()
        .flex_col()
        .gap(px(14.))
        .overflow_hidden()
        .child(tab_bar)
        .child(right_scroll);

    div()
        .id("lyrics-dock-overlay")
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .occlude()
        .bg(vibe_backdrop_bg())
        .child(
            div()
                .size_full()
                .bg(c(0x06080dd4))
                .flex()
                .flex_col()
                .p(px(28.))
                .gap(px(12.))
                // Top-right close button (Esc also closes)
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .child(
                            div()
                                .id("btn-close-dock-fs")
                                .size(px(36.))
                                .rounded_full()
                                .cursor_pointer()
                                .bg(c(0xffffff16))
                                .hover(|s| s.bg(c(0xffffff28)))
                                .flex()
                                .items_center()
                                .justify_center()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.lyrics_open = false;
                                    cx.notify();
                                }))
                                .child(icons::icon(icons::X_ICON, 17.0, c(WHITE))),
                        ),
                )
                // Exact Tauri 2-column grid
                .child(
                    div()
                        .flex_1()
                        .w_full()
                        .max_w(px(1160.))
                        .mx_auto()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(48.))
                        .overflow_hidden()
                        .child(left)
                        .child(right),
                ),
        )
}

#[allow(dead_code)]
pub fn render_lyrics_panel(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let pos = app.audio.snapshot().position_sec;

    let tab_bar = div()
        .flex()
        .flex_row()
        .gap(px(6.))
        .child(
            div()
                .id("lyr-tab-text")
                .px(px(13.))
                .py(px(6.))
                .rounded_full()
                .cursor_pointer()
                .bg(if app.lyrics_tab == LyricsTab::Lyrics {
                    c(WHITE)
                } else {
                    c(BG_SURFACE)
                })
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if app.lyrics_tab == LyricsTab::Lyrics {
                    c(TEXT_DARK)
                } else {
                    c(TEXT_SECONDARY)
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.lyrics_tab = LyricsTab::Lyrics;
                    cx.notify();
                }))
                .child("Текст"),
        )
        .child(
            div()
                .id("lyr-tab-sim")
                .px(px(13.))
                .py(px(6.))
                .rounded_full()
                .cursor_pointer()
                .bg(if app.lyrics_tab == LyricsTab::Similar {
                    c(WHITE)
                } else {
                    c(BG_SURFACE)
                })
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if app.lyrics_tab == LyricsTab::Similar {
                    c(TEXT_DARK)
                } else {
                    c(TEXT_SECONDARY)
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.lyrics_tab = LyricsTab::Similar;
                    cx.notify();
                }))
                .child("Похожие"),
        );

    let body = match app.lyrics_tab {
        LyricsTab::Lyrics => {
            if app.lyrics_loading {
                div()
                    .text_size(px(13.))
                    .text_color(c(TEXT_MUTED))
                    .child("Ищем текст...")
                    .into_any_element()
            } else if let Some(res) = &app.lyrics_result {
                if let Some(synced) = &res.synced_lyrics {
                    let parsed = parse_lrc(synced);
                    let active_idx = parsed
                        .iter()
                        .rposition(|(t, _)| *t <= pos + 0.25)
                        .unwrap_or(0);
                    let mut list = div().flex().flex_col().gap(px(10.));
                    for (i, (ts, line)) in parsed.into_iter().enumerate() {
                        let is_active = i == active_idx;
                        list = list.child(
                            div()
                                .id(SharedString::from(format!("lrc-{}", i)))
                                .cursor_pointer()
                                .px(px(6.))
                                .py(px(3.))
                                .rounded(px(6.))
                                .hover(|s| s.bg(c(BG_PILL)))
                                .text_size(px(15.))
                                .font_weight(if is_active {
                                    FontWeight::BOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(if is_active {
                                    c(WHITE)
                                } else if i < active_idx {
                                    c(TEXT_MUTED)
                                } else {
                                    c(TEXT_SECONDARY)
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.audio.seek(ts);
                                    cx.notify();
                                }))
                                .child(line),
                        );
                    }
                    list.into_any_element()
                } else if let Some(plain) = &res.plain_lyrics {
                    div()
                        .text_size(px(14.))
                        .text_color(c(TEXT_SECONDARY))
                        .child(plain.clone())
                        .into_any_element()
                } else {
                    div()
                        .text_size(px(13.))
                        .text_color(c(TEXT_MUTED))
                        .child("Текст не найден")
                        .into_any_element()
                }
            } else {
                div()
                    .text_size(px(13.))
                    .text_color(c(TEXT_MUTED))
                    .child("Текст не найден")
                    .into_any_element()
            }
        }
        LyricsTab::Similar => {
            if app.similar_loading {
                div()
                    .text_size(px(13.))
                    .text_color(c(TEXT_MUTED))
                    .child("Подбираем похожие...")
                    .into_any_element()
            } else if app.similar_tracks.is_empty() {
                div()
                    .text_size(px(13.))
                    .text_color(c(TEXT_MUTED))
                    .child("Похожие треки пока не найдены")
                    .into_any_element()
            } else {
                let mut rows = div().flex().flex_col().gap(px(2.)).w_full();
                let list_arc = std::sync::Arc::new(app.similar_tracks.clone());
                for (i, t) in list_arc.iter().enumerate() {
                    rows = rows.child(render_track_row(app, t, i, std::sync::Arc::clone(&list_arc), false, "sim", cx));
                }
                rows.into_any_element()
            }
        }
    };

    div()
        .w(px(330.))
        .flex_shrink_0()
        .h_full()
        .bg(c(BG_SIDEBAR))
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(tab_bar)
                .child(
                    div()
                        .id("btn-close-lyrics")
                        .cursor_pointer()
                        .p(px(6.))
                        .rounded(px(8.))
                        .hover(|s| s.bg(c(BG_PILL)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.lyrics_open = false;
                            cx.notify();
                        }))
                        .child(icons::icon(icons::X_ICON, 15.0, c(TEXT_MUTED))),
                ),
        )
        .child(
            div()
                .id("lyrics-scroll")
                .flex_1()
                .overflow_y_scroll()
                .child(body),
        )
}

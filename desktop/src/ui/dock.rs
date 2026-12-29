use crate::audio::AudioEngine;
use crate::icons;
use crate::ui::lyrics::parse_lrc;
use crate::ui::theme::{c, format_time, HEART, TEXT_DARK, TEXT_MUTED, TEXT_SECONDARY, WHITE};
use gpui::{
    div, img, linear_color_stop, linear_gradient, prelude::*, px, Bounds, Context, FontWeight,
    MouseButton, MouseDownEvent, ObjectFit, Pixels, Window,
};
use parking_lot::Mutex;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Default)]
pub struct DockSnapshot {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub cover_path: Option<PathBuf>,
    pub liked: bool,
    pub synced_lyrics: Option<String>,
    pub accent_rgb: [f32; 3],
}

#[derive(Debug, Clone, Copy)]
pub enum DockCmd {
    TogglePlay,
    Next,
    Prev,
    ToggleLike,
    Seek(f64),
    ExpandMain,
    CloseDock,
    Quit,
}

/// Exact Tauri `TrayDock.tsx` 272×272 square tray mini-player:
/// - Full-bleed album cover background inside a crisp dark rounded square (zero white corners!)
/// - Idle: 3-line centered synced lyrics (or clean title + artist) + hairline bottom progress
/// - Hover: frosted overlay with Open, Close, Quit, Like, Prev, Play/Pause, Next, and seekbar!
pub struct DockWindowView {
    pub shared: Arc<Mutex<DockSnapshot>>,
    pub audio: Arc<AudioEngine>,
    pub cmd_tx: async_channel::Sender<DockCmd>,
    pub hovered: bool,
    pub seek_bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl DockWindowView {
    pub fn new(
        shared: Arc<Mutex<DockSnapshot>>,
        audio: Arc<AudioEngine>,
        cmd_tx: async_channel::Sender<DockCmd>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            let keep = this.update(cx, |_, cx| {
                cx.notify();
            });
            if keep.is_err() {
                break;
            }
        })
        .detach();

        Self {
            shared,
            audio,
            cmd_tx,
            hovered: false,
            seek_bounds: Rc::new(Cell::new(Bounds::default())),
        }
    }

    fn lyric_window(snap: &DockSnapshot, pos_sec: f64) -> Option<(String, String, String)> {
        let lrc = snap.synced_lyrics.as_deref()?;
        let lines = parse_lrc(lrc);
        if lines.is_empty() {
            return None;
        }
        let idx = lines
            .iter()
            .rposition(|(t, _)| *t <= pos_sec + 0.25)
            .unwrap_or(0);
        let prev = if idx > 0 {
            lines[idx - 1].1.clone()
        } else {
            String::new()
        };
        let cur = lines[idx].1.clone();
        let next = if idx + 1 < lines.len() {
            lines[idx + 1].1.clone()
        } else {
            String::new()
        };
        Some((prev, cur, next))
    }
}

impl Render for DockWindowView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = self.shared.lock().clone();
        let audio = self.audio.snapshot();
        let title = snap.title.clone().unwrap_or_else(|| "Cosmos".to_string());
        let artist = snap
            .artist
            .clone()
            .unwrap_or_else(|| "Ничего не играет".to_string());
        let lyrics_tri = Self::lyric_window(&snap, audio.position_sec);

        let dur = audio.duration_sec.max(1.0);
        let pct = if audio.duration_sec > 0.0 {
            (audio.position_sec / dur).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };

        let tx_prev = self.cmd_tx.clone();
        let tx_play = self.cmd_tx.clone();
        let tx_next = self.cmd_tx.clone();
        let tx_like = self.cmd_tx.clone();
        let tx_exp = self.cmd_tx.clone();
        let tx_cls = self.cmd_tx.clone();
        let tx_quit = self.cmd_tx.clone();
        let tx_seek = self.cmd_tx.clone();
        let sb_ref = self.seek_bounds.clone();

        let cover_bg = if let Some(p) = snap.cover_path.clone() {
            img(p)
                .w_full()
                .h_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element()
        } else {
            let r = (snap.accent_rgb[0].clamp(0.0, 1.0) * 65.0) as u32;
            let g = (snap.accent_rgb[1].clamp(0.0, 1.0) * 65.0) as u32;
            let b = (snap.accent_rgb[2].clamp(0.0, 1.0) * 65.0) as u32;
            let glow = (r << 24) | (g << 16) | (b << 8) | 0xff;
            div()
                .size_full()
                .bg(linear_gradient(
                    135.0,
                    linear_color_stop(c(0x0d1016ff), 0.0),
                    linear_color_stop(c(glow), 1.0),
                ))
                .flex()
                .items_center()
                .justify_center()
                .child(icons::cosmos_logo_animated(56.0, c(0xffffff28)))
                .into_any_element()
        };

        div()
            .id("tray-dock-root")
            .relative()
            .size_full()
            .rounded(px(16.))
            .overflow_hidden()
            .bg(c(0x0b0d12ff))
            .font_family("Inter Cosmos")
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if this.hovered != *hovered {
                    this.hovered = *hovered;
                    cx.notify();
                }
            }))
            // Full-bleed album cover background
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .child(cover_bg),
            )
            // IDLE layer: 3-line synced lyrics scrim or clean bottom title/artist gradient
            .when(!self.hovered, |el| {
                if let Some((prev, cur, next)) = lyrics_tri {
                    el.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .bg(c(0x06080cb8))
                            .p(px(16.))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .child(div().h(px(4.)))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(8.))
                                    .when(!prev.is_empty(), |box_el| {
                                        box_el.child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(c(0xffffff7a))
                                                .text_center()
                                                .child(prev),
                                        )
                                    })
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(c(WHITE))
                                            .text_center()
                                            .child(cur),
                                    )
                                    .when(!next.is_empty(), |box_el| {
                                        box_el.child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(c(0xffffff7a))
                                                .text_center()
                                                .child(next),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(c(0xffffffa8))
                                    .text_center()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(title.clone()),
                            ),
                    )
                } else {
                    el.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .bg(linear_gradient(
                                180.0,
                                linear_color_stop(c(0x00000022), 0.0),
                                linear_color_stop(c(0x05070be6), 1.0),
                            ))
                            .p(px(16.))
                            .flex()
                            .flex_col()
                            .justify_end()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(WHITE))
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(c(0xffffffb8))
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(artist.clone()),
                            ),
                    )
                }
            })
            // Subtle hairline bottom progress even when idle
            .when(!self.hovered, |el| {
                el.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(px(3.))
                        .bg(c(0xffffff24))
                        .child(div().h_full().bg(c(WHITE)).w(gpui::relative(pct))),
                )
            })
            // HOVER layer: frosted dark controls overlay (exact Tauri TrayDock.tsx)
            .when(self.hovered, |el| {
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .bg(c(0x07090ec9))
                        .p(px(14.))
                        .flex()
                        .flex_col()
                        .justify_between()
                        // Top: meta + Open / Close / Quit
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_start()
                                .justify_between()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .flex_1()
                                        .overflow_hidden()
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .text_size(px(13.5))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(c(WHITE))
                                                .whitespace_nowrap()
                                                .text_ellipsis()
                                                .child(title),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(c(TEXT_SECONDARY))
                                                .whitespace_nowrap()
                                                .text_ellipsis()
                                                .child(artist),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .id("dock-expand")
                                                .p(px(5.))
                                                .rounded(px(7.))
                                                .hover(|s| s.bg(c(0xffffff20)))
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |_, _, _, _| {
                                                    let _ = tx_exp.try_send(DockCmd::ExpandMain);
                                                }))
                                                .child(icons::icon(icons::MAXIMIZE_2, 13.0, c(WHITE))),
                                        )
                                        .child(
                                            div()
                                                .id("dock-hide")
                                                .p(px(5.))
                                                .rounded(px(7.))
                                                .hover(|s| s.bg(c(0xffffff20)))
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |_, _, _, _| {
                                                    let _ = tx_cls.try_send(DockCmd::CloseDock);
                                                }))
                                                .child(icons::icon(icons::X_ICON, 13.0, c(TEXT_SECONDARY))),
                                        )
                                        .child(
                                            div()
                                                .id("dock-quit")
                                                .px(px(6.))
                                                .py(px(4.))
                                                .rounded(px(7.))
                                                .hover(|s| s.bg(c(0xff5b7740)))
                                                .cursor_pointer()
                                                .text_size(px(10.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(c(0xff8fa3ff))
                                                .on_click(cx.listener(move |_, _, _, _| {
                                                    let _ = tx_quit.try_send(DockCmd::Quit);
                                                }))
                                                .child("Выход"),
                                        ),
                                ),
                        )
                        // Center: Like / Prev / Play-Pause / Next
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_center()
                                .gap(px(14.))
                                .child(
                                    div()
                                        .id("dock-like")
                                        .p(px(6.))
                                        .rounded_full()
                                        .hover(|s| s.bg(c(0xffffff1a)))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |_, _, _, _| {
                                            let _ = tx_like.try_send(DockCmd::ToggleLike);
                                        }))
                                        .child(icons::icon(
                                            if snap.liked { icons::HEART_FILLED } else { icons::HEART },
                                            16.0,
                                            if snap.liked { c(HEART) } else { c(TEXT_SECONDARY) },
                                        )),
                                )
                                .child(
                                    div()
                                        .id("dock-prev")
                                        .p(px(6.))
                                        .rounded_full()
                                        .hover(|s| s.bg(c(0xffffff1a)))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |_, _, _, _| {
                                            let _ = tx_prev.try_send(DockCmd::Prev);
                                        }))
                                        .child(icons::icon(icons::SKIP_BACK, 19.0, c(WHITE))),
                                )
                                .child(
                                    div()
                                        .id("dock-play")
                                        .size(px(40.))
                                        .rounded_full()
                                        .bg(c(WHITE))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .on_click(cx.listener(move |_, _, _, _| {
                                            let _ = tx_play.try_send(DockCmd::TogglePlay);
                                        }))
                                        .child(icons::icon(
                                            if audio.is_playing { icons::PAUSE } else { icons::PLAY },
                                            17.0,
                                            c(TEXT_DARK),
                                        )),
                                )
                                .child(
                                    div()
                                        .id("dock-next")
                                        .p(px(6.))
                                        .rounded_full()
                                        .hover(|s| s.bg(c(0xffffff1a)))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |_, _, _, _| {
                                            let _ = tx_next.try_send(DockCmd::Next);
                                        }))
                                        .child(icons::icon(icons::SKIP_FORWARD, 19.0, c(WHITE))),
                                ),
                        )
                        // Bottom: interactive seekbar + times
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(5.))
                                .child(
                                    div()
                                        .id("dock-seek-track")
                                        .relative()
                                        .w_full()
                                        .h(px(14.))
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |_, ev: &MouseDownEvent, _, _| {
                                                let b = sb_ref.get();
                                                let w = f32::from(b.size.width);
                                                if w > 1.0 && audio.duration_sec > 0.0 {
                                                    let x = f32::from(ev.position.x - b.origin.x);
                                                    let frac = (x / w).clamp(0.0, 1.0) as f64;
                                                    let _ = tx_seek.try_send(DockCmd::Seek(
                                                        audio.duration_sec * frac,
                                                    ));
                                                }
                                            }),
                                        )
                                        .child(
                                            gpui::canvas(
                                                {
                                                    let sb = self.seek_bounds.clone();
                                                    move |b, _, _| {
                                                        sb.set(b);
                                                    }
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
                                                .bg(c(0xffffff30))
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
                                        .text_size(px(10.5))
                                        .text_color(c(TEXT_MUTED))
                                        .child(format_time(audio.position_sec))
                                        .child(format_time(audio.duration_sec)),
                                ),
                        ),
                )
            })
    }
}

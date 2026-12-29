use crate::icons;
use crate::images::{hero_url, thumb_url};
use crate::ui::app::{CosmosApp, Route};
use crate::ui::theme::{
    c, BG_CARD, BG_CARD_HOVER, TEXT_DARK, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, WHITE,
};
use crate::vibe::{vibe_hero_bg, VibeStyle};
use gpui::{
    div, img, linear_color_stop, linear_gradient, prelude::*, px, Context, FontWeight, ObjectFit,
    SharedString,
};

fn style_icon(style: VibeStyle) -> &'static [u8] {
    match style {
        VibeStyle::Silk => icons::WIND,
        VibeStyle::Caustics => icons::WAVES,
        VibeStyle::Aurora => icons::SPARKLES,
        VibeStyle::Mercury => icons::DROPLET,
        VibeStyle::Nebula => icons::CLOUD_FOG,
        VibeStyle::Drift => icons::INFINITY,
    }
}

pub fn render_home(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let audio_snap = app.audio.snapshot();
    let wave_playing = app.my_wave_active && (audio_snap.is_playing || audio_snap.is_loading);

    // 1. Bottom-right circular style pills capsule matching exact screenshot order & active white ring
    let mut style_switcher = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(5.))
        .p(px(4.))
        .rounded_full()
        .bg(c(0x0000005e));

    for st in VibeStyle::ALL {
        let active = app.vibe_style == st;
        style_switcher = style_switcher.child(
            div()
                .id(SharedString::from(format!("vibe-st-{}", st.as_str())))
                .size(px(32.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(if active { c(0xffffff2e) } else { c(0xffffff0f) })
                .when(active, |el| {
                    el.border(px(1.5)).border_color(c(0xffffffd9))
                })
                .hover(|s| {
                    s.bg(if active { c(0xffffff36) } else { c(0xffffff24) })
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_vibe_style(st, window, cx);
                }))
                .child(icons::icon(
                    style_icon(st),
                    15.0,
                    if active { c(WHITE) } else { c(0xffffffa8) },
                )),
        );
    }

    // 2. Exact 228px rounded(RADIUS_XL) «Моя волна» Hero card with native 180 Hz HLSL shader & soft drop shadow
    let hero = div()
        .relative()
        .w_full()
        .h(px(228.))
        .rounded(px(crate::ui::theme::RADIUS_XL))
        .overflow_hidden()
        .bg(vibe_hero_bg())
        .shadow(vec![gpui::BoxShadow::new(px(0.), px(10.), c(0x00000048))
            .blur_radius(px(24.))
            .spread_radius(px(-4.))])
        // Left-aligned huge title + crisp white Play pill button
        .child(
            div()
                .relative()
                .size_full()
                .px(px(34.))
                .py(px(32.))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(18.))
                .child(
                    div()
                        .text_size(px(48.))
                        .line_height(px(50.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(c(0xffffffff))
                        .child("Моя волна"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .child(
                            div()
                                .id("btn-my-wave")
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.))
                                .px(px(22.))
                                .py(px(10.))
                                .rounded_full()
                                .cursor_pointer()
                                .bg(c(WHITE))
                                .hover(|s| s.opacity(0.90))
                                .text_size(px(14.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(TEXT_DARK))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_my_wave(cx);
                                }))
                                .child(icons::icon(
                                    if wave_playing { icons::PAUSE } else { icons::PLAY },
                                    14.0,
                                    c(TEXT_DARK),
                                ))
                                .child(if app.wave_loading {
                                    "Загрузка..."
                                } else if wave_playing {
                                    "Пауза"
                                } else {
                                    "Слушать"
                                }),
                        ),
                ),
        )
        // Bottom-right circular style pills
        .child(
            div()
                .absolute()
                .right(px(20.))
                .bottom(px(16.))
                .child(style_switcher),
        );

    let mut content = div()
        .flex()
        .flex_col()
        .gap(px(22.))
        .w_full()
        .child(hero);

    // 3. «Собрано для тебя» — exact 5-column responsive grid with matte Refresh button
    let collections_header = |loading: bool, cx: &mut Context<CosmosApp>| {
        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(crate::ui::theme::TYPE_SECTION))
                    .font_weight(FontWeight::BOLD)
                    .text_color(c(TEXT_PRIMARY))
                    .child("Собрано для тебя"),
            )
            .child(
                crate::ui::theme::btn_secondary_style(div().id("home-refresh-collections"))
                    .px(px(12.))
                    .py(px(5.5))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_home_feed(cx);
                    }))
                    .child(icons::icon(icons::REFRESH, 12.5, c(TEXT_SECONDARY)))
                    .child(if loading { "Обновление..." } else { "Обновить" }),
            )
    };

    if app.home_loading && app.home_feed.is_none() {
        let mut skel = div().grid().grid_cols(5).gap(px(14.)).w_full();
        for _ in 0..5 {
            skel = skel.child(
                div()
                    .h(px(220.))
                    .rounded(px(crate::ui::theme::RADIUS_LG))
                    .bg(c(crate::ui::theme::SURFACE_1)),
            );
        }
        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(collections_header(true, cx))
                .child(skel),
        );
    }

    if let Some(feed) = &app.home_feed {
        if feed.collections.is_empty() {
            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(collections_header(app.home_loading, cx))
                    .child(
                        div()
                            .w_full()
                            .p(px(18.))
                            .rounded(px(crate::ui::theme::RADIUS_LG))
                            .bg(c(crate::ui::theme::SURFACE_2))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(c(TEXT_MUTED))
                                    .child(if app.home_loading {
                                        "Загружаем подборки и альбомы..."
                                    } else {
                                        "Не удалось загрузить подборки — попробуй обновить"
                                    }),
                            )
                            .child(
                                crate::ui::theme::btn_primary_style(div().id("home-retry-cols"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_home_feed(cx);
                                    }))
                                    .child(icons::icon(icons::REFRESH, 12.0, c(TEXT_DARK)))
                                    .child("Повторить"),
                            ),
                    ),
            );
        } else {
            let mut grid = div().grid().grid_cols(5).gap(px(14.)).w_full();

            for (idx, col) in feed.collections.iter().enumerate() {
                let cover_path = col
                    .cover_url
                    .as_deref()
                    .or_else(|| col.tracks.first().and_then(|t| t.cover_url.as_deref()))
                    .map(hero_url)
                    .and_then(|u| app.images.path_if_cached(&u));

                let card = div()
                    .id(SharedString::from(format!("home-col-{}", idx)))
                    .p(px(9.))
                    .rounded(px(crate::ui::theme::RADIUS_LG))
                    .bg(c(BG_CARD))
                    .hover(|s| s.bg(c(BG_CARD_HOVER)))
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .gap(px(9.))
                    .overflow_hidden()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.navigate(Route::Collection(idx), cx);
                    }))
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .aspect_square()
                            .rounded(px(crate::ui::theme::RADIUS_MD))
                            .overflow_hidden()
                            .bg(c(crate::ui::theme::SURFACE_2))
                            .child(if let Some(path) = cover_path {
                                img(path)
                                    .w_full()
                                    .h_full()
                                    .rounded(px(crate::ui::theme::RADIUS_MD))
                                    .object_fit(ObjectFit::Cover)
                                    .into_any_element()
                            } else {
                                div()
                                    .size_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(26.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(TEXT_MUTED))
                                    .child("♪")
                                    .into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(c(TEXT_PRIMARY))
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(col.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(c(TEXT_MUTED))
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(col.subtitle.clone()),
                            ),
                    );
                grid = grid.child(card);
            }

            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(collections_header(app.home_loading, cx))
                    .child(grid),
            );
        }

        // 4. «Недавнее и любимое» — exact 2-column compact row grid from HomeView.tsx
        if !feed.recent_and_liked.is_empty() {
            let mut grid = div().grid().grid_cols(2).gap(px(8.)).w_full();
            let list_arc = std::sync::Arc::new(feed.recent_and_liked.clone());
            for (idx, t) in list_arc.iter().enumerate() {
                let active = app
                    .current_track
                    .as_ref()
                    .map(|ct| ct.id == t.id)
                    .unwrap_or(false);
                let liked = app.is_liked(&t.id);
                let cov = t
                    .cover_url
                    .as_deref()
                    .map(thumb_url)
                    .and_then(|u| app.images.path_if_cached(&u));
                let t_play = t.clone();
                let t_like = t.clone();
                let q = std::sync::Arc::clone(&list_arc);

                grid = grid.child(
                    div()
                        .id(SharedString::from(format!("home-rec-{}", idx)))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(12.))
                        .px(px(10.))
                        .py(px(7.))
                        .rounded(px(crate::ui::theme::RADIUS_MD))
                        .bg(if active {
                            c(crate::ui::theme::SURFACE_3)
                        } else {
                            c(crate::ui::theme::SURFACE_1)
                        })
                        .hover(|s| s.bg(c(crate::ui::theme::SURFACE_3)))
                        .cursor_pointer()
                        .overflow_hidden()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.play_from_queue_at(
                                t_play.clone(),
                                (*q).clone(),
                                Some(idx),
                                false,
                                cx,
                            );
                        }))
                        .child(
                            div()
                                .size(px(44.))
                                .rounded(px(8.))
                                .overflow_hidden()
                                .flex_shrink_0()
                                .bg(c(0xffffff10))
                                .child(if let Some(p) = cov {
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
                                        .text_size(px(13.))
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
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c(TEXT_PRIMARY))
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(t.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(c(TEXT_SECONDARY))
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(t.artist.clone()),
                                ),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("home-rec-lk-{}", idx)))
                                .p(px(6.))
                                .rounded(px(8.))
                                .hover(|s| s.bg(c(0xffffff14)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.toggle_like(t_like.clone(), cx);
                                }))
                                .child(icons::icon(
                                    if liked { icons::HEART_FILLED } else { icons::HEART },
                                    15.0,
                                    if liked { c(0xff5b77ff) } else { c(TEXT_MUTED) },
                                )),
                        ),
                );
            }

            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(
                        div()
                            .id("home-rec-hdr")
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.navigate(Route::Search, cx);
                            }))
                            .child(
                                div()
                                    .text_size(px(19.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(TEXT_PRIMARY))
                                    .child("Недавнее и любимое"),
                            )
                            .child(icons::icon(icons::CHEVRON_RIGHT, 17.0, c(TEXT_SECONDARY))),
                    )
                    .child(grid),
            );
        }
    }

    content
}

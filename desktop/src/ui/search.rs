use crate::backend::models::{AlbumSummary, ArtistSummary, Track};
use crate::icons;
use crate::images::hero_url;
use crate::ui::app::{CosmosApp, Route, SearchSort, SearchTab};
use crate::ui::theme::{
    c, format_plays, BG_SURFACE, BG_SURFACE_HOVER, TEXT_DARK, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY, WHITE,
};
use crate::ui::views::render_track_row;
use gpui::{div, img, prelude::*, px, Context, FontWeight, ObjectFit, SharedString};

const QUICK_TAGS: [&str; 8] = [
    "Friendly Thug 52",
    "ALBLAK 52",
    "SALUKI",
    "Baby Melo",
    "Lil Tracy",
    "Viperr",
    "Kai Angel",
    "9mice",
];

fn sort_tracks(tracks: &mut [Track], sort: SearchSort) {
    match sort {
        SearchSort::Relevance => {}
        SearchSort::Popular => {
            tracks.sort_by(|a, b| b.playback_count.unwrap_or(0).cmp(&a.playback_count.unwrap_or(0)));
        }
        SearchSort::Newest => {
            tracks.sort_by(|a, b| {
                let da = a.created_at.as_deref().unwrap_or("");
                let db = b.created_at.as_deref().unwrap_or("");
                db.cmp(da)
            });
        }
        SearchSort::Oldest => {
            tracks.sort_by(|a, b| {
                let da = a.created_at.as_deref().unwrap_or("9999");
                let db = b.created_at.as_deref().unwrap_or("9999");
                da.cmp(db)
            });
        }
    }
}

fn sort_artists(artists: &mut [ArtistSummary], sort: SearchSort) {
    if sort == SearchSort::Popular {
        artists.sort_by(|a, b| b.followers_count.cmp(&a.followers_count));
    }
}

fn sort_collections(items: &mut [AlbumSummary], sort: SearchSort) {
    match sort {
        SearchSort::Relevance => {}
        SearchSort::Popular => {
            items.sort_by(|a, b| b.track_count.cmp(&a.track_count));
        }
        SearchSort::Newest => {
            items.sort_by(|a, b| {
                let da = a.release_date.as_deref().unwrap_or("");
                let db = b.release_date.as_deref().unwrap_or("");
                db.cmp(da)
            });
        }
        SearchSort::Oldest => {
            items.sort_by(|a, b| {
                let da = a.release_date.as_deref().unwrap_or("9999");
                let db = b.release_date.as_deref().unwrap_or("9999");
                da.cmp(db)
            });
        }
    }
}

fn tab_pill(
    id: &'static str,
    label: String,
    tab: SearchTab,
    current: SearchTab,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let active = tab == current;
    div()
        .id(id)
        .px(px(12.))
        .py(px(5.5))
        .rounded_full()
        .cursor_pointer()
        .bg(if active { c(WHITE) } else { c(0xffffff12) })
        .hover(|s| s.bg(if active { c(WHITE) } else { c(0xffffff22) }))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if active { c(TEXT_DARK) } else { c(TEXT_SECONDARY) })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.search_tab = tab;
            cx.notify();
        }))
        .child(label)
}

fn sort_pill(
    id: &'static str,
    label: &'static str,
    sort: SearchSort,
    current: SearchSort,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let active = sort == current;
    div()
        .id(id)
        .px(px(10.))
        .py(px(4.5))
        .rounded_full()
        .cursor_pointer()
        .bg(if active { c(0xffffff2c) } else { c(0x00000000) })
        .hover(|s| s.bg(if active { c(0xffffff32) } else { c(0xffffff14) }))
        .text_size(px(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if active { c(WHITE) } else { c(TEXT_MUTED) })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.search_sort = sort;
            cx.notify();
        }))
        .child(label)
}

fn render_collection_grid(
    app: &CosmosApp,
    items: &[AlbumSummary],
    prefix: &'static str,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let mut row = div().grid().grid_cols(5).gap(px(12.)).w_full();
    for al in items {
        let aid = al.id.clone();
        let cover = al
            .cover_url
            .as_deref()
            .map(hero_url)
            .and_then(|u| app.images.path_if_cached(&u));
        let year = al
            .release_date
            .as_deref()
            .and_then(|d| d.get(0..4))
            .filter(|y| y.chars().all(|ch| ch.is_ascii_digit()));
        let sub = if let Some(y) = year {
            format!("{} · {}", al.artist, y)
        } else if al.track_count > 0 {
            format!("{} · {} тр.", al.artist, al.track_count)
        } else {
            al.artist.clone()
        };
        row = row.child(
            div()
                .id(SharedString::from(format!("{}-{}", prefix, al.id)))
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
                        .bg(c(0xffffff10))
                        .child(if let Some(p) = cover {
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
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(c(TEXT_MUTED))
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(sub),
                ),
        );
    }
    row
}

pub fn render_search(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let query = app.search_query.clone();
    let placeholder = query.is_empty();
    let caret_visible = app.search_focused
        && ((app.caret_started_at.elapsed().as_millis() / 530) % 2 == 0);

    // Compact dark pill search input with REAL crisp blinking vertical caret (NOT a literal '|' char!)
    let search_bar = div()
        .id("search-input-box")
        .w_full()
        .max_w(px(540.))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.))
        .px(px(16.))
        .py(px(10.))
        .rounded_full()
        .bg(c(0xffffff16))
        .cursor_text()
        .on_click(cx.listener(|this, _, window, cx| {
            this.search_focused = true;
            this.caret_started_at = std::time::Instant::now();
            window.focus(&this.focus_handle, cx);
            cx.notify();
        }))
        .child(icons::icon(icons::SEARCH, 15.0, c(TEXT_MUTED)))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_row()
                .items_center()
                .overflow_hidden()
                .min_h(px(18.))
                .when(placeholder, |el| {
                    el.when(caret_visible, |el| {
                        el.child(
                            div()
                                .w(px(1.5))
                                .h(px(16.))
                                .mr(px(2.))
                                .rounded_full()
                                .bg(c(0xffffffff)),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(c(TEXT_MUTED))
                            .child(if app.search_tab == SearchTab::LyricLines {
                                "Введи строчку из песни (Genius, без входа)..."
                            } else {
                                "Искать треки, артистов, альбомы, плейлисты или строчку..."
                            }),
                    )
                })
                .when(!placeholder, |el| {
                    el.child(
                        div()
                            .text_size(px(13.))
                            .text_color(c(TEXT_PRIMARY))
                            .whitespace_nowrap()
                            .child(query),
                    )
                    .child(
                        div()
                            .ml(px(1.5))
                            .w(px(1.5))
                            .h(px(16.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(if caret_visible {
                                c(0xffffffff)
                            } else {
                                c(0x00000000)
                            }),
                    )
                }),
        )
        .when(!placeholder, |el| {
            el.child(
                div()
                    .id("search-clear")
                    .cursor_pointer()
                    .p(px(2.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.search_query.clear();
                        this.search_results = None;
                        this.caret_started_at = std::time::Instant::now();
                        cx.notify();
                    }))
                    .child(icons::icon(icons::X_ICON, 13.0, c(TEXT_MUTED))),
            )
        });

    let mut chips = div().flex().flex_row().flex_wrap().gap(px(6.));
    for (i, tag) in QUICK_TAGS.iter().enumerate() {
        let t = (*tag).to_string();
        chips = chips.child(
            div()
                .id(SharedString::from(format!("qtag-{}", i)))
                .px(px(12.))
                .py(px(5.))
                .rounded_full()
                .bg(c(0xffffff14))
                .hover(|s| s.bg(c(0xffffff26)).text_color(c(0xffffffff)))
                .cursor_pointer()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(TEXT_SECONDARY))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.search_query = t.clone();
                    this.run_search(cx);
                }))
                .child(*tag),
        );
    }

    let mut content = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .w_full()
        .pt(px(2.))
        .child(search_bar)
        .child(chips);

    if app.search_loading {
        content = content.child(
            div()
                .pt(px(12.))
                .text_size(px(13.))
                .text_color(c(TEXT_MUTED))
                .child("Поиск..."),
        );
        return content;
    }

    let tab = app.search_tab;
    let sort = app.search_sort;

    let res_opt = app.search_results.as_ref();
    let mut tracks = res_opt.map(|r| r.tracks.clone()).unwrap_or_default();
    let mut artists = res_opt.map(|r| r.artists.clone()).unwrap_or_default();
    let mut albums = res_opt.map(|r| r.albums.clone()).unwrap_or_default();
    let mut playlists = res_opt.map(|r| r.playlists.clone()).unwrap_or_default();
    sort_tracks(&mut tracks, sort);
    sort_artists(&mut artists, sort);
    sort_collections(&mut albums, sort);
    sort_collections(&mut playlists, sort);

    // Filter tabs (All / Tracks / Artists / Albums / Playlists / LyricLines) + sort pills
    let lyric_count = app.lyric_search_hits.len();
    let controls_bar = div()
        .w_full()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(10.))
        .pt(px(2.))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(6.))
                .child(tab_pill("sr-tab-all", "Всё".to_string(), SearchTab::All, tab, cx))
                .child(tab_pill(
                    "sr-tab-trk",
                    format!("Треки ({})", tracks.len()),
                    SearchTab::Tracks,
                    tab,
                    cx,
                ))
                .child(tab_pill(
                    "sr-tab-art",
                    format!("Исполнители ({})", artists.len()),
                    SearchTab::Artists,
                    tab,
                    cx,
                ))
                .child(tab_pill(
                    "sr-tab-alb",
                    format!("Альбомы ({})", albums.len()),
                    SearchTab::Albums,
                    tab,
                    cx,
                ))
                .child(tab_pill(
                    "sr-tab-pl",
                    format!("Плейлисты ({})", playlists.len()),
                    SearchTab::Playlists,
                    tab,
                    cx,
                ))
                .child(tab_pill(
                    "sr-tab-lyr",
                    if lyric_count > 0 {
                        format!("По строчке ({})", lyric_count)
                    } else {
                        "По строчке".to_string()
                    },
                    SearchTab::LyricLines,
                    tab,
                    cx,
                )),
        )
        .when(tab != SearchTab::LyricLines, |el| {
            el.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(2.))
                    .p(px(3.))
                    .rounded_full()
                    .bg(c(0xffffff0d))
                    .child(sort_pill("sr-s-rel", "По совпадению", SearchSort::Relevance, sort, cx))
                    .child(sort_pill("sr-s-pop", "Популярные", SearchSort::Popular, sort, cx))
                    .child(sort_pill("sr-s-new", "Новые", SearchSort::Newest, sort, cx))
                    .child(sort_pill("sr-s-old", "Старые", SearchSort::Oldest, sort, cx)),
            )
        });

    if tab == SearchTab::LyricLines {
        content = content.gap(px(16.)).child(controls_bar);
        if app.lyric_search_loading {
            content = content.child(
                div()
                    .pt(px(8.))
                    .text_size(px(13.))
                    .text_color(c(TEXT_MUTED))
                    .child("Ищем по тексту песен в Genius..."),
            );
            return content;
        }
        if app.lyric_search_hits.is_empty() {
            content = content.child(
                div()
                    .p(px(20.))
                    .rounded(px(16.))
                    .bg(c(BG_SURFACE))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(14.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(TEXT_PRIMARY))
                            .child(icons::icon(icons::TEXT_QUOTE, 15.0, c(WHITE)))
                            .child("Поиск трека по строчке (Genius)"),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(c(TEXT_MUTED))
                            .child("Введи любую строчку из припева или куплета — найдём песню на русском или английском без аккаунтов и ключей, и сразу включим её в SoundCloud."),
                    ),
            );
            return content;
        }
        let mut cards = div().flex().flex_col().gap(px(8.)).w_full();
        for (i, hit) in app.lyric_search_hits.iter().enumerate() {
            let cov = hit
                .thumbnail_url
                .as_deref()
                .and_then(|u| app.images.path_if_cached(u));
            let play_q = format!("{} {}", hit.artist, hit.title);
            cards = cards.child(
                div()
                    .id(SharedString::from(format!("lyr-hit-{}", i)))
                    .w_full()
                    .p(px(12.))
                    .rounded(px(12.))
                    .bg(c(BG_SURFACE))
                    .hover(|s| s.bg(c(BG_SURFACE_HOVER)))
                    .cursor_pointer()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.find_and_play_by_query(play_q.clone(), cx);
                    }))
                    .child(
                        div()
                            .size(px(48.))
                            .rounded(px(8.))
                            .flex_shrink_0()
                            .overflow_hidden()
                            .bg(c(0xffffff12))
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
                                    .text_color(c(TEXT_MUTED))
                                    .child("♪")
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
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(c(TEXT_PRIMARY))
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .child(hit.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(c(TEXT_SECONDARY))
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .child(format!("— {}", hit.artist)),
                                    ),
                            )
                            .when(!hit.snippet.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(c(TEXT_MUTED))
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(format!("«{}»", hit.snippet)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .px(px(13.))
                            .py(px(6.))
                            .rounded_full()
                            .flex_shrink_0()
                            .bg(c(WHITE))
                            .text_size(px(12.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(TEXT_DARK))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.))
                            .child(icons::icon(icons::PLAY, 11.0, c(TEXT_DARK)))
                            .child("Играть"),
                    ),
            );
        }
        return content.child(cards);
    }

    let Some(res) = res_opt else {
        return content.child(controls_bar);
    };

    content = content.gap(px(18.)).child(controls_bar);

    if tab == SearchTab::All {
        if let Some(artist) = &res.top_artist {
            let aid = artist.id.clone();
            let avatar = artist
                .avatar_url
                .as_deref()
                .map(hero_url)
                .and_then(|u| app.images.path_if_cached(&u));
            let mut top_tracks = if !res.top_artist_tracks.is_empty() {
                res.top_artist_tracks.clone()
            } else {
                tracks.iter().take(5).cloned().collect()
            };
            sort_tracks(&mut top_tracks, sort);

            let top_arc = std::sync::Arc::new(top_tracks);
            let mut top_rows = div().flex().flex_col().gap(px(1.)).flex_1();
            for (i, t) in top_arc.iter().take(5).enumerate() {
                top_rows = top_rows.child(render_track_row(app, t, i, std::sync::Arc::clone(&top_arc), false, "sr-top", cx));
            }

            let artist_card = div()
                .id("search-top-artist")
                .w(px(260.))
                .p(px(18.))
                .rounded(px(16.))
                .bg(c(BG_SURFACE))
                .hover(|s| s.bg(c(BG_SURFACE_HOVER)))
                .cursor_pointer()
                .flex()
                .flex_col()
                .gap(px(10.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.navigate(Route::Artist(aid.clone()), cx);
                }))
                .child(
                    div()
                        .size(px(88.))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(c(0xffffff12))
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
                                .text_size(px(26.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(TEXT_MUTED))
                                .child(artist.name.chars().next().unwrap_or('A').to_string())
                                .into_any_element()
                        }),
                )
                .child(
                    div()
                        .text_size(px(19.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(c(TEXT_PRIMARY))
                        .child(artist.name.clone()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(c(TEXT_SECONDARY))
                        .child(format!(
                            "{} подписчиков · {} треков",
                            format_plays(artist.followers_count),
                            artist.track_count
                        )),
                );

            content = content.child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(16.))
                    .w_full()
                    .items_start()
                    .child(artist_card)
                    .child(top_rows),
            );
        }
    }

    if matches!(tab, SearchTab::All | SearchTab::Artists) && !artists.is_empty() {
        let limit = if tab == SearchTab::Artists { artists.len() } else { 6 };
        let mut row = div().grid().grid_cols(6).gap(px(12.)).w_full();
        for a in artists.iter().take(limit) {
            let aid = a.id.clone();
            let avatar = a
                .avatar_url
                .as_deref()
                .map(hero_url)
                .and_then(|u| app.images.path_if_cached(&u));
            row = row.child(
                div()
                    .id(SharedString::from(format!("sr-art-{}", a.id)))
                    .p(px(10.))
                    .rounded(px(14.))
                    .bg(c(0xffffff07))
                    .hover(|s| s.bg(c(BG_SURFACE_HOVER)))
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(7.))
                    .overflow_hidden()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.navigate(Route::Artist(aid.clone()), cx);
                    }))
                    .child(
                        div()
                            .w_full()
                            .aspect_square()
                            .rounded_full()
                            .overflow_hidden()
                            .bg(c(0xffffff12))
                            .child(if let Some(p) = avatar {
                                img(p)
                                    .w_full()
                                    .h_full()
                                    .rounded_full()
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
                            .child(a.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(c(TEXT_MUTED))
                            .child(format_plays(a.followers_count)),
                    ),
            );
        }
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
                        .child(format!("Исполнители ({})", artists.len())),
                )
                .child(row),
        );
    }

    if matches!(tab, SearchTab::All | SearchTab::Albums) && !albums.is_empty() {
        let limit = if tab == SearchTab::Albums { albums.len() } else { 5 };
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
                        .child(format!("Альбомы ({})", albums.len())),
                )
                .child(render_collection_grid(app, &albums[..albums.len().min(limit)], "sr-alb", cx)),
        );
    }

    if matches!(tab, SearchTab::All | SearchTab::Playlists) && !playlists.is_empty() {
        let limit = if tab == SearchTab::Playlists { playlists.len() } else { 5 };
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
                        .child(format!("Плейлисты ({})", playlists.len())),
                )
                .child(render_collection_grid(app, &playlists[..playlists.len().min(limit)], "sr-pl", cx)),
        );
    }

    if matches!(tab, SearchTab::All | SearchTab::Tracks) && !tracks.is_empty() {
        let tracks_arc = std::sync::Arc::new(tracks);
        let mut rows = div().flex().flex_col().gap(px(1.)).w_full();
        for (i, t) in tracks_arc.iter().enumerate() {
            rows = rows.child(render_track_row(app, t, i, std::sync::Arc::clone(&tracks_arc), false, "sr-trk", cx));
        }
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
                        .child(format!("Треки ({})", tracks_arc.len())),
                )
                .child(rows),
        );
    }

    content
}

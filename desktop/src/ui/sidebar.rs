use crate::icons;
use crate::ui::app::{CosmosApp, Route};
use crate::ui::theme::{
    c, BG_NAV_ACTIVE, BG_NAV_HOVER, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, WHITE,
};
use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, Context, FontWeight, SharedString,
    WindowControlArea,
};

fn skeuo_traffic_dot(
    id: &'static str,
    hi_hex: u32,
    lo_hex: u32,
    svg_bytes: &'static [u8],
    on_click: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .relative()
        .size(px(12.))
        .rounded_full()
        .bg(linear_gradient(
            155.0,
            linear_color_stop(c(hi_hex), 0.0),
            linear_color_stop(c(lo_hex), 0.88),
        ))
        .shadow(vec![
            gpui::BoxShadow::new(px(0.), px(1.), c(0x00000055)).blur_radius(px(2.5)),
            gpui::BoxShadow::new(px(0.), px(1.), c(0xffffff50)).blur_radius(px(1.)).inset(),
            gpui::BoxShadow::new(px(0.), px(-1.), c(0x00000038)).blur_radius(px(1.5)).inset(),
        ])
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .active(|s| s.opacity(0.82))
        .on_click(move |_, window, cx| on_click(window, cx))
        // Tiny top-left specular glass sheen dot
        .child(
            div()
                .absolute()
                .top(px(1.5))
                .left(px(2.0))
                .size(px(3.5))
                .rounded_full()
                .bg(c(0xffffff88)),
        )
        .child(
            div()
                .opacity(0.0)
                .group_hover("traffic-lights", |s| s.opacity(0.78))
                .flex()
                .items_center()
                .justify_center()
                .child(icons::icon(svg_bytes, 8.0, c(0x000000ff))),
        )
}

fn import_nav_row(app: &CosmosApp, active: bool, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let icon_color = if active { c(WHITE) } else { c(TEXT_SECONDARY) };
    let text_color = if active { c(WHITE) } else { c(TEXT_SECONDARY) };
    let shimmer_on = !app.import_menu_seen && !active;

    // Current shader lumen color for the subtle first-visit shimmer
    let lr = (app.vibe_cur_lumen[0].clamp(0.0, 1.0) * 255.0) as u32;
    let lg = (app.vibe_cur_lumen[1].clamp(0.0, 1.0) * 255.0) as u32;
    let lb = (app.vibe_cur_lumen[2].clamp(0.0, 1.0) * 255.0) as u32;
    let base_rgb = (lr << 24) | (lg << 16) | (lb << 8);
    let elapsed_ms = app.import_shimmer_started_at.elapsed().as_millis() as f32;
    // Gentle 7s cycle: 1.5s soft diagonal sweep across the row + 5.5s calm rest
    let cycle_sec = (elapsed_ms / 1000.0) % 7.0;
    let sweep = if cycle_sec < 1.5 {
        Some(cycle_sec / 1.5)
    } else {
        None
    };
    let orbit_angle = (elapsed_ms / 1000.0) * 0.9;

    div()
        .id("nav-import")
        .relative()
        .overflow_hidden()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.))
        .px(px(10.))
        .py(px(6.))
        .rounded(px(9.))
        .cursor_pointer()
        .bg(if active { c(BG_NAV_ACTIVE) } else { c(0x00000000) })
        .hover(|s| {
            s.bg(if active {
                c(BG_NAV_ACTIVE)
            } else {
                c(BG_NAV_HOVER)
            })
            .text_color(c(TEXT_PRIMARY))
        })
        .text_color(text_color)
        .text_size(px(13.))
        .line_height(px(17.))
        .font_weight(FontWeight::MEDIUM)
        .on_click(cx.listener(|this, _, _, cx| {
            this.navigate(Route::Import, cx);
        }))
        // Ultra-lightweight (<0.1% GPU) subtle 3D-feel contour glint + slow sweep line before first visit
        .when(shimmer_on, |el| {
            el.child(
                gpui::canvas(
                    |b, _, _| b,
                    move |bounds, _, window, _| {
                        let ox: f32 = bounds.origin.x.into();
                        let oy: f32 = bounds.origin.y.into();
                        let w: f32 = bounds.size.width.into();
                        let h: f32 = bounds.size.height.into();
                        if w < 10.0 || h < 8.0 {
                            return;
                        }
                        // Whisper-thin translucent contour that gently breathes from shifting sides
                        let rim_alpha = (((orbit_angle.sin() * 0.5 + 0.5) * 0.16 + 0.08) * 255.0) as u32;
                        let rim_color = c(base_rgb | rim_alpha);
                        let dx = orbit_angle.cos() * 1.2;
                        let dy = orbit_angle.sin() * 0.8;
                        window.paint_quad(
                            gpui::outline(
                                gpui::Bounds::new(
                                    gpui::point(px(ox + 0.5 + dx * 0.25), px(oy + 0.5 + dy * 0.25)),
                                    gpui::size(px(w - 1.0), px(h - 1.0)),
                                ),
                                rim_color,
                                gpui::BorderStyle::Solid,
                            )
                            .corner_radii(px(9.)),
                        );

                        // Soft blurred-feel multi-band sheen sweeping across the text once every 7s
                        if let Some(t) = sweep {
                            // Smooth cubic ease
                            let e = t * t * (3.0 - 2.0 * t);
                            let cx_pos = ox - 28.0 + e * (w + 56.0);
                            let bands: [(f32, f32, u32); 3] = [
                                (34.0, 0.0, 0x16),
                                (18.0, 0.0, 0x2c),
                                (8.0, 0.0, 0x42),
                            ];
                            for (bw, _, alpha) in bands {
                                let x0 = (cx_pos - bw * 0.5).max(ox);
                                let x1 = (cx_pos + bw * 0.5).min(ox + w);
                                if x1 > x0 {
                                    window.paint_quad(
                                        gpui::fill(
                                            gpui::Bounds::new(
                                                gpui::point(px(x0), px(oy + 1.0)),
                                                gpui::size(px(x1 - x0), px(h - 2.0)),
                                            ),
                                            c(base_rgb | alpha),
                                        )
                                        .corner_radii(px(4.)),
                                    );
                                }
                            }
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom_0(),
            )
        })
        .child(icons::icon(icons::IMPORT_IN, 15.0, icon_color))
        .child(div().flex_1().child("Импорт"))
        .when(shimmer_on, |el| {
            el.child(
                div()
                    .size(px(6.))
                    .rounded_full()
                    .bg(c(base_rgb | 0xd8)),
            )
        })
}

fn nav_row(
    id: &'static str,
    svg_bytes: &'static [u8],
    label: &'static str,
    active: bool,
    badge: Option<String>,
    on_click: impl Fn(&mut CosmosApp, &mut Context<CosmosApp>) + 'static,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let icon_color = if active { c(WHITE) } else { c(TEXT_SECONDARY) };
    let text_color = if active { c(WHITE) } else { c(TEXT_SECONDARY) };

    // Exact compact Tauri height (~31px row matching styles.css .nav-item)
    div()
        .id(SharedString::from(format!("nav-{}", id)))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.))
        .px(px(10.))
        .py(px(6.))
        .rounded(px(9.))
        .cursor_pointer()
        .bg(if active { c(BG_NAV_ACTIVE) } else { c(0x00000000) })
        .hover(|s| {
            s.bg(if active {
                c(BG_NAV_ACTIVE)
            } else {
                c(BG_NAV_HOVER)
            })
            .text_color(c(TEXT_PRIMARY))
        })
        .text_color(text_color)
        .text_size(px(13.))
        .line_height(px(17.))
        .font_weight(FontWeight::MEDIUM)
        .on_click(cx.listener(move |this, _, _, cx| {
            on_click(this, cx);
        }))
        .child(icons::icon(svg_bytes, 15.0, icon_color))
        .child(div().flex_1().child(label))
        .when_some(badge, |el, b| {
            el.child(
                div()
                    .text_size(px(11.))
                    .text_color(c(TEXT_MUTED))
                    .child(b),
            )
        })
}

pub fn render_sidebar(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let route = app.route.clone();
    let dl_badge = if !app.downloads.is_empty() {
        Some(app.downloads.len().to_string())
    } else {
        None
    };

    // Single compact header row: traffic lights on the LEFT, Cosmos logo flush to the RIGHT edge of sidebar!
    let top_header = div()
        .w_full()
        .px(px(14.))
        .pt(px(13.))
        .pb(px(10.))
        .flex()
        .flex_row()
        .items_center()
        .child(
            div()
                .group("traffic-lights")
                .flex()
                .flex_row()
                .items_center()
                .gap(px(7.))
                .child(skeuo_traffic_dot(
                    "tl-close",
                    0xff8b83ff,
                    0xe84d45ff,
                    icons::TL_CLOSE,
                    |w, _| w.remove_window(),
                ))
                .child(skeuo_traffic_dot(
                    "tl-min",
                    0xffe584ff,
                    0xf2a91eff,
                    icons::TL_MIN,
                    |w, _| w.minimize_window(),
                ))
                .child(skeuo_traffic_dot(
                    "tl-max",
                    0x80f496ff,
                    0x20ba38ff,
                    icons::TL_MAX,
                    |w, _| crate::tray::toggle_maximize_window(w),
                )),
        )
        .child(
            div()
                .flex_1()
                .h(px(20.))
                .window_control_area(WindowControlArea::Drag),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(7.))
                .window_control_area(WindowControlArea::Drag)
                .child(icons::cosmos_logo_animated(19.0, c(WHITE)))
                .child(
                    div()
                        .text_size(px(14.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(c(0xf7f9fcff))
                        .child("cosmos"),
                ),
        );

    let main_group = div()
        .flex()
        .flex_col()
        .gap(px(1.))
        .child(nav_row(
            "home",
            icons::HOME,
            "Главная",
            route == Route::Home,
            None,
            |this, cx| this.navigate(Route::Home, cx),
            cx,
        ))
        .child(nav_row(
            "search",
            icons::SEARCH,
            "Поиск",
            route == Route::Search,
            None,
            |this, cx| this.navigate(Route::Search, cx),
            cx,
        ))
        .child(nav_row(
            "likes",
            icons::HEART,
            "Любимые",
            route == Route::Likes,
            None,
            |this, cx| this.navigate(Route::Likes, cx),
            cx,
        ))
        .child(nav_row(
            "library",
            icons::LIBRARY,
            "Медиатека",
            route == Route::Library,
            None,
            |this, cx| this.navigate(Route::Library, cx),
            cx,
        ))
        .child(nav_row(
            "downloads",
            icons::DOWNLOAD,
            "Загрузки",
            route == Route::Downloads,
            dl_badge,
            |this, cx| this.navigate(Route::Downloads, cx),
            cx,
        ))
        .child(import_nav_row(app, route == Route::Import, cx));

    let tools_group = div()
        .flex()
        .flex_col()
        .gap(px(1.))
        .child(nav_row(
            "wave",
            icons::RADIO,
            "Моя волна",
            false,
            None,
            |this, cx| this.toggle_my_wave(cx),
            cx,
        ))
        .child(nav_row(
            "equalizer",
            icons::SLIDERS,
            "Эквалайзер",
            route == Route::Equalizer,
            None,
            |this, cx| this.navigate(Route::Equalizer, cx),
            cx,
        ))
        .child(nav_row(
            "history",
            icons::HISTORY,
            "История",
            route == Route::History,
            None,
            |this, cx| this.navigate(Route::History, cx),
            cx,
        ))
        .child(nav_row(
            "insights",
            icons::BAR_CHART,
            "Анализ",
            route == Route::Insights,
            None,
            |this, cx| this.navigate(Route::Insights, cx),
            cx,
        ))
        .child(nav_row(
            "settings",
            icons::SETTINGS,
            "Настройки",
            route == Route::Settings,
            None,
            |this, cx| this.navigate(Route::Settings, cx),
            cx,
        ));

    let mut playlist_list = div().flex().flex_col().gap(px(1.));
    for pl in app.playlists.iter() {
        let pid = pl.id.clone();
        let active = matches!(&route, Route::Playlist(id) if id == &pid);
        let name = pl.name.clone();
        playlist_list = playlist_list.child(
            div()
                .id(SharedString::from(format!("pl-{}", pl.id)))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .px(px(10.))
                .py(px(5.5))
                .rounded(px(9.))
                .cursor_pointer()
                .bg(if active { c(BG_NAV_ACTIVE) } else { c(0x00000000) })
                .hover(|s| s.bg(c(BG_NAV_HOVER)))
                .text_size(px(12.5))
                .text_color(if active { c(WHITE) } else { c(TEXT_SECONDARY) })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.navigate(Route::Playlist(pid.clone()), cx);
                }))
                .child(
                    div()
                        .size(px(20.))
                        .rounded(px(5.))
                        .bg(c(0xffffff12))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(icons::icon(icons::DISC, 11.0, c(TEXT_MUTED))),
                )
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(name),
                ),
        );
    }

    let playlists_section = div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(10.))
                .pt(px(14.))
                .pb(px(4.))
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(TEXT_MUTED))
                        .child("Плейлисты"),
                )
                .child(
                    div()
                        .id("btn-create-pl")
                        .size(px(22.))
                        .rounded(px(6.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(c(BG_NAV_HOVER)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.creating_playlist = !this.creating_playlist;
                            if this.creating_playlist {
                                this.search_focused = false;
                                window.focus(&this.focus_handle, cx);
                            }
                            cx.notify();
                        }))
                        .child(icons::icon(icons::PLUS, 13.0, c(TEXT_SECONDARY))),
                ),
        )
        .when(app.creating_playlist, |el| {
            el.child(
                div()
                    .px(px(6.))
                    .pb(px(6.))
                    .flex()
                    .flex_row()
                    .gap(px(5.))
                    .child(
                        div()
                            .flex_1()
                            .px(px(8.))
                            .py(px(5.))
                            .rounded(px(7.))
                            .bg(c(0xffffff14))
                            .text_size(px(12.))
                            .text_color(if app.new_playlist_name.is_empty() {
                                c(TEXT_MUTED)
                            } else {
                                c(TEXT_PRIMARY)
                            })
                            .child(if app.new_playlist_name.is_empty() {
                                "Название...".to_string()
                            } else {
                                format!("{}|", app.new_playlist_name)
                            }),
                    )
                    .child(
                        div()
                            .id("btn-confirm-pl")
                            .px(px(8.))
                            .py(px(5.))
                            .rounded(px(7.))
                            .bg(c(0xffffff28))
                            .cursor_pointer()
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(WHITE))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_create_playlist(cx);
                            }))
                            .child("ОК"),
                    ),
            )
        })
        .child(if app.playlists.is_empty() {
            div()
                .px(px(10.))
                .py(px(5.))
                .text_size(px(12.))
                .text_color(c(TEXT_MUTED))
                .child("Пока нет плейлистов")
                .into_any_element()
        } else {
            playlist_list.into_any_element()
        });

    // Transparent here because full-height sidebar backdrop strip lives at root behind PlayerBar!
    div()
        .w(px(216.))
        .flex_shrink_0()
        .h_full()
        .flex()
        .flex_col()
        .child(top_header)
        .child(
            div()
                .id("sidebar-scroll")
                .flex_1()
                .overflow_y_scroll()
                .px(px(10.))
                .pt(px(2.))
                .pb(px(12.))
                .flex()
                .flex_col()
                .child(main_group)
                .child(
                    div()
                        .px(px(10.))
                        .pt(px(14.))
                        .pb(px(4.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(TEXT_MUTED))
                        .child("Инструменты"),
                )
                .child(tools_group)
                .child(playlists_section),
        )
}

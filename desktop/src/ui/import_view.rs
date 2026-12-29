use crate::icons;
use crate::ui::app::{
    CosmosApp, ImportDest, ImportFieldFocus, ImportKind, ImportPlatform, ImportStatus,
};
use crate::ui::theme::{
    btn_primary_style, btn_secondary_style, c, BG_SURFACE, BG_SURFACE_HOVER, DANGER, SUCCESS,
    SURFACE_2, SURFACE_3, TEXT_DARK, TEXT_MUTED, TEXT_SECONDARY, TYPE_CAPTION, TYPE_PAGE,
    TYPE_SUB, WHITE,
};
use gpui::{div, prelude::*, px, Context, FontWeight, MouseButton, SharedString};

fn platform_card(
    id: &'static str,
    icon_svg: &'static [u8],
    title: &'static str,
    subtitle: &'static str,
    badge: &'static str,
    platform: ImportPlatform,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    div()
        .id(id)
        .w_full()
        .p(px(18.))
        .rounded(px(16.))
        .bg(c(BG_SURFACE))
        .hover(|s| s.bg(c(BG_SURFACE_HOVER)))
        .cursor_pointer()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(16.))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.import_platform = platform;
            this.import_status = ImportStatus::Idle;
            this.import_focus = None;
            window.focus(&this.focus_handle, cx);
            cx.notify();
        }))
        .child(
            div()
                .size(px(48.))
                .rounded(px(12.))
                .flex_shrink_0()
                .bg(c(0xffffff12))
                .flex()
                .items_center()
                .justify_center()
                .child(icons::icon(icon_svg, 26.0, c(WHITE))),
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
                        .text_size(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(c(WHITE))
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(c(TEXT_SECONDARY))
                        .child(subtitle),
                ),
        )
        .child(
            div()
                .px(px(10.))
                .py(px(4.5))
                .rounded_full()
                .bg(c(0xffffff12))
                .text_size(px(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(TEXT_MUTED))
                .flex_shrink_0()
                .child(badge),
        )
        .child(icons::icon(icons::CHEVRON_RIGHT, 16.0, c(TEXT_MUTED)))
}

fn input_field(
    app: &CosmosApp,
    id: &'static str,
    value: &str,
    placeholder: &'static str,
    masked: bool,
    focused: bool,
    field: ImportFieldFocus,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let empty = value.is_empty();
    let caret_visible =
        focused && ((app.caret_started_at.elapsed().as_millis() / 530) % 2 == 0);
    let shown = if empty {
        placeholder.to_string()
    } else if masked {
        let len = value.chars().count().min(32);
        "•".repeat(len)
    } else {
        value.to_string()
    };

    div()
        .id(id)
        .flex_1()
        .h(px(38.))
        .px(px(14.))
        .rounded(px(11.))
        .bg(if focused { c(0xffffff1c) } else { c(SURFACE_2) })
        .cursor_text()
        .flex()
        .flex_row()
        .items_center()
        .overflow_hidden()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                this.focus_import_field(field, window, cx);
            }),
        )
        .when(empty, |el| {
            el.child(
                div()
                    .w(px(1.5))
                    .h(px(16.))
                    .mr(px(2.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(if caret_visible {
                        c(WHITE)
                    } else {
                        c(0x00000000)
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(px(13.))
                    .text_color(c(TEXT_MUTED))
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(shown.clone()),
            )
        })
        .when(!empty, |el| {
            el.child(
                div()
                    .text_size(px(13.))
                    .text_color(c(WHITE))
                    .whitespace_nowrap()
                    .max_w_full()
                    .overflow_hidden()
                    .child(shown.clone()),
            )
            .child(
                div()
                    .w(px(1.5))
                    .h(px(16.))
                    .ml(px(1.5))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(if caret_visible {
                        c(WHITE)
                    } else {
                        c(0x00000000)
                    }),
            )
        })
}

fn dest_picker(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let is_likes = matches!(app.import_dest, ImportDest::Likes);
    let is_new = matches!(app.import_dest, ImportDest::NewPlaylist);
    let is_existing = matches!(app.import_dest, ImportDest::ExistingPlaylist(_));

    let pill = |id: &'static str, label: &'static str, active: bool, dest: ImportDest, cx: &mut Context<CosmosApp>| {
        div()
            .id(id)
            .px(px(13.))
            .py(px(6.))
            .rounded_full()
            .cursor_pointer()
            .bg(if active { c(WHITE) } else { c(0xffffff12) })
            .hover(|s| s.bg(if active { c(WHITE) } else { c(0xffffff22) }))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if active { c(TEXT_DARK) } else { c(TEXT_SECONDARY) })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.import_dest = dest.clone();
                cx.notify();
            }))
            .child(label)
    };

    let mut box_el = div()
        .w_full()
        .p(px(16.))
        .rounded(px(14.))
        .bg(c(BG_SURFACE))
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .text_size(px(TYPE_CAPTION))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(TEXT_MUTED))
                .child("КУДА ИМПОРТИРОВАТЬ"),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(7.))
                .child(pill("imp-dst-likes", "В любимые", is_likes, ImportDest::Likes, cx))
                .child(pill("imp-dst-new", "Новый плейлист", is_new, ImportDest::NewPlaylist, cx))
                .when(!app.playlists.is_empty(), |el| {
                    let first_id = app.playlists[0].id.clone();
                    el.child(pill(
                        "imp-dst-ex",
                        "В существующий",
                        is_existing,
                        ImportDest::ExistingPlaylist(first_id),
                        cx,
                    ))
                }),
        );

    if is_new {
        let focused = app.import_focus == Some(ImportFieldFocus::NewPlaylistName);
        box_el = box_el.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .child(input_field(
                    app,
                    "imp-new-pl-name",
                    &app.import_new_pl_name,
                    "Название плейлиста (пусто — возьмём из источника)",
                    false,
                    focused,
                    ImportFieldFocus::NewPlaylistName,
                    cx,
                )),
        );
    } else if let ImportDest::ExistingPlaylist(ref selected_id) = app.import_dest {
        let mut pl_row = div().flex().flex_row().flex_wrap().gap(px(6.));
        for (i, pl) in app.playlists.iter().enumerate() {
            let pid = pl.id.clone();
            let active = &pid == selected_id;
            pl_row = pl_row.child(
                div()
                    .id(SharedString::from(format!("imp-ex-pl-{}", i)))
                    .px(px(11.))
                    .py(px(5.))
                    .rounded_full()
                    .cursor_pointer()
                    .bg(if active { c(SURFACE_3) } else { c(0xffffff0c) })
                    .hover(|s| s.bg(c(SURFACE_3)))
                    .text_size(px(12.))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if active { c(WHITE) } else { c(TEXT_SECONDARY) })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.import_dest = ImportDest::ExistingPlaylist(pid.clone());
                        cx.notify();
                    }))
                    .child(format!("{} ({})", pl.name, pl.track_count)),
            );
        }
        box_el = box_el.child(pl_row);
    }

    box_el
}

fn paste_btn(
    id: &'static str,
    field: ImportFieldFocus,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    btn_secondary_style(div().id(id))
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(item) = cx.read_from_clipboard() {
                if let Some(text) = item.text() {
                    this.set_import_field_text(field, text, cx);
                }
            }
        }))
        .child("Вставить")
}

fn status_banner(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> Option<impl IntoElement> {
    match &app.import_status {
        ImportStatus::Idle => None,
        ImportStatus::Busy(msg) => Some(
            div()
                .w_full()
                .p(px(14.))
                .rounded(px(12.))
                .bg(c(0xffffff12))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(c(TEXT_SECONDARY))
                        .child(msg.clone()),
                )
                .child(
                    btn_secondary_style(div().id("imp-cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.cancel_external_import(cx);
                        }))
                        .child("Остановить"),
                )
                .into_any_element(),
        ),
        ImportStatus::Done { message, open_route } => {
            let route_opt = open_route.clone();
            Some(
                div()
                    .w_full()
                    .p(px(14.))
                    .rounded(px(12.))
                    .bg(c(0x163826cc))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(SUCCESS))
                            .child(icons::icon(icons::CHECK_CIRCLE, 15.0, c(SUCCESS)))
                            .child(message.clone()),
                    )
                    .when_some(route_opt, |el, r| {
                        el.child(
                            btn_primary_style(div().id("imp-open-result"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.navigate(r.clone(), cx);
                                }))
                                .child("Открыть"),
                        )
                    })
                    .into_any_element(),
            )
        }
        ImportStatus::Error(err) => Some(
            div()
                .w_full()
                .p(px(14.))
                .rounded(px(12.))
                .bg(c(0x3a181ccc))
                .text_size(px(13.))
                .text_color(c(DANGER))
                .child(err.clone())
                .into_any_element(),
        ),
    }
}

pub fn render_import(app: &CosmosApp, cx: &mut Context<CosmosApp>) -> impl IntoElement {
    let busy = matches!(app.import_status, ImportStatus::Busy(_));

    if app.import_platform == ImportPlatform::None {
        return div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .w_full()
            .pt(px(2.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(TYPE_PAGE))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_color(c(WHITE))
                            .child("Импорт"),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(c(TEXT_SECONDARY))
                            .child("Перенеси лайки и плейлисты из другого сервиса в «Любимые» или в свой плейлист."),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(platform_card(
                        "imp-pick-sc",
                        icons::IMP_SC,
                        "SoundCloud",
                        "Публичные лайки по @username и плейлисты по ссылке — 1:1 по ID",
                        "Без входа",
                        ImportPlatform::SoundCloud,
                        cx,
                    ))
                    .child(platform_card(
                        "imp-pick-ym",
                        icons::IMP_YM,
                        "Яндекс Музыка",
                        "Публичные плейлисты по ссылке и «Мне нравится» через OAuth-токен",
                        "Ссылка / OAuth",
                        ImportPlatform::YandexMusic,
                        cx,
                    ))
                    .child(platform_card(
                        "imp-pick-sp",
                        icons::IMP_SP,
                        "Spotify",
                        "Публичные плейлисты и альбомы по ссылке",
                        "Без входа",
                        ImportPlatform::Spotify,
                        cx,
                    )),
            )
            .into_any_element();
    }

    let (title, icon_svg) = match app.import_platform {
        ImportPlatform::SoundCloud => ("SoundCloud", icons::IMP_SC),
        ImportPlatform::YandexMusic => ("Яндекс Музыка", icons::IMP_YM),
        ImportPlatform::Spotify => ("Spotify", icons::IMP_SP),
        ImportPlatform::None => ("Импорт", icons::IMPORT_IN),
    };

    let mut page = div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .w_full()
        .pt(px(2.))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.))
                .child(
                    btn_secondary_style(div().id("imp-back"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.import_platform = ImportPlatform::None;
                            this.import_status = ImportStatus::Idle;
                            this.import_focus = None;
                            this.import_ym_token.clear();
                            cx.notify();
                        }))
                        .child(icons::icon(icons::ARROW_LEFT, 13.0, c(TEXT_SECONDARY)))
                        .child("Все площадки"),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .size(px(40.))
                        .rounded(px(10.))
                        .bg(c(0xffffff14))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icons::icon(icon_svg, 22.0, c(WHITE))),
                )
                .child(
                    div()
                        .text_size(px(TYPE_PAGE))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(c(WHITE))
                        .child(title),
                ),
        )
        .child(dest_picker(app, cx));

    match app.import_platform {
        ImportPlatform::SoundCloud => {
            page = page
                .child(
                    div()
                        .w_full()
                        .p(px(18.))
                        .rounded(px(14.))
                        .bg(c(BG_SURFACE))
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(WHITE))
                                .child("Лайки по @username"),
                        )
                        .child(
                            div()
                                .text_size(px(TYPE_SUB))
                                .text_color(c(TEXT_MUTED))
                                .child("Введи @username или ссылку на профиль SoundCloud (лайки должны быть публичными, до 2000 треков)."),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.))
                                .child(input_field(
                                    app,
                                    "imp-sc-user",
                                    &app.import_sc_user,
                                    "@username или soundcloud.com/user",
                                    false,
                                    app.import_focus == Some(ImportFieldFocus::ScUser),
                                    ImportFieldFocus::ScUser,
                                    cx,
                                ))
                                .child(paste_btn("imp-sc-user-paste", ImportFieldFocus::ScUser, cx))
                                .child(
                                    btn_primary_style(div().id("imp-sc-likes-go"))
                                        .when(busy, |el| el.opacity(0.5))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.start_external_import(ImportKind::ScLikes, cx);
                                        }))
                                        .child("Импорт"),
                                ),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .p(px(18.))
                        .rounded(px(14.))
                        .bg(c(BG_SURFACE))
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(WHITE))
                                .child("Плейлист по ссылке"),
                        )
                        .child(
                            div()
                                .text_size(px(TYPE_SUB))
                                .text_color(c(TEXT_MUTED))
                                .child("Вставь ссылку вида https://soundcloud.com/user/sets/name."),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.))
                                .child(input_field(
                                    app,
                                    "imp-sc-pl",
                                    &app.import_sc_pl_url,
                                    "https://soundcloud.com/.../sets/...",
                                    false,
                                    app.import_focus == Some(ImportFieldFocus::ScPlaylist),
                                    ImportFieldFocus::ScPlaylist,
                                    cx,
                                ))
                                .child(paste_btn("imp-sc-pl-paste", ImportFieldFocus::ScPlaylist, cx))
                                .child(
                                    btn_primary_style(div().id("imp-sc-pl-go"))
                                        .when(busy, |el| el.opacity(0.5))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.start_external_import(ImportKind::ScPlaylist, cx);
                                        }))
                                        .child("Импорт"),
                                ),
                        ),
                );
        }
        ImportPlatform::YandexMusic => {
            page = page
                .child(
                    div()
                        .w_full()
                        .p(px(18.))
                        .rounded(px(14.))
                        .bg(c(BG_SURFACE))
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(WHITE))
                                .child("Публичный плейлист или альбом"),
                        )
                        .child(
                            div()
                                .text_size(px(TYPE_SUB))
                                .text_color(c(TEXT_MUTED))
                                .child("Без входа. Треки автоматически подбираются в SoundCloud с фильтром по длительности."),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.))
                                .child(input_field(
                                    app,
                                    "imp-ym-pl",
                                    &app.import_ym_pl_url,
                                    "https://music.yandex.ru/users/.../playlists/...",
                                    false,
                                    app.import_focus == Some(ImportFieldFocus::YmPlaylist),
                                    ImportFieldFocus::YmPlaylist,
                                    cx,
                                ))
                                .child(paste_btn("imp-ym-pl-paste", ImportFieldFocus::YmPlaylist, cx))
                                .child(
                                    btn_primary_style(div().id("imp-ym-pl-go"))
                                        .when(busy, |el| el.opacity(0.5))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.start_external_import(ImportKind::YmPlaylist, cx);
                                        }))
                                        .child("Импорт"),
                                ),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .p(px(18.))
                        .rounded(px(14.))
                        .bg(c(BG_SURFACE))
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
                                        .text_size(px(15.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(c(WHITE))
                                        .child("Избранное («Мне нравится») по OAuth-токену"),
                                )
                                .child(
                                    btn_secondary_style(div().id("imp-ym-open-oauth"))
                                        .on_click(cx.listener(|_, _, _, _| {
                                            let url = "https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d";
                                            let _ = std::process::Command::new("rundll32")
                                                .args(["url.dll,FileProtocolHandler", url])
                                                .spawn();
                                        }))
                                        .child("Получить токен"),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(TYPE_SUB))
                                .text_color(c(TEXT_MUTED))
                                .child("Нажми «Получить токен», войди и просто скопируй всю ссылку из адресной строки (токен вырежется сам). Он живёт только в памяти на один запрос."),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.))
                                .child(input_field(
                                    app,
                                    "imp-ym-tok",
                                    &app.import_ym_token,
                                    "Вставь полную ссылку https://music.yandex.ru/#access_token=...",
                                    true,
                                    app.import_focus == Some(ImportFieldFocus::YmToken),
                                    ImportFieldFocus::YmToken,
                                    cx,
                                ))
                                .child(paste_btn("imp-ym-tok-paste", ImportFieldFocus::YmToken, cx))
                                .child(
                                    btn_primary_style(div().id("imp-ym-likes-go"))
                                        .when(busy, |el| el.opacity(0.5))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.start_external_import(ImportKind::YmLikes, cx);
                                        }))
                                        .child("Импорт"),
                                ),
                        )
                        .when(!app.import_ym_token.is_empty(), |el| {
                            let tok = crate::backend::providers::importer::extract_yandex_oauth_token(&app.import_ym_token);
                            let valid = tok.starts_with("y0_") && tok.len() >= 12;
                            let preview = if tok.len() > 9 {
                                format!("{}…{}", &tok[..5], &tok[tok.len() - 4..])
                            } else {
                                "•••".to_string()
                            };
                            el.child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(if valid { c(SUCCESS) } else { c(TEXT_MUTED) })
                                    .child(if valid {
                                        format!("Токен распознан: {}", preview)
                                    } else {
                                        "Вставь ссылку с access_token= или токен y0_...".to_string()
                                    }),
                            )
                        }),
                );
        }
        ImportPlatform::Spotify => {
            page = page.child(
                div()
                    .w_full()
                    .p(px(18.))
                    .rounded(px(14.))
                    .bg(c(BG_SURFACE))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(WHITE))
                            .child("Публичный плейлист или альбом Spotify"),
                    )
                    .child(
                        div()
                            .text_size(px(TYPE_SUB))
                            .text_color(c(TEXT_MUTED))
                            .child("Без ключей и входа — читает список треков через встроенную страницу Spotify и ищет аналоги в SoundCloud."),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(input_field(
                                app,
                                "imp-sp-pl",
                                &app.import_sp_pl_url,
                                "https://open.spotify.com/playlist/...",
                                false,
                                app.import_focus == Some(ImportFieldFocus::SpPlaylist),
                                ImportFieldFocus::SpPlaylist,
                                cx,
                            ))
                            .child(paste_btn("imp-sp-pl-paste", ImportFieldFocus::SpPlaylist, cx))
                            .child(
                                btn_primary_style(div().id("imp-sp-pl-go"))
                                    .when(busy, |el| el.opacity(0.5))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_external_import(ImportKind::SpPlaylist, cx);
                                    }))
                                    .child("Импорт"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(c(TEXT_MUTED))
                            .child("Чтобы перенести приватные Liked Songs из Spotify без лишних сервисов, можно временно выгрузить их в обычный открытый плейлист и вставить ссылку сюда."),
                    ),
            );
        }
        ImportPlatform::None => {}
    }

    if let Some(banner) = status_banner(app, cx) {
        page = page.child(banner);
    }

    page.into_any_element()
}

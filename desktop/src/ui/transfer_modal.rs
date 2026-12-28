use crate::icons;
use crate::ui::app::CosmosApp;
use crate::ui::theme::{
    c, BG_PILL, BG_SURFACE, TEXT_DARK, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, WHITE,
};
use gpui::{
    canvas, div, fill, point, prelude::*, px, size, Bounds, ClipboardItem, Context, FontWeight,
};

#[derive(Debug, Clone)]
pub enum TransferMode {
    Export {
        title: String,
        link: String,
        track_count: usize,
        qr: Option<(usize, Vec<bool>)>,
        copied: bool,
    },
    Import {
        target_likes: bool,
        input: String,
        busy: bool,
        status: Option<Result<String, String>>,
    },
}

pub fn render_transfer_modal(
    app: &CosmosApp,
    mode: &TransferMode,
    cx: &mut Context<CosmosApp>,
) -> impl IntoElement {
    let card = match mode {
        TransferMode::Export {
            title,
            link,
            track_count,
            qr,
            copied,
        } => {
            let link_copy = link.clone();
            let link_len = link.len();
            let preview = if link_len > 62 {
                format!("{}…{}", &link[..38], &link[link_len - 18..])
            } else {
                link.clone()
            };

            let qr_box = if let Some((side, bits)) = qr.clone() {
                let side_f = side as f32;
                let quiet = 3.0f32;
                let total = side_f + quiet * 2.0;
                div()
                    .size(px(236.))
                    .rounded(px(16.))
                    .bg(c(WHITE))
                    .overflow_hidden()
                    .shadow(vec![gpui::BoxShadow::new(px(0.), px(6.), c(0x00000050))
                        .blur_radius(px(18.))])
                    .child(
                        canvas(
                            |b, _, _| b,
                            move |bounds, _, window, _| {
                                let ox: f32 = bounds.origin.x.into();
                                let oy: f32 = bounds.origin.y.into();
                                let bw: f32 = bounds.size.width.into();
                                let bh: f32 = bounds.size.height.into();
                                let cell = bw.min(bh) / total;
                                let pad_x = ox + (bw - cell * side_f) * 0.5;
                                let pad_y = oy + (bh - cell * side_f) * 0.5;
                                window.paint_quad(fill(
                                    Bounds::new(point(px(ox), px(oy)), size(px(bw), px(bh))),
                                    c(WHITE),
                                ));
                                // Slightly oversize each dark cell by 0.25px to eliminate subpixel hairline gaps
                                let cw = cell + 0.25;
                                for y in 0..side {
                                    for x in 0..side {
                                        if bits[y * side + x] {
                                            window.paint_quad(fill(
                                                Bounds::new(
                                                    point(
                                                        px(pad_x + x as f32 * cell),
                                                        px(pad_y + y as f32 * cell),
                                                    ),
                                                    size(px(cw), px(cw)),
                                                ),
                                                c(0x090b10ff),
                                            ));
                                        }
                                    }
                                }
                            },
                        )
                        .size_full(),
                    )
                    .into_any_element()
            } else {
                div()
                    .w(px(280.))
                    .p(px(16.))
                    .rounded(px(14.))
                    .bg(c(0xffffff0f))
                    .text_size(px(12.5))
                    .text_color(c(TEXT_SECONDARY))
                    .text_center()
                    .child(
                        "Треков слишком много для одного QR-кода — используй кнопку «Скопировать ссылку» ниже (ссылка без ограничения размера).",
                    )
                    .into_any_element()
            };

            div()
                .w(px(360.))
                .p(px(22.))
                .rounded(px(22.))
                .bg(c(0x141720f2))
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(18.), c(0x00000090)).blur_radius(px(40.)),
                    gpui::BoxShadow::new(px(0.), px(1.), c(0xffffff1a)).inset(),
                ])
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.))
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(17.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(WHITE))
                                .child(title.clone()),
                        )
                        .child(
                            div()
                                .id("transfer-close-x")
                                .size(px(28.))
                                .rounded_full()
                                .bg(c(0xffffff14))
                                .hover(|s| s.bg(c(0xffffff28)))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_transfer_modal(cx);
                                }))
                                .child(icons::icon(icons::X_ICON, 13.0, c(TEXT_SECONDARY))),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(c(TEXT_SECONDARY))
                        .text_center()
                        .child(format!(
                            "Отсканируй QR в Cosmos или скопируй ссылку · {} треков",
                            track_count
                        )),
                )
                .child(qr_box)
                .child(
                    div()
                        .w_full()
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(10.))
                        .bg(c(0x00000055))
                        .text_size(px(11.))
                        .text_color(c(TEXT_MUTED))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(format!("{}  ({} симв.)", preview, link_len)),
                )
                .child(
                    div()
                        .id("transfer-copy-link")
                        .w_full()
                        .py(px(10.))
                        .rounded_full()
                        .bg(if *copied { c(0x22c55eff) } else { c(WHITE) })
                        .hover(|s| s.bg(if *copied { c(0x22c55eff) } else { c(0xffffffff) }))
                        .cursor_pointer()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .gap(px(6.))
                        .text_size(px(13.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if *copied { c(WHITE) } else { c(TEXT_DARK) })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(link_copy.clone()));
                            this.mark_transfer_copied(cx);
                        }))
                        .child(icons::icon(
                            if *copied {
                                icons::CHECK_CIRCLE
                            } else {
                                icons::UPLOAD
                            },
                            13.0,
                            if *copied { c(WHITE) } else { c(TEXT_DARK) },
                        ))
                        .child(if *copied {
                            "Ссылка скопирована"
                        } else {
                            "Скопировать ссылку cosmos://"
                        }),
                )
        }
        TransferMode::Import {
            target_likes,
            input,
            busy,
            status,
        } => {
            let title = if *target_likes {
                "Импорт в Любимые"
            } else {
                "Импорт в Медиатеку"
            };
            let display_text = if input.is_empty() {
                "cosmos://v1/... (вставь через Ctrl+V или кнопку ниже)".to_string()
            } else if input.len() > 86 {
                format!("{}…{}  ({} симв.)", &input[..52], &input[input.len() - 20..], input.len())
            } else {
                input.clone()
            };
            let input_empty = input.is_empty();
            let can_submit = !*busy && !input.trim().is_empty();
            let status_el = status.as_ref().map(|res| {
                let (txt, col) = match res {
                    Ok(m) => (m.clone(), c(0x4ade80ff)),
                    Err(e) => (e.clone(), c(0xf87171ff)),
                };
                div()
                    .w_full()
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .bg(c(0xffffff0a))
                    .text_size(px(12.))
                    .text_color(col)
                    .child(txt)
            });

            div()
                .w(px(390.))
                .p(px(22.))
                .rounded(px(22.))
                .bg(c(0x141720f2))
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(18.), c(0x00000090)).blur_radius(px(40.)),
                    gpui::BoxShadow::new(px(0.), px(1.), c(0xffffff1a)).inset(),
                ])
                .flex()
                .flex_col()
                .gap(px(12.))
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(17.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(WHITE))
                                .child(title),
                        )
                        .child(
                            div()
                                .id("transfer-close-x")
                                .size(px(28.))
                                .rounded_full()
                                .bg(c(0xffffff14))
                                .hover(|s| s.bg(c(0xffffff28)))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_transfer_modal(cx);
                                }))
                                .child(icons::icon(icons::X_ICON, 13.0, c(TEXT_SECONDARY))),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(c(TEXT_SECONDARY))
                        .child("Вставь ссылку cosmos:// (поддерживаются списки любого размера)."),
                )
                .child(
                    div()
                        .w_full()
                        .min_h(px(44.))
                        .px(px(12.))
                        .py(px(10.))
                        .rounded(px(12.))
                        .bg(c(0x00000060))
                        .text_size(px(12.))
                        .text_color(if input_empty { c(TEXT_MUTED) } else { c(TEXT_PRIMARY) })
                        .overflow_hidden()
                        .child(display_text),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(8.))
                        .child(
                            div()
                                .id("transfer-paste-btn")
                                .flex_1()
                                .py(px(9.))
                                .rounded_full()
                                .bg(c(BG_PILL))
                                .hover(|s| s.bg(c(0xffffff28)))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(c(WHITE))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(item) = cx.read_from_clipboard() {
                                        if let Some(text) = item.text() {
                                            this.set_transfer_import_input(text, cx);
                                        }
                                    }
                                }))
                                .child("Вставить из буфера"),
                        )
                        .child(
                            div()
                                .id("transfer-import-submit")
                                .flex_1()
                                .py(px(9.))
                                .rounded_full()
                                .bg(if can_submit { c(WHITE) } else { c(BG_SURFACE) })
                                .when(can_submit, |el| el.hover(|s| s.bg(c(0xffffffff))))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(13.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(if can_submit {
                                    c(TEXT_DARK)
                                } else {
                                    c(TEXT_MUTED)
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.submit_transfer_import(cx);
                                }))
                                .child(if *busy {
                                    "Загружаем..."
                                } else {
                                    "Импортировать"
                                }),
                        ),
                )
                .when_some(status_el, |el, s| el.child(s))
        }
    };

    let _ = app;
    div()
        .id("transfer-modal-backdrop")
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
            gpui::MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.close_transfer_modal(cx);
            }),
        )
        .child(card)
}

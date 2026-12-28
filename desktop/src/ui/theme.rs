use gpui::{div, prelude::*, px, AnyElement, Hsla, IntoElement, SharedString};

// ══════════════════════════════════════════════════════════════════════════════
// Cosmos Unified Design System — single source of truth across ALL views
// ══════════════════════════════════════════════════════════════════════════════

// 1. Canvas & Frosted Surfaces
pub const BG_BASE: u32 = 0x0c0d10ff;
pub const BG_SIDEBAR: u32 = 0x0a0b1096;
pub const BG_PLAYER: u32 = 0x0c0e13b0;

pub const SURFACE_1: u32 = 0xffffff09;       // quiet resting card
pub const SURFACE_2: u32 = 0xffffff0f;       // grouped card / input / panel
pub const SURFACE_3: u32 = 0xffffff17;       // pill / hover / chip
pub const SURFACE_ACTIVE: u32 = 0xffffff24;  // active nav / pressed
pub const SURFACE_GLASS_DARK: u32 = 0x0c0f16b8;

// Compatibility aliases used across existing views (mapped strictly to the tokens above)
pub const BG_CARD: u32 = SURFACE_1;
pub const BG_CARD_HOVER: u32 = SURFACE_3;
pub const BG_SURFACE: u32 = SURFACE_2;
pub const BG_SURFACE_HOVER: u32 = SURFACE_3;
pub const BG_NAV_ACTIVE: u32 = SURFACE_ACTIVE;
pub const BG_NAV_HOVER: u32 = SURFACE_2;
pub const BG_PILL: u32 = SURFACE_3;
pub const BG_PILL_HOVER: u32 = SURFACE_ACTIVE;

// Hairline dividers & subtle focus rims
pub const BORDER_HAIR: u32 = 0xffffff12;
pub const BORDER_FOCUS: u32 = 0xffffff40;

// 2. Typography Colors
pub const WHITE: u32 = 0xf5f7fbff;
pub const TEXT_PRIMARY: u32 = 0xf3f5f8ff;
pub const TEXT_SECONDARY: u32 = 0xebf0f8a6;
pub const TEXT_MUTED: u32 = 0xdce2ee6e;
pub const TEXT_DARK: u32 = 0x0b0d11ff;

// 3. Semantic Accents
pub const HEART: u32 = 0xff5b77ff;
pub const DANGER: u32 = 0xff5b77ff;
pub const DANGER_BG: u32 = 0xff5b7726;
pub const DANGER_BG_HOVER: u32 = 0xff5b7740;
pub const SUCCESS: u32 = 0x4ade80ff;
pub const STATUS_WARN: u32 = 0xd4a259ff;

// macOS Monterey traffic lights
#[allow(dead_code)]
pub const TL_CLOSE: u32 = 0xff5f56ff;
#[allow(dead_code)]
pub const TL_MIN: u32 = 0xffbd2eff;
#[allow(dead_code)]
pub const TL_MAX: u32 = 0x27c93fff;

// 4. Unified Spacing Scale
pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_MD: f32 = 12.0;
pub const SPACE_LG: f32 = 16.0;
pub const SPACE_XL: f32 = 22.0;

// 5. Unified Radius Scale
pub const RADIUS_SM: f32 = 8.0;   // small icons, row covers, compact inputs
pub const RADIUS_MD: f32 = 12.0;  // cards, track rows, album covers
pub const RADIUS_LG: f32 = 16.0;  // section cards, player bar, modals
pub const RADIUS_XL: f32 = 22.0;  // hero banner

// 6. Unified Typography Scale
pub const TYPE_PAGE: f32 = 26.0;
pub const TYPE_SECTION: f32 = 16.0;
pub const TYPE_TITLE: f32 = 13.5;
pub const TYPE_BODY: f32 = 13.0;
pub const TYPE_SUB: f32 = 12.0;
pub const TYPE_CAPTION: f32 = 11.0;

#[inline]
pub fn c(hex: u32) -> Hsla {
    rgba_to_hsla(hex)
}

#[inline]
fn rgba_to_hsla(hex: u32) -> Hsla {
    gpui::rgba(hex).into()
}

// ══════════════════════════════════════════════════════════════════════════════
// Shared Design-System Primitives
// ══════════════════════════════════════════════════════════════════════════════

/// Clean flat white primary pill button (no glossy glass bevel).
pub fn btn_primary_style(el: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
    el.flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .px(px(16.))
        .py(px(7.))
        .rounded_full()
        .cursor_pointer()
        .bg(c(WHITE))
        .hover(|s| s.opacity(0.90))
        .text_size(px(TYPE_SUB + 0.5))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(c(TEXT_DARK))
}

/// Uniform frosted secondary pill button.
pub fn btn_secondary_style(el: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
    el.flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .px(px(13.))
        .py(px(6.5))
        .rounded_full()
        .cursor_pointer()
        .bg(c(SURFACE_3))
        .hover(|s| s.bg(c(SURFACE_ACTIVE)))
        .text_size(px(TYPE_SUB))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(c(TEXT_PRIMARY))
}

/// Uniform muted rose danger pill button.
pub fn btn_danger_style(el: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
    el.flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .px(px(12.))
        .py(px(6.))
        .rounded_full()
        .cursor_pointer()
        .bg(c(DANGER_BG))
        .hover(|s| s.bg(c(DANGER_BG_HOVER)))
        .text_size(px(TYPE_SUB))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(c(DANGER))
}

/// Crisp iOS/macOS style pill toggle switch (38×22 px) — replaces flat text "Вкл/Выкл" buttons.
pub fn toggle_switch(id: impl Into<SharedString>, on: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .w(px(40.))
        .h(px(22.))
        .p(px(2.))
        .rounded_full()
        .cursor_pointer()
        .flex()
        .flex_row()
        .items_center()
        .justify_end()
        .when(!on, |el| el.justify_start())
        .bg(if on { c(WHITE) } else { c(0xffffff22) })
        .shadow(vec![gpui::BoxShadow::new(px(0.), px(1.), c(0x00000038))
            .blur_radius(px(3.))
            .inset()])
        .hover(|s| s.opacity(0.92))
        .child(
            div()
                .size(px(18.))
                .rounded_full()
                .bg(if on { c(TEXT_DARK) } else { c(0xffffffcc) })
                .shadow(vec![gpui::BoxShadow::new(px(0.), px(1.), c(0x00000050))
                    .blur_radius(px(3.))]),
        )
}

/// Uniform airy translucent grouped section card matching Cosmos's calm matte aesthetic.
pub fn group_card(title: &str, subtitle: Option<&str>, rows: Vec<AnyElement>) -> impl IntoElement {
    let mut card = div()
        .w_full()
        .rounded(px(RADIUS_LG))
        .bg(c(SURFACE_1))
        .overflow_hidden()
        .flex()
        .flex_col();

    let count = rows.len();
    for (i, row) in rows.into_iter().enumerate() {
        card = card.child(row);
        if i + 1 < count {
            card = card.child(div().mx(px(SPACE_LG)).h(px(1.)).bg(c(0xffffff0a)));
        }
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .px(px(6.))
                .flex()
                .flex_row()
                .items_baseline()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .text_size(px(TYPE_CAPTION))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(c(TEXT_MUTED))
                        .child(title.to_uppercase()),
                )
                .when_some(subtitle.map(|s| s.to_string()), |el, sub| {
                    el.child(
                        div()
                            .text_size(px(TYPE_CAPTION))
                            .text_color(c(0xdce2ee52))
                            .child(sub),
                    )
                }),
        )
        .child(card)
}

/// Clean compact borderless settings row: bare subtle icon, title + description on left, control on right.
pub fn settings_row(
    icon_bytes: &'static [u8],
    title: impl Into<SharedString>,
    desc: impl Into<SharedString>,
    control: AnyElement,
) -> AnyElement {
    div()
        .w_full()
        .px(px(SPACE_LG))
        .py(px(11.))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(SPACE_LG))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .w(px(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(crate::icons::icon(icon_bytes, 15.0, c(TEXT_SECONDARY))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(1.5))
                        .child(
                            div()
                                .text_size(px(TYPE_BODY))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(c(TEXT_PRIMARY))
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(title.into()),
                        )
                        .child(
                            div()
                                .text_size(px(TYPE_CAPTION))
                                .text_color(c(TEXT_MUTED))
                                .child(desc.into()),
                        ),
                ),
        )
        .child(div().flex_shrink_0().child(control))
        .into_any_element()
}

/// Uniform compact segmented control option.
pub fn seg_option(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    active: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .px(px(11.))
        .py(px(5.))
        .rounded_full()
        .cursor_pointer()
        .bg(if active { c(WHITE) } else { c(0x00000000) })
        .hover(|s| {
            s.bg(if active {
                c(WHITE)
            } else {
                c(SURFACE_3)
            })
        })
        .text_size(px(TYPE_CAPTION))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(if active { c(TEXT_DARK) } else { c(TEXT_SECONDARY) })
        .child(label.into())
}

pub fn format_time(sec: f64) -> String {
    if !sec.is_finite() || sec < 0.0 {
        return "0:00".to_string();
    }
    let total = sec.floor() as u64;
    let m = total / 60;
    let s = total % 60;
    format!("{}:{:02}", m, s)
}

pub fn format_plays(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        if n >= 100_000 {
            format!("{}K", n / 1_000)
        } else {
            format!("{:.1}K", n as f64 / 1_000.0)
        }
    } else {
        n.to_string()
    }
}

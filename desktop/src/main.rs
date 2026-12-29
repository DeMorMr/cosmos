#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod backend;
mod cosmos_link;
mod discord_rpc;
mod downloader;
mod fonts;
mod icons;
mod images;
mod media;
mod tray;
mod ui;
mod updater;
mod vibe;

pub use backend::{db, models, providers, AppState};

use gpui::{
    px, size, App, AppContext, Application, Bounds, SharedString, TitlebarOptions,
    WindowBackgroundAppearance, WindowBounds, WindowOptions,
};
use std::sync::Arc;
use ui::CosmosApp;

fn main() {
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("cosmos-tokio")
            .build()
            .expect("failed to build tokio runtime"),
    );

    let state = AppState::init(&rt).expect("failed to initialize Cosmos backend state");

    Application::with_platform(gpui_platform::current_platform(false))
        .with_assets(icons::CosmosIconAssets)
        .run(move |cx: &mut App| {
        fonts::load_embedded_fonts(cx);

        cx.on_window_closed(|cx, _window_id| {
            // Only quit when the last window closes; Dock window can stay open independently
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1240.), px(816.)), cx);
        let state_c = state.clone();
        let rt_c = rt.clone();

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(860.), px(560.))),
                window_background: WindowBackgroundAppearance::Opaque,
                titlebar: Some(TitlebarOptions {
                    title: Some(SharedString::from("Cosmos")),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                ..Default::default()
            },
            move |window, cx| {
                tray::configure_clean_window(window);
                cx.new(|cx| CosmosApp::new(state_c, rt_c, window, cx))
            },
        )
        .detach();

        cx.activate(true);
    });
}

use gpui::App;
use std::borrow::Cow;

static INTER_400: &[u8] = include_bytes!("../assets/fonts/inter-400.ttf");
static INTER_500: &[u8] = include_bytes!("../assets/fonts/inter-500.ttf");
static INTER_600: &[u8] = include_bytes!("../assets/fonts/inter-600.ttf");
static INTER_700: &[u8] = include_bytes!("../assets/fonts/inter-700.ttf");
static INTER_800: &[u8] = include_bytes!("../assets/fonts/inter-800.ttf");

/// Registers all 5 weights of Inter Cosmos (Inter Display v4.1 derivative with
/// tight -0.018em baked tracking and 0.945x cap height, SIL OFL 1.1) inside GPUI.
pub fn load_embedded_fonts(cx: &App) {
    let fonts = vec![
        Cow::Borrowed(INTER_400),
        Cow::Borrowed(INTER_500),
        Cow::Borrowed(INTER_600),
        Cow::Borrowed(INTER_700),
        Cow::Borrowed(INTER_800),
    ];
    if let Err(err) = cx.text_system().add_fonts(fonts) {
        eprintln!("[cosmos] Failed to load embedded Inter Cosmos fonts: {err}");
    }
}

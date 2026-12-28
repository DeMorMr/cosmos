use gpui::App;
use std::borrow::Cow;

static INTER_400: &[u8] = include_bytes!("../assets/fonts/inter-400.ttf");
static INTER_500: &[u8] = include_bytes!("../assets/fonts/inter-500.ttf");
static INTER_600: &[u8] = include_bytes!("../assets/fonts/inter-600.ttf");
static INTER_700: &[u8] = include_bytes!("../assets/fonts/inter-700.ttf");
static INTER_800: &[u8] = include_bytes!("../assets/fonts/inter-800.ttf");

/// Registers all 5 weights of Inter directly inside GPUI's text system
/// so typography renders crisply and consistently at every size.
pub fn load_embedded_fonts(cx: &App) {
    let fonts = vec![
        Cow::Borrowed(INTER_400),
        Cow::Borrowed(INTER_500),
        Cow::Borrowed(INTER_600),
        Cow::Borrowed(INTER_700),
        Cow::Borrowed(INTER_800),
    ];
    let _ = cx.text_system().add_fonts(fonts);
}

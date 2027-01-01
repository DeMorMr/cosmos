#[cfg(target_os = "windows")]
mod inner {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::OnceLock;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyIcon, DispatchMessageW, GetMessageW, IsZoomed,
        LoadImageW, RegisterClassW, ShowWindowAsync, TranslateMessage, HICON, IMAGE_ICON,
        LR_DEFAULTSIZE, LR_LOADFROMFILE, MSG, SW_MAXIMIZE, SW_RESTORE, WM_APP, WM_LBUTTONUP,
        WM_RBUTTONUP, WNDCLASSW,
    };

    const WM_TRAY: u32 = WM_APP + 42;

    #[derive(Debug, Clone, Copy)]
    pub enum TrayEvent {
        ToggleDock,
    }

    static TRAY_TX: OnceLock<async_channel::Sender<TrayEvent>> = OnceLock::new();

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    /// Proper maximize/restore toggle on Windows (GPUI's `zoom_window()` only maximizes).
    pub fn toggle_maximize_window(window: &gpui::Window) {
        let Ok(wh) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let hwnd = match wh.as_raw() {
            RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut std::ffi::c_void),
            _ => return,
        };
        unsafe {
            let cmd = if IsZoomed(hwnd).as_bool() {
                SW_RESTORE
            } else {
                SW_MAXIMIZE
            };
            let _ = ShowWindowAsync(hwnd, cmd);
        }
    }

    /// Eliminates Windows 11 top DWM shadow/border hairline and enforces clean rounded corners.
    pub fn configure_clean_window(window: &gpui::Window) {
        let Ok(wh) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let hwnd = match wh.as_raw() {
            RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut std::ffi::c_void),
            _ => return,
        };
        unsafe {
            let no_border = COLORREF(DWMWA_COLOR_NONE);
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                &no_border as *const _ as *const _,
                std::mem::size_of_val(&no_border) as u32,
            );
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &round as *const _ as *const _,
                std::mem::size_of_val(&round) as u32,
            );
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_TRAY {
            let ev = (lparam.0 & 0xffff) as u32;
            // Match Tauri tray UX 1:1: NO ugly white Win32 popup menu — left & right click toggle the dark square TrayDock!
            if ev == WM_LBUTTONUP || ev == WM_RBUTTONUP {
                if let Some(tx) = TRAY_TX.get() {
                    let _ = tx.try_send(TrayEvent::ToggleDock);
                }
                return LRESULT(0);
            }
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    pub fn spawn_tray_icon(tx: async_channel::Sender<TrayEvent>) {
        let _ = TRAY_TX.set(tx);
        std::thread::Builder::new()
            .name("cosmos-tray".to_string())
            .spawn(|| unsafe {
                let class_name = wide("CosmosGpuiTrayWnd");
                let hinst = GetModuleHandleW(None).unwrap_or_default();
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(tray_wnd_proc),
                    hInstance: hinst.into(),
                    lpszClassName: PCWSTR(class_name.as_ptr()),
                    ..Default::default()
                };
                RegisterClassW(&wc);
                let Ok(hwnd) = CreateWindowExW(
                    Default::default(),
                    PCWSTR(class_name.as_ptr()),
                    PCWSTR::null(),
                    Default::default(),
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    Some(hinst.into()),
                    None,
                ) else {
                    return;
                };

                let ico_path = wide(r"E:\cosmos\src-tauri\icons\icon.ico");
                let hicon = LoadImageW(
                    None,
                    PCWSTR(ico_path.as_ptr()),
                    IMAGE_ICON,
                    0,
                    0,
                    LR_LOADFROMFILE | LR_DEFAULTSIZE,
                )
                .map(|h| HICON(h.0))
                .unwrap_or_default();

                let mut nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: hwnd,
                    uID: 1,
                    uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                    uCallbackMessage: WM_TRAY,
                    hIcon: hicon,
                    ..Default::default()
                };
                let tip = wide("Cosmos");
                for (i, ch) in tip.iter().enumerate().take(nid.szTip.len() - 1) {
                    nid.szTip[i] = *ch;
                }
                let _ = Shell_NotifyIconW(NIM_ADD, &nid);

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                if !hicon.is_invalid() {
                    let _ = DestroyIcon(hicon);
                }
            })
            .ok();
    }
}

#[cfg(target_os = "windows")]
pub use inner::{configure_clean_window, spawn_tray_icon, toggle_maximize_window, TrayEvent};

#[cfg(not(target_os = "windows"))]
#[derive(Debug, Clone, Copy)]
pub enum TrayEvent {
    ToggleDock,
}

#[cfg(target_os = "linux")]
pub fn configure_clean_window(_window: &gpui::Window) {
    let Some(data_dir) = dirs::data_local_dir() else {
        return;
    };
    let icon_dir = data_dir.join("icons/hicolor/256x256/apps");
    let app_dir = data_dir.join("applications");
    let icon_path = icon_dir.join("cosmos-gpui.png");
    let desktop_path = app_dir.join("cosmos-gpui.desktop");

    let _ = std::fs::create_dir_all(&icon_dir);
    let _ = std::fs::create_dir_all(&app_dir);
    let _ = std::fs::write(&icon_path, include_bytes!("../assets/icons/cosmos.png"));

    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "cosmos-gpui".to_string());

    let desktop = format!(
        "[Desktop Entry]\nType=Application\nName=Cosmos\nExec={}\nIcon={}\nCategories=AudioVideo;Audio;Player;\nStartupWMClass=cosmos-gpui\n",
        exe,
        icon_path.to_string_lossy()
    );
    let _ = std::fs::write(&desktop_path, desktop);
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub fn configure_clean_window(_window: &gpui::Window) {}

#[cfg(not(target_os = "windows"))]
pub fn toggle_maximize_window(window: &gpui::Window) {
    window.zoom_window();
}

#[cfg(target_os = "linux")]
pub fn spawn_tray_icon(tx: async_channel::Sender<TrayEvent>) {
    use ksni::{menu::StandardItem, Icon, MenuItem, Tray, TrayService};

    struct CosmosTray {
        tx: async_channel::Sender<TrayEvent>,
        icon: Vec<Icon>,
    }

    impl Tray for CosmosTray {
        fn id(&self) -> String {
            "cosmos-gpui".into()
        }

        fn title(&self) -> String {
            "Cosmos".into()
        }

        fn icon_pixmap(&self) -> Vec<Icon> {
            self.icon.clone()
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            let _ = self.tx.try_send(TrayEvent::ToggleDock);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            vec![StandardItem {
                label: "Toggle Dock".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.try_send(TrayEvent::ToggleDock);
                }),
                ..Default::default()
            }
            .into()]
        }
    }

    let icon = image::load_from_memory(include_bytes!("../assets/icons/cosmos.png"))
        .map(|img| {
            let rgba = img.resize(32, 32, image::imageops::FilterType::Lanczos3).to_rgba8();
            let (width, height) = rgba.dimensions();
            let mut argb = Vec::with_capacity((width * height * 4) as usize);
            for px in rgba.pixels() {
                argb.push(px[3]);
                argb.push(px[0]);
                argb.push(px[1]);
                argb.push(px[2]);
            }
            vec![Icon {
                width: width as i32,
                height: height as i32,
                data: argb,
            }]
        })
        .unwrap_or_default();

    TrayService::new(CosmosTray { tx, icon }).spawn();
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub fn spawn_tray_icon(_tx: async_channel::Sender<TrayEvent>) {}

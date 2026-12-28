#[cfg(target_os = "windows")]
mod inner {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use souvlaki::{
        MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition,
        PlatformConfig, SeekDirection,
    };
    use std::time::Duration;

    pub enum MediaAction {
        Play,
        Pause,
        Toggle,
        Next,
        Prev,
        Stop,
        SeekTo(f64),
        SeekBy(f64),
    }

    pub struct SystemMedia {
        controls: MediaControls,
        last_meta_key: String,
        last_playing: Option<bool>,
        last_pos_bucket: u64,
    }

    impl SystemMedia {
        pub fn attach_to_window(
            window: &gpui::Window,
            tx: async_channel::Sender<MediaAction>,
        ) -> Option<Self> {
            let wh = HasWindowHandle::window_handle(window).ok()?;
            let hwnd_ptr = match wh.as_raw() {
                RawWindowHandle::Win32(h) => h.hwnd.get() as *mut std::ffi::c_void,
                _ => return None,
            };
            let config = PlatformConfig {
                dbus_name: "cosmos_gpui",
                display_name: "Cosmos",
                hwnd: Some(hwnd_ptr),
            };
            let mut controls = MediaControls::new(config).ok()?;
            controls
                .attach(move |ev: MediaControlEvent| {
                    let act = match ev {
                        MediaControlEvent::Play => Some(MediaAction::Play),
                        MediaControlEvent::Pause => Some(MediaAction::Pause),
                        MediaControlEvent::Toggle => Some(MediaAction::Toggle),
                        MediaControlEvent::Next => Some(MediaAction::Next),
                        MediaControlEvent::Previous => Some(MediaAction::Prev),
                        MediaControlEvent::Stop => Some(MediaAction::Stop),
                        MediaControlEvent::SetPosition(p) => {
                            Some(MediaAction::SeekTo(p.0.as_secs_f64()))
                        }
                        MediaControlEvent::SeekBy(dir, d) => {
                            let delta = match dir {
                                SeekDirection::Forward => d.as_secs_f64(),
                                SeekDirection::Backward => -d.as_secs_f64(),
                            };
                            Some(MediaAction::SeekBy(delta))
                        }
                        _ => None,
                    };
                    if let Some(a) = act {
                        let _ = tx.try_send(a);
                    }
                })
                .ok()?;

            Some(Self {
                controls,
                last_meta_key: String::new(),
                last_playing: None,
                last_pos_bucket: u64::MAX,
            })
        }

        pub fn update(
            &mut self,
            title: &str,
            artist: &str,
            album: Option<&str>,
            cover_url: Option<&str>,
            duration_sec: f64,
            position_sec: f64,
            is_playing: bool,
        ) {
            let meta_key = format!("{}|{}|{}|{}", title, artist, album.unwrap_or(""), cover_url.unwrap_or(""));
            if meta_key != self.last_meta_key {
                self.last_meta_key = meta_key;
                let _ = self.controls.set_metadata(MediaMetadata {
                    title: Some(title),
                    artist: Some(artist),
                    album,
                    cover_url,
                    duration: if duration_sec > 0.0 {
                        Some(Duration::from_secs_f64(duration_sec))
                    } else {
                        None
                    },
                });
            }

            let pos_bucket = position_sec.floor() as u64;
            if self.last_playing != Some(is_playing) || self.last_pos_bucket != pos_bucket {
                self.last_playing = Some(is_playing);
                self.last_pos_bucket = pos_bucket;
                let progress = Some(MediaPosition(Duration::from_secs_f64(position_sec.max(0.0))));
                let playback = if is_playing {
                    MediaPlayback::Playing { progress }
                } else {
                    MediaPlayback::Paused { progress }
                };
                let _ = self.controls.set_playback(playback);
            }
        }
    }
}

#[cfg(target_os = "windows")]
pub use inner::{MediaAction, SystemMedia};

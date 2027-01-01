use parking_lot::Mutex;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscordStatus {
    Disabled,
    NeedsAppId,
    WaitingForDiscord,
    Connected,
    Error(String),
}

impl DiscordStatus {
    pub fn label(&self) -> String {
        match self {
            DiscordStatus::Disabled => "Выключено".to_string(),
            DiscordStatus::NeedsAppId => "Нужен Application ID".to_string(),
            DiscordStatus::WaitingForDiscord => "Discord не обнаружен".to_string(),
            DiscordStatus::Connected => "Подключено к Discord".to_string(),
            DiscordStatus::Error(e) => format!("Ошибка: {}", e),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DiscordEvent {
    Join {
        track_id: String,
        seek_sec: f64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiscordPresenceData {
    pub enabled: bool,
    pub app_id: String,
    /// Modern Discord IPC `status_display_type`: 0 = Name ("Cosmos"), 1 = State (Artist), 2 = Details (Track)
    pub display_mode: u8,
    /// Experimental: publish `party` + `secrets.join` (`type: 0` Playing) for Discord chat invites (`+` / Join)
    pub invite_mode: bool,
    pub track_id: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album_line: Option<String>,
    pub cover_url: Option<String>,
    pub track_url: Option<String>,
    pub position_sec: f64,
    pub duration_sec: f64,
    pub is_playing: bool,
    pub bpm: Option<f32>,
    pub is_automix: bool,
}

impl Default for DiscordPresenceData {
    fn default() -> Self {
        Self {
            enabled: true,
            app_id: String::new(),
            display_mode: 1,
            invite_mode: false,
            track_id: None,
            title: None,
            artist: None,
            album_line: None,
            cover_url: None,
            track_url: None,
            position_sec: 0.0,
            duration_sec: 0.0,
            is_playing: false,
            bpm: None,
            is_automix: false,
        }
    }
}

pub struct DiscordRpc {
    tx: mpsc::Sender<DiscordPresenceData>,
    status: Arc<Mutex<DiscordStatus>>,
}

impl DiscordRpc {
    pub fn new(event_tx: async_channel::Sender<DiscordEvent>) -> Self {
        let (tx, rx) = mpsc::channel::<DiscordPresenceData>();
        let status = Arc::new(Mutex::new(DiscordStatus::WaitingForDiscord));
        let st_bg = status.clone();

        std::thread::Builder::new()
            .name("cosmos-discord-rpc".to_string())
            .spawn(move || rpc_thread_main(rx, st_bg, event_tx))
            .ok();

        Self { tx, status }
    }

    pub fn update(&self, data: DiscordPresenceData) {
        let _ = self.tx.send(data);
    }

    pub fn status(&self) -> DiscordStatus {
        self.status.lock().clone()
    }
}

/// Built-in public Discord Application ID for Cosmos (zero setup required for users!).
pub const DEFAULT_DISCORD_APP_ID: &str = "1586350879940939838";

fn clean_app_id(raw: &str) -> Option<String> {
    let s = raw.trim();
    let effective = if s.is_empty() {
        DEFAULT_DISCORD_APP_ID
    } else {
        s
    };
    if effective.len() >= 15 && effective.len() <= 24 && effective.chars().all(|c| c.is_ascii_digit()) {
        Some(effective.to_string())
    } else {
        None
    }
}

fn clamp_discord_str(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    let count = trimmed.chars().count();
    if count == 0 {
        return " ".to_string();
    }
    if count == 1 {
        // Discord requires details/state >= 2 chars
        return format!("{} ", trimmed);
    }
    if count > max_chars {
        let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    } else {
        trimmed.to_string()
    }
}

fn clean_shareable_track_id(raw: &str) -> Option<(String, String)> {
    let s = raw.trim();
    let digits = s.strip_prefix("sc_").unwrap_or(s);
    if !digits.is_empty() && digits.len() <= 16 && digits.chars().all(|c| c.is_ascii_digit()) {
        Some((format!("sc_{}", digits), digits.to_string()))
    } else {
        None
    }
}

fn log_rpc(msg: &str) {
    use std::fs::OpenOptions;
    let path = std::path::Path::new("discord_rpc.log");
    // Rotate log if it grows past 256 KB so it never bloats disk
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() > 256 * 1024 {
            let _ = std::fs::write(path, "");
        }
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{}] {}", ts, msg);
    }
}

fn build_join_secret(track_id: &str, start_ms: i64) -> Option<(String, String)> {
    let (canonical, digits) = clean_shareable_track_id(track_id)?;
    let secret = format!("c1:{}:{}", canonical, start_ms);
    if secret.len() <= 128 {
        Some((secret, digits))
    } else {
        None
    }
}

fn parse_join_secret(secret: &str) -> Option<(String, f64)> {
    let mut parts = secret.trim().split(':');
    if parts.next()? != "c1" {
        return None;
    }
    let raw_id = parts.next()?;
    let start_ms: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || start_ms < 1_600_000_000_000 {
        return None;
    }
    let (canonical, _) = clean_shareable_track_id(raw_id)?;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(start_ms);
    let seek_sec = ((now_ms - start_ms) as f64 / 1000.0).clamp(0.0, 60.0 * 60.0 * 6.0);
    Some((canonical, seek_sec))
}

#[cfg(target_os = "windows")]
fn register_discord_launch_scheme(app_id: &str) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if !(app_id.len() >= 15 && app_id.len() <= 24 && app_id.chars().all(|c| c.is_ascii_digit())) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe_str = exe.to_string_lossy().to_string();
    let base = format!(r"HKCU\Software\Classes\discord-{}", app_id);
    let cmds: Vec<Vec<String>> = vec![
        vec!["add".into(), base.clone(), "/ve".into(), "/d".into(), format!("URL:Run game {} protocol", app_id), "/f".into()],
        vec!["add".into(), base.clone(), "/v".into(), "URL Protocol".into(), "/d".into(), "".into(), "/f".into()],
        vec!["add".into(), format!(r"{}\DefaultIcon", base), "/ve".into(), "/d".into(), format!("\"{}\",0", exe_str), "/f".into()],
        vec!["add".into(), format!(r"{}\shell\open\command", base), "/ve".into(), "/d".into(), format!("\"{}\" \"%1\"", exe_str), "/f".into()],
    ];
    for args in cmds {
        let _ = std::process::Command::new(r"C:\Windows\System32\reg.exe")
            .args(&args)
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
}

#[cfg(not(target_os = "windows"))]
fn register_discord_launch_scheme(_app_id: &str) {}

#[cfg(target_os = "windows")]
type IpcPipe = std::fs::File;

#[cfg(unix)]
type IpcPipe = std::os::unix::net::UnixStream;

#[cfg(target_os = "windows")]
fn peek_available_bytes(file: &IpcPipe) -> Option<usize> {
    use std::os::windows::io::AsRawHandle;
    extern "system" {
        fn PeekNamedPipe(
            h_named_pipe: *mut std::ffi::c_void,
            lp_buffer: *mut u8,
            n_buffer_size: u32,
            lp_bytes_read: *mut u32,
            lp_total_bytes_avail: *mut u32,
            lp_bytes_left_this_message: *mut u32,
        ) -> i32;
    }
    let mut avail: u32 = 0;
    let ok = unsafe {
        PeekNamedPipe(
            file.as_raw_handle(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            &mut avail,
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        Some(avail as usize)
    } else {
        // Broken / closed / disconnected pipe!
        None
    }
}

fn is_valid_https(u: &str) -> bool {
    u.starts_with("https://") && u.len() <= 250
}

#[cfg(target_os = "windows")]
fn open_and_handshake_discord(app_id: &str) -> Result<IpcPipe, Option<String>> {
    use std::fs::OpenOptions;
    let mut last_err: Option<String> = None;
    for i in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{}", i);
        let Ok(mut file) = OpenOptions::new().read(true).write(true).open(&path) else {
            continue;
        };
        let hs = json!({
            "v": 1,
            "client_id": app_id
        });
        if write_frame(&mut file, 0, &hs).is_ok() && read_frame_drain(&mut file).is_ok() {
            return Ok(file);
        }
        last_err = Some("Handshake отклонен".to_string());
    }
    Err(last_err)
}

#[cfg(unix)]
fn open_and_handshake_discord(app_id: &str) -> Result<IpcPipe, Option<String>> {
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;

    let mut dirs: Vec<PathBuf> = Vec::new();
    for var in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        if let Ok(val) = std::env::var(var) {
            if !val.is_empty() {
                let p = PathBuf::from(&val);
                if !dirs.contains(&p) {
                    dirs.push(p.clone());
                }
                if var == "XDG_RUNTIME_DIR" {
                    dirs.push(p.join("app/com.discordapp.Discord"));
                    dirs.push(p.join("snap.discord"));
                }
            }
        }
    }
    let tmp = PathBuf::from("/tmp");
    if !dirs.contains(&tmp) {
        dirs.push(tmp);
    }

    let mut last_err: Option<String> = None;
    for dir in dirs {
        for i in 0..10 {
            let path = dir.join(format!("discord-ipc-{}", i));
            let Ok(mut stream) = UnixStream::connect(&path) else {
                continue;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
            let hs = json!({
                "v": 1,
                "client_id": app_id
            });
            if write_frame(&mut stream, 0, &hs).is_ok() && read_frame_drain(&mut stream).is_ok() {
                let _ = stream.set_read_timeout(None);
                let _ = stream.set_write_timeout(None);
                return Ok(stream);
            }
            last_err = Some("Handshake отклонен".to_string());
        }
    }
    Err(last_err)
}

fn write_frame(pipe: &mut IpcPipe, opcode: u32, payload: &Value) -> std::io::Result<()> {
    let body = serde_json::to_vec(payload)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let mut header = [0u8; 8];
    header[0..4].copy_from_slice(&opcode.to_le_bytes());
    header[4..8].copy_from_slice(&(body.len() as u32).to_le_bytes());
    pipe.write_all(&header)?;
    pipe.write_all(&body)?;
    pipe.flush()
}

fn read_frame_drain(pipe: &mut IpcPipe) -> std::io::Result<(u32, String)> {
    let mut header = [0u8; 8];
    pipe.read_exact(&mut header)?;
    let op = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len > 256 * 1024 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "oversized discord rpc frame",
        ));
    }
    let mut buf = vec![0u8; len];
    pipe.read_exact(&mut buf)?;
    Ok((op, String::from_utf8_lossy(&buf).to_string()))
}

#[cfg(unix)]
fn try_read_frame_nonblocking(pipe: &mut IpcPipe) -> Result<Option<(u32, String)>, ()> {
    if pipe.set_nonblocking(true).is_err() {
        return Err(());
    }
    let mut header = [0u8; 8];
    let res = match pipe.read(&mut header) {
        Ok(0) => Err(()),
        Ok(n) => {
            let _ = pipe.set_nonblocking(false);
            if n < 8 && pipe.read_exact(&mut header[n..]).is_err() {
                return Err(());
            }
            let op = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
            let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
            if len > 256 * 1024 {
                return Err(());
            }
            let mut buf = vec![0u8; len];
            if pipe.read_exact(&mut buf).is_err() {
                return Err(());
            }
            Ok(Some((op, String::from_utf8_lossy(&buf).to_string())))
        }
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
        Err(_) => Err(()),
    };
    let _ = pipe.set_nonblocking(false);
    res
}

fn build_set_activity_payload(data: &DiscordPresenceData) -> Value {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos().to_string())
        .unwrap_or_else(|_| "1".to_string());

    let (Some(title), Some(artist)) = (data.title.as_deref(), data.artist.as_deref()) else {
        return json!({
            "cmd": "SET_ACTIVITY",
            "args": {
                "pid": std::process::id(),
                "activity": Value::Null
            },
            "nonce": nonce
        });
    };

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let start_ms = now_ms - (data.position_sec.max(0.0) * 1000.0) as i64;
    let join_bundle = if data.invite_mode {
        data.track_id
            .as_deref()
            .and_then(|tid| build_join_secret(tid, start_ms))
    } else {
        None
    };

    // Discord's desktop UI only enables the `+` chat invite button on `type: 0` (PLAYING)
    let mut pipe: Option<IpcPipe> = None;
    // Using `name = title`, `details = artist`, `state = "Слушать вместе"` keeps the card super clean!
    let mut activity = if let Some((join_secret, _digits)) = join_bundle {
        json!({
            "type": 0,
            "name": clamp_discord_str(title, 128),
            "details": clamp_discord_str(artist, 128),
            "state": "Слушать вместе",
            "instance": true,
            "party": {
                "id": "cosmos-listen-session",
                "size": [1, 10]
            },
            "secrets": {
                "join": join_secret
            }
        })
    } else {
        json!({
            "type": 2,
            "status_display_type": data.display_mode.min(2),
            "details": clamp_discord_str(title, 128),
            "state": clamp_discord_str(artist, 128),
        })
    };

    let obj = activity.as_object_mut().unwrap();

    if !obj.contains_key("secrets") {
        if let Some(url) = data.track_url.as_deref().filter(|u| is_valid_https(u)) {
            obj.insert("details_url".to_string(), json!(url));
            obj.insert(
                "buttons".to_string(),
                json!([
                    { "label": "Открыть трек", "url": url }
                ]),
            );
        }
    }

    // Assets: direct HTTPS SoundCloud cover art + MusicBrainz album/year + BPM/status badge text
    let mut assets = serde_json::Map::new();
    if let Some(cov) = data.cover_url.as_deref().filter(|u| is_valid_https(u)) {
        assets.insert("large_image".to_string(), json!(cov));
    }
    if let Some(large_text) = data
        .album_line
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| clamp_discord_str(s, 128))
    {
        assets.insert("large_text".to_string(), json!(large_text));
    }
    if let Some(url) = data.track_url.as_deref().filter(|u| is_valid_https(u)) {
        assets.insert("large_url".to_string(), json!(url));
    }

    let status_note = if !data.is_playing {
        "На паузе".to_string()
    } else if data.is_automix {
        if let Some(bpm) = data.bpm.filter(|b| *b >= 55.0) {
            format!("AutoMix · {:.0} BPM", bpm)
        } else {
            "AutoMix · Сведение".to_string()
        }
    } else if let Some(bpm) = data.bpm.filter(|b| *b >= 55.0) {
        format!("Cosmos · {:.0} BPM", bpm)
    } else {
        "Играет в Cosmos".to_string()
    };
    assets.insert("small_text".to_string(), json!(clamp_discord_str(&status_note, 64)));
    obj.insert("assets".to_string(), Value::Object(assets));

    // Only include BOTH start & end while actively playing so Discord renders the live progress bar!
    if data.is_playing && data.duration_sec > 1.0 {
        let end_ms = start_ms + (data.duration_sec * 1000.0) as i64;
        obj.insert(
            "timestamps".to_string(),
            json!({
                "start": start_ms,
                "end": end_ms
            }),
        );
    }

    json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": std::process::id(),
            "activity": activity
        },
        "nonce": nonce
    })
}

fn should_push(
    prev: &Option<(DiscordPresenceData, std::time::Instant)>,
    next: &DiscordPresenceData,
) -> bool {
    let Some((p, sent_at)) = prev else {
        return true;
    };
    if p.enabled != next.enabled
        || p.app_id != next.app_id
        || p.display_mode != next.display_mode
        || p.invite_mode != next.invite_mode
        || p.track_id != next.track_id
        || p.title != next.title
        || p.artist != next.artist
        || p.album_line != next.album_line
        || p.cover_url != next.cover_url
        || p.track_url != next.track_url
        || p.is_playing != next.is_playing
        || p.is_automix != next.is_automix
    {
        return true;
    }
    // Check duration change or actual user seek (compare extrapolated position so we don't spam every 3s!)
    if (p.duration_sec - next.duration_sec).abs() > 1.5 {
        return true;
    }
    if next.is_playing {
        let expected_pos = p.position_sec + sent_at.elapsed().as_secs_f64();
        if (expected_pos - next.position_sec).abs() > 2.5 {
            return true;
        }
    }
    false
}

fn drain_incoming_frames(
    pipe: &mut IpcPipe,
    event_tx: &async_channel::Sender<DiscordEvent>,
) -> bool {
    let mut alive = true;
    for _ in 0..16 {
        #[cfg(target_os = "windows")]
        let (op, text) = {
            let avail = match peek_available_bytes(pipe) {
                Some(n) => n,
                None => {
                    alive = false;
                    break;
                }
            };
            if avail < 8 {
                break;
            }
            match read_frame_drain(pipe) {
                Ok(frame) => frame,
                Err(_) => {
                    alive = false;
                    break;
                }
            }
        };

        #[cfg(unix)]
        let (op, text) = match try_read_frame_nonblocking(pipe) {
            Ok(Some(frame)) => frame,
            Ok(None) => break,
            Err(()) => {
                alive = false;
                break;
            }
        };

        if op == 2 {
            // CLOSE frame
            alive = false;
            break;
        }
        if op != 1 {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let evt = val.get("evt").and_then(|v| v.as_str()).unwrap_or("");
        if evt == "ERROR" || evt == "ACTIVITY_JOIN" || evt == "ACTIVITY_JOIN_REQUEST" {
            let preview: String = text.chars().take(320).collect();
            log_rpc(&format!("IN: {}", preview));
        }
        match evt {
            "ACTIVITY_JOIN" => {
                if let Some(secret) = val
                    .get("data")
                    .and_then(|d| d.get("secret"))
                    .and_then(|s| s.as_str())
                {
                    if let Some((track_id, seek_sec)) = parse_join_secret(secret) {
                        log_rpc(&format!("JOIN parsed: track={} seek={:.1}s", track_id, seek_sec));
                        let _ = event_tx.try_send(DiscordEvent::Join { track_id, seek_sec });
                    }
                }
            }
            "ACTIVITY_JOIN_REQUEST" => {
                // Auto-approve friends asking to listen along
                if let Some(uid) = val
                    .get("data")
                    .and_then(|d| d.get("user"))
                    .and_then(|u| u.get("id"))
                    .and_then(|s| s.as_str())
                {
                    let approve = json!({
                        "cmd": "SEND_ACTIVITY_JOIN_INVITE",
                        "args": { "user_id": uid },
                        "nonce": format!("inv-{}", uid)
                    });
                    if write_frame(pipe, 1, &approve).is_err() {
                        alive = false;
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    alive
}

fn rpc_thread_main(
    rx: mpsc::Receiver<DiscordPresenceData>,
    status: Arc<Mutex<DiscordStatus>>,
    event_tx: async_channel::Sender<DiscordEvent>,
) {
    let mut pipe: Option<IpcPipe> = None;
    let mut connected_app_id = String::new();
    let mut registered_scheme_for = String::new();
    let mut latest = DiscordPresenceData::default();
    let mut last_sent: Option<(DiscordPresenceData, std::time::Instant)> = None;
    let mut last_connect_try = std::time::Instant::now() - Duration::from_secs(10);
    // Track when `latest` changed (debounce rapid skips) + token bucket matching Discord's 5/20s limit
    let mut latest_changed_at = std::time::Instant::now() - Duration::from_secs(10);
    let mut rl_tokens: f32 = 3.0;
    let mut rl_refill_at = std::time::Instant::now();

    loop {
        let timeout = if pipe.is_some() {
            Duration::from_millis(250)
        } else {
            Duration::from_millis(800)
        };
        match rx.recv_timeout(timeout) {
            Ok(mut msg) => {
                // Coalesce burst updates
                while let Ok(newer) = rx.try_recv() {
                    msg = newer;
                }
                if msg.track_id != latest.track_id
                    || msg.is_playing != latest.is_playing
                    || msg.invite_mode != latest.invite_mode
                    || msg.display_mode != latest.display_mode
                {
                    latest_changed_at = std::time::Instant::now();
                }
                latest = msg;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if !latest.enabled {
            if let Some(mut p) = pipe.take() {
                let clear = json!({
                    "cmd": "SET_ACTIVITY",
                    "args": { "pid": std::process::id(), "activity": Value::Null },
                    "nonce": "clear"
                });
                let _ = write_frame(&mut p, 1, &clear);
            }
            connected_app_id.clear();
            last_sent = None;
            *status.lock() = DiscordStatus::Disabled;
            continue;
        }

        let Some(app_id) = clean_app_id(&latest.app_id) else {
            pipe = None;
            connected_app_id.clear();
            last_sent = None;
            *status.lock() = DiscordStatus::NeedsAppId;
            continue;
        };

        if latest.invite_mode && registered_scheme_for != app_id {
            register_discord_launch_scheme(&app_id);
            registered_scheme_for = app_id.clone();
        }

        if connected_app_id != app_id {
            pipe = None;
            last_sent = None;
        }

        if pipe.is_none() {
            if last_connect_try.elapsed() < Duration::from_secs(2) {
                continue;
            }
            last_connect_try = std::time::Instant::now();
            match open_and_handshake_discord(&app_id) {
                Ok(mut p) => {
                    // Subscribe to chat invite join events right after handshake
                    let sub_join = json!({
                        "cmd": "SUBSCRIBE",
                        "evt": "ACTIVITY_JOIN",
                        "args": {},
                        "nonce": "sub_join"
                    });
                    let sub_req = json!({
                        "cmd": "SUBSCRIBE",
                        "evt": "ACTIVITY_JOIN_REQUEST",
                        "args": {},
                        "nonce": "sub_join_req"
                    });
                    let _ = write_frame(&mut p, 1, &sub_join);
                    let _ = write_frame(&mut p, 1, &sub_req);
                    log_rpc(&format!("CONNECTED app_id={} (subscribed ACTIVITY_JOIN)", app_id));
                    connected_app_id = app_id;
                    pipe = Some(p);
                    last_sent = None;
                    *status.lock() = DiscordStatus::Connected;
                }
                Err(Some(err_msg)) => {
                    *status.lock() = DiscordStatus::Error(err_msg);
                    continue;
                }
                Err(None) => {
                    *status.lock() = DiscordStatus::WaitingForDiscord;
                    continue;
                }
            }
        }

        // Drain unsolicited Discord events (ACTIVITY_JOIN / ACTIVITY_JOIN_REQUEST) non-blockingly
        let mut disconnected = false;
        if let Some(p) = pipe.as_mut() {
            if !drain_incoming_frames(p, &event_tx) {
                disconnected = true;
            }
        }
        if disconnected {
            pipe = None;
            connected_app_id.clear();
            last_sent = None;
            *status.lock() = DiscordStatus::WaitingForDiscord;
            continue;
        }

        // Refill Discord SET_ACTIVITY token bucket (1 token per 4.0s, max burst 3)
        let refill_dt = rl_refill_at.elapsed().as_secs_f32();
        rl_refill_at = std::time::Instant::now();
        rl_tokens = (rl_tokens + refill_dt / 4.0).min(3.0);

        let track_switched = last_sent
            .as_ref()
            .map(|(p, _)| p.track_id != latest.track_id)
            .unwrap_or(false);
        let debounce_ok = !track_switched || latest_changed_at.elapsed() >= Duration::from_millis(550);

        if should_push(&last_sent, &latest) && debounce_ok && rl_tokens >= 1.0 {
            if let Some(p) = pipe.as_mut() {
                let payload = build_set_activity_payload(&latest);
                if write_frame(p, 1, &payload).is_ok() {
                    rl_tokens -= 1.0;
                    log_rpc(&format!(
                        "OUT SET_ACTIVITY invite={} play={} track={:?}",
                        latest.invite_mode, latest.is_playing, latest.track_id
                    ));
                    last_sent = Some((latest.clone(), std::time::Instant::now()));
                } else {
                    pipe = None;
                    connected_app_id.clear();
                    last_sent = None;
                    *status.lock() = DiscordStatus::WaitingForDiscord;
                }
            }
        }
    }
}

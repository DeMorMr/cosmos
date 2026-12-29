pub mod aggregator;
pub mod importer;
pub mod metadata;
pub mod soundcloud;

use reqwest::Client;
use std::path::PathBuf;
use std::time::Duration;

pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

pub fn build_http_client() -> Client {
    Client::builder()
        .user_agent(USER_AGENT)
        .https_only(true)
        .redirect(reqwest::redirect::Policy::limited(5))
        .tcp_nodelay(true)
        .pool_max_idle_per_host(10)
        .timeout(Duration::from_secs(25))
        .connect_timeout(Duration::from_secs(12))
        .build()
        .unwrap_or_else(|_| Client::new())
}

pub fn yt_dlp_path() -> PathBuf {
    let candidates = [
        PathBuf::from(r"E:\cosmos\bin\yt-dlp.exe"),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("bin").join("yt-dlp.exe")))
            .unwrap_or_default(),
        PathBuf::from("yt-dlp.exe"),
        PathBuf::from("yt-dlp"),
    ];
    for c in candidates {
        if !c.as_os_str().is_empty() && c.exists() {
            return c;
        }
    }
    PathBuf::from("yt-dlp")
}

pub fn ffmpeg_path() -> PathBuf {
    let candidates = [
        PathBuf::from(r"E:\cosmos\src\assets\ffmpeg.exe"),
        PathBuf::from(r"E:\cosmos\bin\ffmpeg.exe"),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("ffmpeg.exe")))
            .unwrap_or_default(),
        PathBuf::from("ffmpeg.exe"),
        PathBuf::from("ffmpeg"),
    ];
    for c in candidates {
        if !c.as_os_str().is_empty() && c.exists() {
            return c;
        }
    }
    PathBuf::from("ffmpeg")
}

pub fn normalize_key(artist: &str, title: &str) -> String {
    let clean = |s: &str| -> String {
        s.to_lowercase()
            .replace("official video", "")
            .replace("official audio", "")
            .replace("lyric video", "")
            .replace("lyrics", "")
            .replace("audio", "")
            .replace("explicit", "")
            .replace("feat.", "")
            .replace("ft.", "")
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect()
    };
    let a = clean(artist);
    let t = clean(title);
    let first_artist = artist
        .split(&[',', '&', '×', 'x'][..])
        .next()
        .unwrap_or(artist);
    let fa = clean(first_artist);
    let key_a = if fa.len() >= 2 { fa } else { a };
    format!("{}::{}", key_a, t)
}

#[allow(dead_code)]
pub fn parse_duration_str(s: &str) -> u64 {
    let parts: Vec<u64> = s
        .trim()
        .split(':')
        .filter_map(|p| p.trim().parse::<u64>().ok())
        .collect();
    match parts.as_slice() {
        [m, sec] => m * 60 + sec,
        [h, m, sec] => h * 3600 + m * 60 + sec,
        [sec] => *sec,
        _ => 0,
    }
}

use crate::models::Track;
use crate::providers::soundcloud;
use regex::Regex;
use reqwest::Client;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use tokio::sync::Semaphore;

const MAX_IMPORT_TRACKS: usize = 3000;
const MAX_SPOTIFY_HTML_BYTES: usize = 4 * 1024 * 1024;
const MAX_YANDEX_JSON_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ExternalImportResult {
    pub title: String,
    pub total_source: usize,
    pub tracks: Vec<Track>,
    pub cancelled: bool,
}

fn re_ym_user_pl() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"/users/([^/?#]+)/playlists/(\d+)").unwrap())
}

fn re_ym_album() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"/album/(\d+)").unwrap())
}

fn re_ym_uuid() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"/playlists/([a-zA-Z0-9._-]+)").unwrap())
}

fn re_sp_web() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"open\.spotify\.com/(?:intl-[a-z]{2}/)?(playlist|album)/([A-Za-z0-9]{10,32})")
            .unwrap()
    })
}

fn re_sp_uri() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^spotify:(playlist|album):([A-Za-z0-9]{10,32})$").unwrap())
}

fn re_sp_next() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r#"(?s)<script id="__NEXT_DATA__"[^>]*>(.*?)</script>"#).unwrap())
}

async fn read_bounded_text(resp: reqwest::Response, max_bytes: usize) -> Result<String, String> {
    if resp.content_length().unwrap_or(0) > max_bytes as u64 {
        return Err("Ответ сервера превышает допустимый размер".to_string());
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|_| "Не удалось прочитать ответ сервера".to_string())?;
    if bytes.len() > max_bytes {
        return Err("Ответ сервера превышает допустимый размер".to_string());
    }
    String::from_utf8(bytes.to_vec()).map_err(|_| "Некорректная кодировка ответа".to_string())
}

/// Extracts a clean Yandex OAuth token (`y0_...`) whether the user pasted the raw token
/// OR the full browser redirect URL (`https://music.yandex.ru/#access_token=y0_...&token_type=bearer`).
pub fn extract_yandex_oauth_token(raw: &str) -> String {
    let s = raw.trim().trim_matches(|c| c == '"' || c == '\'');
    if let Some(pos) = s.find("access_token=") {
        let after = &s[pos + "access_token=".len()..];
        let end = after
            .find(|c: char| c == '&' || c == '#' || c.is_whitespace())
            .unwrap_or(after.len());
        return after[..end].trim().to_string();
    }
    if let Some(pos) = s.find("y0_") {
        let after = &s[pos..];
        let end = after
            .find(|c: char| c == '&' || c == '#' || c.is_whitespace() || c == '"' || c == '\'')
            .unwrap_or(after.len());
        return after[..end].trim().to_string();
    }
    s.to_string()
}

/// Resolves `(artist, title, cover, dur_sec)` items onto SoundCloud tracks in batches
/// with live progress callbacks and cooperative cancellation.
async fn resolve_entries_to_sc(
    client: &Client,
    entries: Vec<(String, String, Option<String>, Option<u64>)>,
    cancel: Arc<AtomicBool>,
    on_progress: Arc<dyn Fn(usize, usize, usize) + Send + Sync>,
) -> (Vec<Track>, bool) {
    let total = entries.len();
    let sem = Arc::new(Semaphore::new(6));
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut done = 0usize;
    let mut was_cancelled = false;

    for chunk in entries.chunks(24) {
        if cancel.load(Ordering::Relaxed) {
            was_cancelled = true;
            break;
        }
        let mut handles = Vec::with_capacity(chunk.len());
        for (artist, title, cover, dur_opt) in chunk.iter().cloned() {
            let c = client.clone();
            let s = Arc::clone(&sem);
            let cancel_c = Arc::clone(&cancel);
            handles.push(tokio::spawn(async move {
                let _permit = s.acquire().await.ok()?;
                if cancel_c.load(Ordering::Relaxed) {
                    return None;
                }
                let q = format!("{} {}", artist.trim(), title.trim());
                let cands = soundcloud::search(&c, &q, 6).await;
                if cands.is_empty() {
                    return None;
                }
                let tl_orig = title.to_lowercase();
                let wants_edit = |kw: &str| tl_orig.contains(kw);
                let mut best: Option<(i32, Track)> = None;
                for t in cands {
                    let tl = t.title.to_lowercase();
                    let mut score = 0i32;
                    if tl.contains(&tl_orig) || tl_orig.contains(&tl) {
                        score += 40;
                    }
                    let a_low = artist.to_lowercase();
                    let ta_low = t.artist.to_lowercase();
                    if !a_low.is_empty() && (ta_low.contains(&a_low) || tl.contains(&a_low)) {
                        score += 25;
                    }
                    for kw in ["slowed", "sped up", "speed up", "nightcore", "reverb", "bass boost"] {
                        if tl.contains(kw) && !wants_edit(kw) {
                            score -= 35;
                        }
                    }
                    if let (Some(src_d), true) = (dur_opt, t.duration_sec > 0) {
                        let diff = (t.duration_sec as i64 - src_d as i64).abs();
                        if diff <= 6 {
                            score += 25;
                        } else if diff <= 15 {
                            score += 12;
                        } else if diff > 35 {
                            score -= 20;
                        }
                    }
                    if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                        best = Some((score, t));
                    }
                }
                let mut chosen = best?.1;
                if chosen.cover_url.is_none() {
                    chosen.cover_url = cover;
                }
                Some(chosen)
            }));
        }

        for h in handles {
            done += 1;
            if let Ok(Some(t)) = h.await {
                if seen.insert(t.id.clone()) {
                    out.push(t);
                }
            }
        }
        on_progress(done, total, out.len());
    }

    (out, was_cancelled)
}

pub async fn import_soundcloud_likes(
    client: &Client,
    input: &str,
) -> Result<ExternalImportResult, String> {
    let (title, tracks) = soundcloud::fetch_user_likes_by_handle(client, input, 2000).await?;
    let total = tracks.len();
    Ok(ExternalImportResult {
        title,
        total_source: total,
        tracks,
        cancelled: false,
    })
}

pub async fn import_soundcloud_playlist(
    client: &Client,
    url: &str,
) -> Result<ExternalImportResult, String> {
    let (title, tracks) = soundcloud::fetch_playlist_by_url(client, url).await?;
    let total = tracks.len();
    Ok(ExternalImportResult {
        title,
        total_source: total,
        tracks,
        cancelled: false,
    })
}

fn parse_ym_track_item(item: &Value) -> Option<(String, String, Option<String>, Option<u64>)> {
    let obj = item.get("track").unwrap_or(item);
    let title = obj.get("title")?.as_str()?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let artist = obj
        .get("artists")
        .and_then(|a| a.as_array())
        .and_then(|arr| arr.first())
        .and_then(|a| a.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if artist.is_empty() {
        return None;
    }
    let cover = obj
        .get("coverUri")
        .and_then(|u| u.as_str())
        .or_else(|| obj.pointer("/albums/0/coverUri").and_then(|u| u.as_str()))
        .map(|uri| format!("https://{}", uri.replace("%%", "400x400")))
        .filter(|u| u.starts_with("https://"));
    let dur = obj
        .get("durationMs")
        .and_then(|d| d.as_u64())
        .map(|ms| ms / 1000)
        .filter(|&s| s > 0);
    Some((artist, title, cover, dur))
}

/// Imports a public Yandex Music playlist or album from its URL and matches tracks in SoundCloud.
pub async fn import_yandex_playlist(
    client: &Client,
    raw_url: &str,
    cancel: Arc<AtomicBool>,
    on_progress: Arc<dyn Fn(usize, usize, usize) + Send + Sync>,
) -> Result<ExternalImportResult, String> {
    let url = raw_url.trim();
    if !(url.starts_with("https://music.yandex.ru/") || url.starts_with("https://music.yandex.com/"))
    {
        return Err("Вставь ссылку вида https://music.yandex.ru/users/.../playlists/...".to_string());
    }

    let (api_url, is_album) = if let Some(caps) = re_ym_user_pl().captures(url) {
        let user = &caps[1];
        let kind = &caps[2];
        (
            format!(
                "https://api.music.yandex.net/users/{}/playlists/{}",
                urlencoding::encode(user),
                kind
            ),
            false,
        )
    } else if let Some(caps) = re_ym_album().captures(url) {
        (
            format!(
                "https://api.music.yandex.net/albums/{}/with-tracks",
                &caps[1]
            ),
            true,
        )
    } else if let Some(caps) = re_ym_uuid().captures(url) {
        (
            format!(
                "https://api.music.yandex.net/playlist/{}",
                urlencoding::encode(&caps[1])
            ),
            false,
        )
    } else {
        return Err("Не удалось распознать ссылку Яндекс Музыки".to_string());
    };

    let resp = client
        .get(&api_url)
        .send()
        .await
        .map_err(|e| format!("Ошибка запроса к Яндекс Музыке: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Яндекс Музыка вернула {} (плейлист должен быть публичным)",
            resp.status().as_u16()
        ));
    }
    let body = read_bounded_text(resp, MAX_YANDEX_JSON_BYTES).await?;
    let json: Value = serde_json::from_str(&body)
        .map_err(|_| "Некорректный ответ Яндекс Музыки".to_string())?;

    let title = json
        .pointer("/result/title")
        .and_then(|v| v.as_str())
        .unwrap_or("Плейлист Яндекс Музыки")
        .to_string();

    let mut entries = Vec::new();
    if is_album {
        if let Some(vols) = json.pointer("/result/volumes").and_then(|v| v.as_array()) {
            for vol in vols {
                if let Some(arr) = vol.as_array() {
                    for it in arr {
                        if let Some(e) = parse_ym_track_item(it) {
                            entries.push(e);
                        }
                    }
                }
            }
        }
    } else if let Some(arr) = json.pointer("/result/tracks").and_then(|v| v.as_array()) {
        for it in arr {
            if let Some(e) = parse_ym_track_item(it) {
                entries.push(e);
            }
        }
    }
    entries.truncate(MAX_IMPORT_TRACKS);
    if entries.is_empty() {
        return Err("В плейлисте Яндекс Музыки не найдено треков".to_string());
    }
    let total_source = entries.len();
    on_progress(0, total_source, 0);
    let (tracks, cancelled) = resolve_entries_to_sc(client, entries, cancel, on_progress).await;
    if tracks.is_empty() {
        return Err("Не удалось найти совпадения в SoundCloud".to_string());
    }
    Ok(ExternalImportResult {
        title,
        total_source,
        tracks,
        cancelled,
    })
}

/// Imports the user's Yandex Music «Мне нравится» using a user-supplied OAuth token.
/// The token is used strictly in memory for this request and NEVER stored or logged.
pub async fn import_yandex_likes(
    client: &Client,
    raw_token: &str,
    cancel: Arc<AtomicBool>,
    on_progress: Arc<dyn Fn(usize, usize, usize) + Send + Sync>,
    on_stage: Arc<dyn Fn(String) + Send + Sync>,
) -> Result<ExternalImportResult, String> {
    let token = extract_yandex_oauth_token(raw_token);
    if token.len() < 12 || token.len() > 256 || token.chars().any(|c| c.is_whitespace()) {
        return Err("Вставь корректный OAuth-токен (y0_...) или полную ссылку после входа".to_string());
    }
    let auth_header = format!("OAuth {}", token);

    let status_resp = client
        .get("https://api.music.yandex.net/account/status")
        .header("Authorization", &auth_header)
        .send()
        .await
        .map_err(|e| format!("Ошибка запроса к Яндекс Музыке: {}", e))?;
    if !status_resp.status().is_success() {
        return Err("Неверный или просроченный OAuth-токен Яндекс Музыки".to_string());
    }
    let status_body = read_bounded_text(status_resp, MAX_YANDEX_JSON_BYTES).await?;
    let status_json: Value = serde_json::from_str(&status_body)
        .map_err(|_| "Не удалось прочитать профиль Яндекс Музыки".to_string())?;
    let uid = status_json
        .pointer("/result/account/uid")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| "Не найден UID аккаунта Яндекс Музыки".to_string())?;

    let likes_url = format!("https://api.music.yandex.net/users/{}/likes/tracks", uid);
    let likes_resp = client
        .get(&likes_url)
        .header("Authorization", &auth_header)
        .send()
        .await
        .map_err(|e| format!("Не удалось загрузить лайки: {}", e))?;
    if !likes_resp.status().is_success() {
        return Err("Не удалось загрузить «Мне нравится» Яндекс Музыки".to_string());
    }
    let likes_body = read_bounded_text(likes_resp, MAX_YANDEX_JSON_BYTES).await?;
    let likes_json: Value = serde_json::from_str(&likes_body)
        .map_err(|_| "Некорректный ответ списка лайков".to_string())?;
    let track_ids: Vec<String> = likes_json
        .pointer("/result/library/tracks")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|it| it.get("id").and_then(|x| x.as_str()).map(|s| s.to_string()))
                .filter(|id| id.chars().all(|c| c.is_ascii_digit() || c == ':'))
                .take(MAX_IMPORT_TRACKS)
                .collect()
        })
        .unwrap_or_default();
    if track_ids.is_empty() {
        return Err("В «Мне нравится» Яндекс Музыки нет треков".to_string());
    }

    on_stage(format!(
        "Загружаем метаданные Яндекс Музыки (0 / {})...",
        track_ids.len()
    ));
    let mut entries = Vec::with_capacity(track_ids.len());
    for (idx, chunk) in track_ids.chunks(100).enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let joined = chunk.join(",");
        let resp = client
            .post("https://api.music.yandex.net/tracks")
            .header("Authorization", &auth_header)
            .form(&[("track-ids", joined)])
            .send()
            .await
            .map_err(|e| format!("Ошибка загрузки метаданных треков: {}", e))?;
        if !resp.status().is_success() {
            continue;
        }
        if let Ok(body) = read_bounded_text(resp, MAX_YANDEX_JSON_BYTES).await {
            if let Ok(j) = serde_json::from_str::<Value>(&body) {
                if let Some(arr) = j.get("result").and_then(|v| v.as_array()) {
                    for it in arr {
                        if let Some(e) = parse_ym_track_item(it) {
                            entries.push(e);
                        }
                    }
                }
            }
        }
        on_stage(format!(
            "Загружаем метаданные Яндекс Музыки ({} / {})...",
            ((idx + 1) * 100).min(track_ids.len()),
            track_ids.len()
        ));
    }
    if entries.is_empty() {
        return Err("Не удалось получить список треков Яндекс Музыки".to_string());
    }
    let total_source = entries.len();
    on_progress(0, total_source, 0);
    let (tracks, cancelled) = resolve_entries_to_sc(client, entries, cancel, on_progress).await;
    if tracks.is_empty() {
        return Err("Не удалось найти совпадения в SoundCloud".to_string());
    }
    Ok(ExternalImportResult {
        title: "Мне нравится (Яндекс Музыка)".to_string(),
        total_source,
        tracks,
        cancelled,
    })
}

/// Imports a public Spotify playlist or album via the keyless `/embed/` page (`__NEXT_DATA__`).
pub async fn import_spotify_playlist(
    client: &Client,
    raw_url: &str,
    cancel: Arc<AtomicBool>,
    on_progress: Arc<dyn Fn(usize, usize, usize) + Send + Sync>,
) -> Result<ExternalImportResult, String> {
    let url = raw_url.trim();
    let (kind, id) = if let Some(caps) = re_sp_web().captures(url) {
        (caps[1].to_string(), caps[2].to_string())
    } else if let Some(caps) = re_sp_uri().captures(url) {
        (caps[1].to_string(), caps[2].to_string())
    } else {
        return Err("Вставь ссылку вида https://open.spotify.com/playlist/...".to_string());
    };

    let embed_url = format!("https://open.spotify.com/embed/{}/{}", kind, id);
    let resp = client
        .get(&embed_url)
        .send()
        .await
        .map_err(|e| format!("Ошибка запроса к Spotify: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("Spotify вернул {}", resp.status().as_u16()));
    }
    let html = read_bounded_text(resp, MAX_SPOTIFY_HTML_BYTES).await?;

    let caps = re_sp_next().captures(&html).ok_or_else(|| {
        "Spotify не вернул список треков (плейлист должен быть публичным)".to_string()
    })?;
    let json: Value = serde_json::from_str(&caps[1])
        .map_err(|_| "Не удалось разобрать данные Spotify".to_string())?;

    let entity = json
        .pointer("/props/pageProps/state/data/entity")
        .ok_or_else(|| "Плейлист Spotify недоступен или приватный".to_string())?;
    let title = entity
        .get("name")
        .or_else(|| entity.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or("Плейлист Spotify")
        .to_string();
    let cover = entity
        .pointer("/coverArt/sources/0/url")
        .and_then(|v| v.as_str())
        .filter(|u| u.starts_with("https://"))
        .map(|s| s.to_string());

    let mut entries = Vec::new();
    if let Some(arr) = entity.get("trackList").and_then(|v| v.as_array()) {
        for it in arr.iter().take(MAX_IMPORT_TRACKS) {
            let t = it
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let a = it
                .get("subtitle")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .replace('\u{00a0}', " ")
                .split(',')
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            let dur = it
                .get("duration")
                .and_then(|v| v.as_u64())
                .map(|ms| ms / 1000)
                .filter(|&s| s > 0);
            if !t.is_empty() && !a.is_empty() {
                entries.push((a, t, cover.clone(), dur));
            }
        }
    }
    if entries.is_empty() {
        return Err("В этом плейлисте Spotify не найдено треков".to_string());
    }
    let total_source = entries.len();
    on_progress(0, total_source, 0);
    let (tracks, cancelled) = resolve_entries_to_sc(client, entries, cancel, on_progress).await;
    if tracks.is_empty() {
        return Err("Не удалось найти совпадения в SoundCloud".to_string());
    }
    Ok(ExternalImportResult {
        title,
        total_source,
        tracks,
        cancelled,
    })
}

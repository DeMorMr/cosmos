use crate::models::Track;
use crate::providers::soundcloud;
use regex::Regex;
use reqwest::Client;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::Semaphore;

#[derive(Debug, Clone)]
pub struct ExternalImportResult {
    pub title: String,
    pub total_source: usize,
    pub tracks: Vec<Track>,
}

/// Resolves a list of `(artist, title, optional_cover, optional_duration_sec)` items
/// onto playable SoundCloud tracks using bounded concurrency to avoid rate limits.
async fn resolve_entries_to_sc(
    client: &Client,
    entries: Vec<(String, String, Option<String>, Option<u64>)>,
) -> Vec<Track> {
    let sem = Arc::new(Semaphore::new(5));
    let mut handles = Vec::with_capacity(entries.len());

    for (artist, title, cover, dur_opt) in entries {
        let c = client.clone();
        let s = Arc::clone(&sem);
        handles.push(tokio::spawn(async move {
            let _permit = s.acquire().await.ok()?;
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

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for h in handles {
        if let Ok(Some(t)) = h.await {
            if seen.insert(t.id.clone()) {
                out.push(t);
            }
        }
    }
    out
}

pub async fn import_soundcloud_likes(
    client: &Client,
    input: &str,
) -> Result<ExternalImportResult, String> {
    let (title, tracks) = soundcloud::fetch_user_likes_by_handle(client, input, 250).await?;
    let total = tracks.len();
    Ok(ExternalImportResult {
        title,
        total_source: total,
        tracks,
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
        .map(|uri| format!("https://{}", uri.replace("%%", "400x400")));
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
) -> Result<ExternalImportResult, String> {
    let url = raw_url.trim();
    if !(url.starts_with("https://music.yandex.ru/") || url.starts_with("https://music.yandex.com/"))
    {
        return Err("Вставь ссылку вида https://music.yandex.ru/users/.../playlists/...".to_string());
    }

    let re_user_pl = Regex::new(r"/users/([^/?#]+)/playlists/(\d+)").unwrap();
    let re_album = Regex::new(r"/album/(\d+)").unwrap();
    let re_uuid = Regex::new(r"/playlists/([a-zA-Z0-9._-]+)").unwrap();

    let (api_url, is_album) = if let Some(caps) = re_user_pl.captures(url) {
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
    } else if let Some(caps) = re_album.captures(url) {
        (
            format!(
                "https://api.music.yandex.net/albums/{}/with-tracks",
                &caps[1]
            ),
            true,
        )
    } else if let Some(caps) = re_uuid.captures(url) {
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
    let json: Value = resp
        .json()
        .await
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
    entries.truncate(180);
    if entries.is_empty() {
        return Err("В плейлисте Яндекс Музыки не найдено треков".to_string());
    }
    let total_source = entries.len();
    let tracks = resolve_entries_to_sc(client, entries).await;
    if tracks.is_empty() {
        return Err("Не удалось найти совпадения в SoundCloud".to_string());
    }
    Ok(ExternalImportResult {
        title,
        total_source,
        tracks,
    })
}

/// Imports the user's Yandex Music «Мне нравится» using a user-supplied OAuth token.
/// The token is used strictly in memory for this request and NEVER stored or logged.
pub async fn import_yandex_likes(
    client: &Client,
    raw_token: &str,
) -> Result<ExternalImportResult, String> {
    let token = raw_token.trim();
    if token.len() < 12 || token.chars().any(|c| c.is_whitespace()) {
        return Err("Вставь корректный OAuth-токен Яндекс Музыки".to_string());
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
    let status_json: Value = status_resp
        .json()
        .await
        .map_err(|_| "Не удалось прочитать профиль Яндекс Музыки".to_string())?;
    let uid = status_json
        .pointer("/result/account/uid")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| "Не найден UID аккаунта Яндекс Музыки".to_string())?;

    let likes_url = format!(
        "https://api.music.yandex.net/users/{}/likes/tracks",
        uid
    );
    let likes_resp = client
        .get(&likes_url)
        .header("Authorization", &auth_header)
        .send()
        .await
        .map_err(|e| format!("Не удалось загрузить лайки: {}", e))?;
    if !likes_resp.status().is_success() {
        return Err("Не удалось загрузить «Мне нравится» Яндекс Музыки".to_string());
    }
    let likes_json: Value = likes_resp
        .json()
        .await
        .map_err(|_| "Некорректный ответ списка лайков".to_string())?;
    let track_ids: Vec<String> = likes_json
        .pointer("/result/library/tracks")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|it| it.get("id").and_then(|x| x.as_str()).map(|s| s.to_string()))
                .take(180)
                .collect()
        })
        .unwrap_or_default();
    if track_ids.is_empty() {
        return Err("В «Мне нравится» Яндекс Музыки нет треков".to_string());
    }

    let mut entries = Vec::new();
    for chunk in track_ids.chunks(50) {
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
        if let Ok(j) = resp.json::<Value>().await {
            if let Some(arr) = j.get("result").and_then(|v| v.as_array()) {
                for it in arr {
                    if let Some(e) = parse_ym_track_item(it) {
                        entries.push(e);
                    }
                }
            }
        }
    }
    if entries.is_empty() {
        return Err("Не удалось получить список треков Яндекс Музыки".to_string());
    }
    let total_source = entries.len();
    let tracks = resolve_entries_to_sc(client, entries).await;
    if tracks.is_empty() {
        return Err("Не удалось найти совпадения в SoundCloud".to_string());
    }
    Ok(ExternalImportResult {
        title: "Мне нравится (Яндекс Музыка)".to_string(),
        total_source,
        tracks,
    })
}

/// Imports a public Spotify playlist or album via the keyless `/embed/` page (`__NEXT_DATA__`).
pub async fn import_spotify_playlist(
    client: &Client,
    raw_url: &str,
) -> Result<ExternalImportResult, String> {
    let url = raw_url.trim();
    let re_web = Regex::new(r"open\.spotify\.com/(?:intl-[a-z]{2}/)?(playlist|album)/([A-Za-z0-9]{10,32})").unwrap();
    let re_uri = Regex::new(r"^spotify:(playlist|album):([A-Za-z0-9]{10,32})$").unwrap();

    let (kind, id) = if let Some(caps) = re_web.captures(url) {
        (caps[1].to_string(), caps[2].to_string())
    } else if let Some(caps) = re_uri.captures(url) {
        (caps[1].to_string(), caps[2].to_string())
    } else {
        return Err("Вставь ссылку вида https://open.spotify.com/playlist/...".to_string());
    };

    let embed_url = format!("https://open.spotify.com/embed/{}/{}", kind, id);
    let html = client
        .get(&embed_url)
        .send()
        .await
        .map_err(|e| format!("Ошибка запроса к Spotify: {}", e))?
        .text()
        .await
        .map_err(|_| "Не удалось прочитать ответ Spotify".to_string())?;

    let re_next = Regex::new(r#"(?s)<script id="__NEXT_DATA__"[^>]*>(.*?)</script>"#).unwrap();
    let caps = re_next
        .captures(&html)
        .ok_or_else(|| "Spotify не вернул список треков (плейлист должен быть публичным)".to_string())?;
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
        for it in arr.iter().take(120) {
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
    let tracks = resolve_entries_to_sc(client, entries).await;
    if tracks.is_empty() {
        return Err("Не удалось найти совпадения в SoundCloud".to_string());
    }
    Ok(ExternalImportResult {
        title,
        total_source,
        tracks,
    })
}

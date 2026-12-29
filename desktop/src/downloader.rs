use crate::backend::models::{DownloadRecord, Track};
use crate::backend::providers::{ffmpeg_path, metadata, soundcloud};
use crate::backend::AppState;
use chrono::Utc;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use tokio::process::Command;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct DownloadEvent {
    pub track_id: String,
    pub progress: f32, // 0.0..1.0
    pub done: bool,
    pub error: Option<String>,
}

fn is_image_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF]) // JPEG
        || bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) // PNG
        || (bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP") // WebP
}

fn clean_meta(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && *c != '\0')
        .take(200)
        .collect()
}

fn sanitize_filename(name: &str) -> String {
    let bad = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    let mut cleaned: String = name
        .replace("..", "_")
        .chars()
        .map(|c| {
            if bad.contains(&c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    cleaned = cleaned.trim().trim_matches('.').trim().to_string();
    let stem_upper = cleaned
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_uppercase();
    let is_reserved = matches!(
        stem_upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if cleaned.is_empty() || is_reserved || cleaned == "." || cleaned == ".." {
        "Unknown".to_string()
    } else if cleaned.chars().count() > 100 {
        cleaned
            .chars()
            .take(100)
            .collect::<String>()
            .trim()
            .trim_matches('.')
            .to_string()
    } else {
        cleaned
    }
}

/// Downloads a track to MP3 with ID3v2.3 tags & embedded cover art, saves to `state.downloads_dir`,
/// and records it in `cosmos.db` with live progress events.
pub async fn download_track_to_mp3(
    state: Arc<AppState>,
    track: Track,
    quality: String,
    tx: async_channel::Sender<DownloadEvent>,
) -> Result<DownloadRecord, String> {
    let send = |p: f32| {
        let _ = tx.try_send(DownloadEvent {
            track_id: track.id.clone(),
            progress: p,
            done: false,
            error: None,
        });
    };

    send(0.08);

    // 1. Enrich album & high-res cover via iTunes if missing
    let mut album_name = track.album.clone().unwrap_or_default();
    let mut cover_url = track.cover_url.clone();
    if album_name.trim().is_empty() || cover_url.is_none() {
        if let Some(meta) =
            metadata::itunes_lookup_meta(&state.http, &track.artist, &track.title).await
        {
            if album_name.trim().is_empty() {
                if let Some(al) = meta.album {
                    album_name = al;
                }
            }
            if cover_url.is_none() {
                cover_url = meta.cover_url;
            }
        }
    }
    if album_name.trim().is_empty() {
        album_name = "Singles".to_string();
    }

    let artist_dir_name = sanitize_filename(&track.artist);
    let album_dir_name = sanitize_filename(&album_name);
    let file_stem = sanitize_filename(&track.title);
    let dl_root = state.current_downloads_dir();
    let album_dir = dl_root.join(&artist_dir_name).join(&album_dir_name);
    if !album_dir.starts_with(&dl_root) {
        return Err("Некорректный путь сохранения".to_string());
    }
    tokio::fs::create_dir_all(&album_dir)
        .await
        .map_err(|e| format!("Не удалось создать папку альбома: {}", e))?;

    let cover_jpg_path = album_dir.join("folder.jpg");
    let has_cover = if let Some(ref c_url) = cover_url {
        if !cover_jpg_path.exists() {
            if c_url.starts_with("https://") {
                match state.http.get(c_url).send().await {
                    Ok(resp)
                        if resp.status().is_success()
                            && resp.content_length().unwrap_or(0) <= 10 * 1024 * 1024 =>
                    {
                        match resp.bytes().await {
                            Ok(bytes)
                                if bytes.len() > 64
                                    && bytes.len() <= 10 * 1024 * 1024
                                    && is_image_magic(&bytes) =>
                            {
                                tokio::fs::write(&cover_jpg_path, &bytes).await.is_ok()
                            }
                            _ => false,
                        }
                    }
                    _ => false,
                }
            } else {
                false
            }
        } else {
            true
        }
    } else {
        false
    };

    send(0.22);

    // 2. Resolve direct audio URL (with DRM-free mirror fallback; strictly no DRM bypass)
    let mut active_track = track.clone();
    let stream_url = match soundcloud::resolve_stream_url(
        &state.http,
        &active_track.active_source.id,
        &active_track.active_source.url,
    )
    .await
    {
        Ok(u) => u,
        Err(err) if err.to_lowercase().contains("drm") => {
            if let Some(mirror) = soundcloud::find_unencrypted_mirror(&state.http, &track).await {
                active_track = mirror;
                soundcloud::resolve_stream_url(
                    &state.http,
                    &active_track.active_source.id,
                    &active_track.active_source.url,
                )
                .await?
            } else {
                return Err("Трек защищён DRM, перезалив не найден".to_string());
            }
        }
        Err(e) => return Err(e),
    };

    if !stream_url.starts_with("https://") {
        return Err("Некорректная ссылка потока".to_string());
    }

    send(0.42);

    let final_mp3: PathBuf = album_dir.join(format!("{}.mp3", file_stem));
    let tmp_mp3: PathBuf = album_dir.join(format!("{}.part.mp3", file_stem));
    let bitrate = match quality.as_str() {
        "160" => "160k",
        "192" => "192k",
        _ => "128k",
    };

    // 3. Encode MP3 atomically with embedded cover & ID3v2.3 metadata using ffmpeg
    //    Restrict protocol_whitelist so remote m3u8 playlists can never access local files!
    let ff_bin = ffmpeg_path();
    let mut ff = Command::new(ff_bin);
    ff.args(["-y", "-hide_banner", "-loglevel", "error"]);
    ff.args(["-protocol_whitelist", "http,https,tcp,tls,crypto"]);
    ff.arg("-i").arg(&stream_url);
    if has_cover && cover_jpg_path.exists() {
        ff.args(["-protocol_whitelist", "file"])
            .arg("-i")
            .arg(&cover_jpg_path)
            .args([
                "-map",
                "0:a:0",
                "-map",
                "1:v:0",
                "-disposition:v:0",
                "attached_pic",
            ]);
    } else {
        ff.args(["-map", "0:a:0"]);
    }
    ff.args([
        "-c:a",
        "libmp3lame",
        "-b:a",
        bitrate,
        "-ar",
        "44100",
        "-id3v2_version",
        "3",
        "-metadata",
        &format!("title={}", clean_meta(&track.title)),
        "-metadata",
        &format!("artist={}", clean_meta(&track.artist)),
        "-metadata",
        &format!("album={}", clean_meta(&album_name)),
        "-metadata:s:v",
        "title=Album cover",
        "-metadata:s:v",
        "comment=Cover (front)",
    ])
    .arg(&tmp_mp3)
    .stdout(Stdio::null())
    .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    ff.creation_flags(0x08000000);

    send(0.60);

    let out = ff
        .output()
        .await
        .map_err(|e| format!("Не удалось запустить ffmpeg: {}", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let _ = tokio::fs::remove_file(&tmp_mp3).await;
        return Err(format!(
            "ffmpeg: {}",
            err.chars().take(180).collect::<String>()
        ));
    }
    if let Err(e) = tokio::fs::rename(&tmp_mp3, &final_mp3).await {
        let _ = tokio::fs::remove_file(&tmp_mp3).await;
        return Err(format!("Не удалось сохранить MP3: {}", e));
    }

    send(0.92);

    let record = DownloadRecord {
        id: Uuid::new_v4().to_string(),
        track_id: track.id.clone(),
        title: track.title.clone(),
        artist: track.artist.clone(),
        album: album_name,
        file_path: final_mp3.to_string_lossy().to_string(),
        folder_path: album_dir.to_string_lossy().to_string(),
        cover_path: if has_cover {
            Some(cover_jpg_path.to_string_lossy().to_string())
        } else {
            None
        },
        quality,
        platform: track.active_source.platform.as_str().to_string(),
        duration_sec: active_track.duration_sec.max(track.duration_sec),
        downloaded_at: Utc::now().timestamp(),
    };

    state
        .db
        .save_download(&record)
        .map_err(|e| format!("DB error: {}", e))?;

    Ok(record)
}

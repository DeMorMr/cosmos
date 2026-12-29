#![allow(dead_code, non_snake_case)]

mod backend;
mod cosmos_link;

pub use backend::{db, models, providers, AppState};

use backend::models::{AppSettings, HomeFeed, Track};
use backend::providers::{aggregator, importer, metadata, soundcloud};
use jni::objects::{JClass, JString};
use jni::sys::jstring;
use jni::JNIEnv;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

struct CoreHandle {
    rt: Arc<tokio::runtime::Runtime>,
    state: Arc<AppState>,
}

static CORE: OnceLock<CoreHandle> = OnceLock::new();

fn core() -> Result<&'static CoreHandle, String> {
    CORE.get().ok_or_else(|| "CosmosCore not initialized".to_string())
}

fn get_str(env: &mut JNIEnv, s: JString) -> String {
    env.get_string(&s)
        .map(|js| js.into())
        .unwrap_or_default()
}

fn out_str(env: &mut JNIEnv, s: String) -> jstring {
    env.new_string(s)
        .map(|js| js.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

fn err_json(msg: &str) -> String {
    serde_json::json!({ "error": msg }).to_string()
}

fn ok_json<T: serde::Serialize>(val: &T) -> String {
    serde_json::to_string(val).unwrap_or_else(|e| err_json(&e.to_string()))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeInit(
    mut env: JNIEnv,
    _class: JClass,
    files_dir: JString,
) -> jstring {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("CosmosCore"),
    );

    if CORE.get().is_some() {
        return out_str(&mut env, "{\"ok\":true}".to_string());
    }

    let dir = get_str(&mut env, files_dir);
    backend::set_android_data_root(PathBuf::from(dir));

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .thread_name("cosmos-core-io")
        .build()
    {
        Ok(r) => Arc::new(r),
        Err(e) => {
            return out_str(&mut env, err_json(&format!("Tokio runtime error: {}", e)));
        }
    };

    match AppState::init(&rt) {
        Ok(state) => {
            let _ = CORE.set(CoreHandle { rt, state });
            log::info!("CosmosCore initialized successfully");
            out_str(&mut env, "{\"ok\":true}".to_string())
        }
        Err(e) => {
            log::error!("CosmosCore init failed: {}", e);
            out_str(&mut env, err_json(&e))
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeGetCachedHome(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let res = (|| -> Result<String, String> {
        let c = core()?;
        if let Some(raw) = c.state.db.get_kv("home_feed_cache_v1") {
            if let Ok(feed) = serde_json::from_str::<HomeFeed>(&raw) {
                if aggregator::has_remote_tracks(&feed) {
                    return Ok(raw);
                }
            }
        }
        Ok("null".to_string())
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeFetchHome(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let feed = c.rt.block_on(aggregator::get_home_feed(&c.state));
        if aggregator::has_remote_tracks(&feed) {
            if let Ok(raw) = serde_json::to_string(&feed) {
                c.state.db.set_kv("home_feed_cache_v1", &raw);
                return Ok(raw);
            }
        }
        Ok(ok_json(&feed))
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeGetMyWave(
    mut env: JNIEnv,
    _class: JClass,
    exclude_json: JString,
    reset: jni::sys::jboolean,
) -> jstring {
    let exc_raw = get_str(&mut env, exclude_json);
    let exclude_ids: std::collections::HashSet<String> = serde_json::from_str::<Vec<String>>(&exc_raw)
        .unwrap_or_default()
        .into_iter()
        .collect();
    let res = (|| -> Result<String, String> {
        let c = core()?;
        if reset != 0 {
            aggregator::reset_wave_session();
        }
        let mut tracks = match c.rt.block_on(aggregator::get_my_wave(&c.state, None, None)) {
            Ok(ts) if !ts.is_empty() => ts,
            _ => {
                // Fallback to cached home feed seed tracks if user has no likes yet
                let feed = c
                    .state
                    .db
                    .get_kv("home_feed_cache_v1")
                    .and_then(|raw| serde_json::from_str::<HomeFeed>(&raw).ok());
                feed.map(|f| {
                    if !f.wave_seed_tracks.is_empty() {
                        f.wave_seed_tracks
                    } else {
                        f.collections.into_iter().flat_map(|col| col.tracks).collect()
                    }
                })
                .unwrap_or_default()
            }
        };
        if !exclude_ids.is_empty() {
            let filtered: Vec<Track> = tracks
                .iter()
                .filter(|t| !exclude_ids.contains(&t.id))
                .cloned()
                .collect();
            if !filtered.is_empty() {
                tracks = filtered;
            }
        }
        Ok(ok_json(&tracks))
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeSearchRich(
    mut env: JNIEnv,
    _class: JClass,
    query: JString,
) -> jstring {
    let q = get_str(&mut env, query);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let resp = c.rt.block_on(aggregator::search_rich(&c.state, &q));
        Ok(ok_json(&resp))
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeGetArtistProfile(
    mut env: JNIEnv,
    _class: JClass,
    artist_id: JString,
) -> jstring {
    let id = get_str(&mut env, artist_id);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let prof = c
            .rt
            .block_on(soundcloud::get_artist_profile(&c.state.http, &id))?;
        Ok(ok_json(&prof))
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeGetArtistWave(
    mut env: JNIEnv,
    _class: JClass,
    artist_id: JString,
) -> jstring {
    let id = get_str(&mut env, artist_id);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let tracks = c
            .rt
            .block_on(soundcloud::get_artist_wave(&c.state.http, &id));
        Ok(ok_json(&tracks))
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeGetAlbumDetail(
    mut env: JNIEnv,
    _class: JClass,
    album_id: JString,
) -> jstring {
    let id = get_str(&mut env, album_id);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let det = c
            .rt
            .block_on(soundcloud::get_album_detail(&c.state.http, &id))?;
        Ok(ok_json(&det))
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeGetSimilarTracks(
    mut env: JNIEnv,
    _class: JClass,
    track_json: JString,
) -> jstring {
    let raw = get_str(&mut env, track_json);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let track: Track = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let sim = c.rt.block_on(aggregator::get_similar_tracks(&c.state, &track));
        Ok(ok_json(&sim))
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeResolveStreamUrl(
    mut env: JNIEnv,
    _class: JClass,
    track_json: JString,
) -> jstring {
    let raw = get_str(&mut env, track_json);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let track: Track = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        if let Some(lp) = track.local_path.as_ref() {
            if let (Ok(canon_p), Ok(canon_dl)) = (
                std::fs::canonicalize(PathBuf::from(lp)),
                std::fs::canonicalize(&c.state.downloads_dir),
            ) {
                if canon_p.is_file()
                    && canon_p.starts_with(&canon_dl)
                    && c.state.db.has_download_path(lp)
                {
                    return Ok(serde_json::json!({
                        "url": format!("file://{}", canon_p.to_string_lossy()),
                        "isLocal": true
                    })
                    .to_string());
                }
            }
        }
        let sid = track.active_source.id.trim_start_matches("sc_");
        let resolved = c
            .rt
            .block_on(soundcloud::resolve_stream_url(&c.state.http, sid, &track.active_source.url));
        match resolved {
            Ok(url) if url.starts_with("https://") => {
                Ok(serde_json::json!({ "url": url, "isLocal": false }).to_string())
            }
            _ => {
                // Fallback to unencrypted mirror
                if let Some(mirror) = c.rt.block_on(soundcloud::find_unencrypted_mirror(&c.state.http, &track)) {
                    let mid = mirror.active_source.id.trim_start_matches("sc_");
                    let url = c
                        .rt
                        .block_on(soundcloud::resolve_stream_url(&c.state.http, mid, &mirror.active_source.url))?;
                    if !url.starts_with("https://") {
                        return Err("Небезопасный URL потока".to_string());
                    }
                    Ok(serde_json::json!({ "url": url, "isLocal": false, "mirror": true }).to_string())
                } else {
                    Err("Не удалось получить поток".to_string())
                }
            }
        }
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeFetchLyrics(
    mut env: JNIEnv,
    _class: JClass,
    artist: JString,
    title: JString,
    duration_sec: jni::sys::jlong,
) -> jstring {
    let a = get_str(&mut env, artist);
    let t = get_str(&mut env, title);
    let dur = duration_sec.max(0) as u64;
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let lr = c
            .rt
            .block_on(metadata::fetch_lyrics(&c.state.http, &a, &t, dur));
        Ok(ok_json(&lr))
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeGetSnapshot(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let likes = c.state.db.get_likes().unwrap_or_default();
        let playlists = c.state.db.get_playlists().unwrap_or_default();
        let history = c.state.db.get_history(120).unwrap_or_default();
        let downloads = c.state.db.get_downloads().unwrap_or_default();
        let settings = c.state.db.get_settings().unwrap_or_default();
        Ok(serde_json::json!({
            "likes": likes,
            "playlists": playlists,
            "history": history,
            "downloads": downloads,
            "settings": settings,
        })
        .to_string())
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeToggleLike(
    mut env: JNIEnv,
    _class: JClass,
    track_json: JString,
) -> jstring {
    let raw = get_str(&mut env, track_json);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let track: Track = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let liked = c.state.db.toggle_like(&track).map_err(|e| e.to_string())?;
        let likes = c.state.db.get_likes().unwrap_or_default();
        Ok(serde_json::json!({ "liked": liked, "likes": likes }).to_string())
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeRecordHistory(
    mut env: JNIEnv,
    _class: JClass,
    track_json: JString,
) -> jstring {
    let raw = get_str(&mut env, track_json);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let track: Track = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let _ = c.state.db.record_history(&track);
        let history = c.state.db.get_history(120).unwrap_or_default();
        Ok(ok_json(&history))
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeSaveSettings(
    mut env: JNIEnv,
    _class: JClass,
    settings_json: JString,
) -> jstring {
    let raw = get_str(&mut env, settings_json);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let mut s: AppSettings = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        for b in &mut s.eq_bands {
            *b = if b.is_finite() { b.clamp(-12.0, 12.0) } else { 0.0 };
        }
        s.vibe_intensity = if s.vibe_intensity.is_finite() {
            s.vibe_intensity.clamp(0.15, 1.15)
        } else {
            0.85
        };
        if cfg!(target_os = "android") {
            s.vk_token = None;
            s.download_dir.clear();
        }
        c.state.db.save_settings(&s).map_err(|e| e.to_string())?;
        Ok("{\"ok\":true}".to_string())
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeExportLink(
    mut env: JNIEnv,
    _class: JClass,
    kind: JString,
) -> jstring {
    let k = get_str(&mut env, kind);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let likes = c.state.db.get_likes().unwrap_or_default();
        let pls = if k == "likes" {
            Vec::new()
        } else {
            c.state.db.get_playlists().unwrap_or_default()
        };
        let (link, count) = cosmos_link::encode_cosmos_link(&k, &likes, &pls);
        let qr = cosmos_link::build_qr_matrix(&link).map(|(side, bits)| {
            let s: String = bits.into_iter().map(|b| if b { '1' } else { '0' }).collect();
            serde_json::json!({ "side": side, "bits": s })
        });
        Ok(serde_json::json!({
            "link": link,
            "count": count,
            "qr": qr,
        })
        .to_string())
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeImportLink(
    mut env: JNIEnv,
    _class: JClass,
    link: JString,
    target_likes: jni::sys::jboolean,
) -> jstring {
    let l = get_str(&mut env, link);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let payload = cosmos_link::decode_cosmos_link(&l)?;
        let mut all_ids: Vec<String> = Vec::new();
        if let Some(ref ls) = payload.l {
            all_ids.extend(ls.iter().cloned());
        }
        if let Some(ref pls) = payload.p {
            for pl in pls {
                all_ids.extend(pl.t.iter().cloned());
            }
        }
        all_ids.sort();
        all_ids.dedup();
        let tracks = c.rt.block_on(soundcloud::fetch_tracks_by_ids(&c.state.http, &all_ids));
        let mut imported = 0usize;
        if target_likes != 0 {
            for t in &tracks {
                if c.state.db.add_like(t).unwrap_or(false) {
                    imported += 1;
                }
            }
        } else {
            let map: std::collections::HashMap<String, Track> = tracks
                .into_iter()
                .map(|t| (t.active_source.id.trim_start_matches("sc_").to_string(), t))
                .collect();
            if let Some(ls) = payload.l {
                for id in ls {
                    if let Some(t) = map.get(&id) {
                        if c.state.db.add_like(t).unwrap_or(false) {
                            imported += 1;
                        }
                    }
                }
            }
            if let Some(pls) = payload.p {
                for pl in pls {
                    if let Ok(created) = c.state.db.create_playlist(&pl.n, None) {
                        for id in pl.t {
                            if let Some(t) = map.get(&id) {
                                if c.state.db.add_to_playlist(&created.id, t).is_ok() {
                                    imported += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(serde_json::json!({
            "imported": imported,
            "likes": c.state.db.get_likes().unwrap_or_default(),
            "playlists": c.state.db.get_playlists().unwrap_or_default(),
        })
        .to_string())
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeRecordListen(
    mut env: JNIEnv,
    _class: JClass,
    track_json: JString,
    listened_sec: jni::sys::jdouble,
    duration_sec: jni::sys::jdouble,
    completed: jni::sys::jboolean,
    skipped: jni::sys::jboolean,
) {
    let raw = get_str(&mut env, track_json);
    if let Ok(c) = core() {
        if let Ok(track) = serde_json::from_str::<Track>(&raw) {
            let _ = c.state.db.record_track_listen(
                &track,
                listened_sec,
                duration_sec,
                completed != 0,
                skipped != 0,
            );
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeCreatePlaylist(
    mut env: JNIEnv,
    _class: JClass,
    name: JString,
) -> jstring {
    let n = get_str(&mut env, name);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let _ = c.state.db.create_playlist(&n, None).map_err(|e| e.to_string())?;
        Ok(ok_json(&c.state.db.get_playlists().unwrap_or_default()))
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeDeletePlaylist(
    mut env: JNIEnv,
    _class: JClass,
    playlist_id: JString,
) -> jstring {
    let pid = get_str(&mut env, playlist_id);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        c.state.db.delete_playlist(&pid).map_err(|e| e.to_string())?;
        Ok(ok_json(&c.state.db.get_playlists().unwrap_or_default()))
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeAddToPlaylist(
    mut env: JNIEnv,
    _class: JClass,
    playlist_id: JString,
    track_json: JString,
) -> jstring {
    let pid = get_str(&mut env, playlist_id);
    let raw = get_str(&mut env, track_json);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let t: Track = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        c.state.db.add_to_playlist(&pid, &t).map_err(|e| e.to_string())?;
        Ok(ok_json(&c.state.db.get_playlists().unwrap_or_default()))
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeRemoveFromPlaylist(
    mut env: JNIEnv,
    _class: JClass,
    playlist_id: JString,
    track_id: JString,
) -> jstring {
    let pid = get_str(&mut env, playlist_id);
    let tid = get_str(&mut env, track_id);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        c.state.db.remove_from_playlist(&pid, &tid).map_err(|e| e.to_string())?;
        Ok(ok_json(&c.state.db.get_playlists().unwrap_or_default()))
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeClonePlaylist(
    mut env: JNIEnv,
    _class: JClass,
    name: JString,
    tracks_json: JString,
) -> jstring {
    let n = get_str(&mut env, name);
    let raw = get_str(&mut env, tracks_json);
    let res = (|| -> Result<String, String> {
        let c = core()?;
        let clean_name = n.trim();
        let final_name = if clean_name.is_empty() {
            "Сохранённый плейлист"
        } else {
            clean_name
        };
        let tracks: Vec<Track> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        if tracks.is_empty() {
            return Err("Нет треков для сохранения".to_string());
        }
        let pl = c
            .state
            .db
            .create_playlist(final_name, None)
            .map_err(|e| e.to_string())?;
        for t in tracks.iter().take(2000) {
            let _ = c.state.db.add_to_playlist(&pl.id, t);
        }
        Ok(serde_json::json!({
            "playlistId": pl.id,
            "playlists": c.state.db.get_playlists().unwrap_or_default(),
        })
        .to_string())
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

#[no_mangle]
pub extern "system" fn Java_com_cosmos_kt_data_CosmosCore_nativeImportExternal(
    mut env: JNIEnv,
    _class: JClass,
    kind: JString,
    input: JString,
    dest_mode: JString,
    dest_value: JString,
) -> jstring {
    let k = get_str(&mut env, kind);
    let raw_input = get_str(&mut env, input);
    let mode = get_str(&mut env, dest_mode);
    let dval = get_str(&mut env, dest_value);

    let res = (|| -> Result<String, String> {
        let c = core()?;
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let noop_prog = Arc::new(|_: usize, _: usize, _: usize| {});
        let noop_stage = Arc::new(|_: String| {});
        let imp = c.rt.block_on(async {
            match k.as_str() {
                "sc_likes" => importer::import_soundcloud_likes(&c.state.http, &raw_input).await,
                "sc_playlist" => {
                    importer::import_soundcloud_playlist(&c.state.http, &raw_input).await
                }
                "ym_playlist" => {
                    importer::import_yandex_playlist(&c.state.http, &raw_input, cancel, noop_prog)
                        .await
                }
                "ym_likes" => {
                    importer::import_yandex_likes(
                        &c.state.http,
                        &raw_input,
                        cancel,
                        noop_prog,
                        noop_stage,
                    )
                    .await
                }
                "sp_playlist" => {
                    importer::import_spotify_playlist(&c.state.http, &raw_input, cancel, noop_prog)
                        .await
                }
                _ => Err("Неизвестный тип импорта".to_string()),
            }
        })?;
        let matched = imp.tracks.len();
        let total = imp.total_source;
        let mut target_pl_id: Option<String> = None;
        let message = match mode.as_str() {
            "likes" => {
                for t in &imp.tracks {
                    let _ = c.state.db.add_like(t);
                }
                format!("Добавлено {} из {} треков в «Любимые»", matched, total)
            }
            "existing" => {
                let pid = dval.trim().to_string();
                if pid.is_empty() {
                    return Err("Не выбран плейлист".to_string());
                }
                for t in &imp.tracks {
                    let _ = c.state.db.add_to_playlist(&pid, t);
                }
                target_pl_id = Some(pid);
                format!("Добавлено {} из {} треков в плейлист", matched, total)
            }
            _ => {
                let pl_name = if dval.trim().is_empty() {
                    imp.title.clone()
                } else {
                    dval.trim().to_string()
                };
                let pl = c
                    .state
                    .db
                    .create_playlist(&pl_name, None)
                    .map_err(|e| e.to_string())?;
                for t in &imp.tracks {
                    let _ = c.state.db.add_to_playlist(&pl.id, t);
                }
                target_pl_id = Some(pl.id);
                format!("Сохранено {} из {} треков в «{}»", matched, total, pl_name)
            }
        };
        Ok(serde_json::json!({
            "ok": true,
            "message": message,
            "playlistId": target_pl_id,
            "likes": c.state.db.get_likes().unwrap_or_default(),
            "playlists": c.state.db.get_playlists().unwrap_or_default(),
        })
        .to_string())
    })();
    out_str(&mut env, res.unwrap_or_else(|e| err_json(&e)))
}

use crate::models::{
    AlbumDetail, AlbumSummary, ArtistProfile, ArtistSummary, Platform, Track, TrackSource,
};
use crate::providers::yt_dlp_path;
use futures_util::future::join_all;
use regex::Regex;
use reqwest::Client;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use tokio::process::Command;
use tokio::sync::RwLock;

static SC_CLIENT_ID: OnceLock<RwLock<Option<String>>> = OnceLock::new();
static SC_TRANSCODINGS: OnceLock<RwLock<HashMap<String, Vec<(String, String, String)>>>> = OnceLock::new();
static SC_USER_STATS: OnceLock<RwLock<HashMap<String, (Option<u64>, Option<u64>)>>> = OnceLock::new();
static SC_USER_VERIFIED: OnceLock<RwLock<HashMap<String, bool>>> = OnceLock::new();
static YM_RESOLVED_CACHE: OnceLock<RwLock<HashMap<String, (std::time::Instant, Vec<Track>)>>> = OnceLock::new();

fn user_stats_cache() -> &'static RwLock<HashMap<String, (Option<u64>, Option<u64>)>> {
    SC_USER_STATS.get_or_init(|| RwLock::new(HashMap::new()))
}

fn user_verified_cache() -> &'static RwLock<HashMap<String, bool>> {
    SC_USER_VERIFIED.get_or_init(|| RwLock::new(HashMap::new()))
}

fn ym_cache() -> &'static RwLock<HashMap<String, (std::time::Instant, Vec<Track>)>> {
    YM_RESOLVED_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

async fn ym_cache_insert(key: String, tracks: Vec<Track>) {
    let mut w = ym_cache().write().await;
    w.retain(|_, (ts, _)| ts.elapsed().as_secs() < 3600);
    if w.len() >= 32 {
        w.clear();
    }
    w.insert(key, (std::time::Instant::now(), tracks));
}

pub async fn get_cached_user_stats(artist_id: &str) -> Option<(Option<u64>, Option<u64>)> {
    let r = user_stats_cache().read().await;
    r.get(artist_id).copied()
}

/// Checks whether a SoundCloud user is verified OR has > 10,000 followers.
/// Uses the in-memory cache first and queries `/users/{id}` only when missing.
pub async fn is_verified_or_popular_user(client: &Client, artist_id: &str) -> bool {
    if artist_id.is_empty() || !artist_id.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let cached_ver = { user_verified_cache().read().await.get(artist_id).copied() };
    let cached_stats = { user_stats_cache().read().await.get(artist_id).copied() };

    if let (Some(ver), Some((Some(followers), _))) = (cached_ver, cached_stats) {
        return ver || followers > 10_000;
    }
    if cached_ver == Some(true) {
        return true;
    }
    if let Some((Some(followers), _)) = cached_stats {
        if followers > 10_000 {
            return true;
        }
    }

    let Some(cid) = get_client_id(client).await else {
        return false;
    };
    let url = format!(
        "https://api-v2.soundcloud.com/users/{}?client_id={}",
        artist_id, cid
    );
    let Some(v) = sc_get_json(client, &url).await else {
        return false;
    };
    let verified = v.get("verified").and_then(|b| b.as_bool()).unwrap_or(false);
    let followers = v.get("followers_count").and_then(|n| n.as_u64());
    let track_count = v.get("track_count").and_then(|n| n.as_u64());

    {
        let mut w = user_verified_cache().write().await;
        if w.len() > 800 {
            w.clear();
        }
        w.insert(artist_id.to_string(), verified);
    }
    if followers.is_some() || track_count.is_some() {
        let mut w = user_stats_cache().write().await;
        if w.len() > 800 {
            w.clear();
        }
        w.insert(artist_id.to_string(), (followers, track_count));
    }

    verified || followers.unwrap_or(0) > 10_000
}

/// Fetches recent track reposts from a SoundCloud user's public stream.
pub async fn fetch_artist_reposts(client: &Client, artist_id: &str, limit: usize) -> Vec<Track> {
    let Some(cid) = get_client_id(client).await else {
        return vec![];
    };
    let url = format!(
        "https://api-v2.soundcloud.com/stream/users/{}/reposts?limit={}&client_id={}",
        artist_id,
        limit.min(25),
        cid
    );
    let Some(json) = sc_get_json(client, &url).await else {
        return vec![];
    };
    let Some(arr) = json.get("collection").and_then(|v| v.as_array()) else {
        return vec![];
    };
    let raw_tracks: Vec<Value> = arr
        .iter()
        .filter(|it| it.get("type").and_then(|t| t.as_str()) == Some("track-repost"))
        .filter_map(|it| it.get("track").cloned())
        .collect();
    parse_and_cache_tracks(&raw_tracks, limit).await
}

fn sc_cache() -> &'static RwLock<Option<String>> {
    SC_CLIENT_ID.get_or_init(|| RwLock::new(None))
}

pub async fn seed_client_id(cid: String) {
    if !cid.trim().is_empty() {
        let mut w = sc_cache().write().await;
        *w = Some(cid.trim().to_string());
    }
}

fn transcoding_cache() -> &'static RwLock<HashMap<String, Vec<(String, String, String)>>> {
    SC_TRANSCODINGS.get_or_init(|| RwLock::new(HashMap::new()))
}

async fn store_transcodings(track_id: &str, v: &Value) {
    let Some(arr) = v.pointer("/media/transcodings").and_then(|x| x.as_array()) else {
        return;
    };
    let mut entries = Vec::new();
    for t in arr {
        if t.get("snipped").and_then(|s| s.as_bool()) == Some(true) {
            continue;
        }
        let Some(proto) = t.pointer("/format/protocol").and_then(|p| p.as_str()) else {
            continue;
        };
        let mime = t
            .pointer("/format/mime_type")
            .and_then(|m| m.as_str())
            .unwrap_or("")
            .to_string();
        let Some(t_url) = t.get("url").and_then(|u| u.as_str()) else {
            continue;
        };
        entries.push((proto.to_string(), mime, t_url.to_string()));
    }
    if !entries.is_empty() {
        let mut w = transcoding_cache().write().await;
        if w.len() > 300 {
            w.clear();
        }
        w.insert(track_id.to_string(), entries);
    }
}

pub async fn get_client_id(client: &Client) -> Option<String> {
    {
        let cached = sc_cache().read().await;
        if let Some(id) = cached.as_ref() {
            return Some(id.clone());
        }
    }

    let html = client
        .get("https://soundcloud.com")
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;

    let script_re = Regex::new(r#"https://a-v2\.sndcdn\.com/assets/[^\s"']+\.js"#).ok()?;
    let cid_re = Regex::new(r#"client_id[:=]["']?([a-zA-Z0-9]{20,40})["']?"#).ok()?;

    let mut urls: Vec<String> = script_re
        .find_iter(&html)
        .map(|m| m.as_str().to_string())
        .collect();
    urls.reverse();
    let targets: Vec<String> = urls.into_iter().take(5).collect();

    // Fetch JS assets concurrently for much faster cold start
    let futs = targets.into_iter().map(|js_url| {
        let c = client.clone();
        async move {
            let resp = c.get(&js_url).send().await.ok()?;
            resp.text().await.ok()
        }
    });
    let bodies = join_all(futs).await;
    for js in bodies.into_iter().flatten() {
        if let Some(caps) = cid_re.captures(&js) {
            if let Some(m) = caps.get(1) {
                let cid = m.as_str().to_string();
                let mut w = sc_cache().write().await;
                *w = Some(cid.clone());
                return Some(cid);
            }
        }
    }
    None
}

fn upscale_art(url: &str) -> String {
    url.replace("-large", "-t500x500")
}

fn parse_artist_summary(v: &Value) -> Option<ArtistSummary> {
    let id = v.get("id")?.as_u64()?;
    let name = v
        .get("username")
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() {
        return None;
    }
    let avatar_url = v
        .get("avatar_url")
        .and_then(|u| u.as_str())
        .filter(|s| !s.contains("default_avatar"))
        .map(upscale_art);
    let followers_count = v.get("followers_count").and_then(|n| n.as_u64()).unwrap_or(0);
    let track_count = v.get("track_count").and_then(|n| n.as_u64()).unwrap_or(0);
    let verified = v.get("verified").and_then(|b| b.as_bool()).unwrap_or(false);
    let city = v
        .get("city")
        .and_then(|c| c.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string());
    let permalink_url = v
        .get("permalink_url")
        .and_then(|u| u.as_str())
        .unwrap_or("")
        .to_string();

    Some(ArtistSummary {
        id: id.to_string(),
        name,
        avatar_url,
        followers_count,
        track_count,
        verified,
        city,
        permalink_url,
    })
}

fn parse_album_summary(v: &Value) -> Option<AlbumSummary> {
    let id = v.get("id")?.as_u64()?;
    let title = v.get("title")?.as_str()?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let artist = v
        .pointer("/user/username")
        .and_then(|u| u.as_str())
        .unwrap_or("Unknown Artist")
        .to_string();
    let artist_id = v
        .pointer("/user/id")
        .and_then(|u| u.as_u64())
        .map(|n| n.to_string());
    let cover_url = v
        .get("artwork_url")
        .and_then(|u| u.as_str())
        .or_else(|| {
            v.get("tracks")
                .and_then(|t| t.as_array())
                .and_then(|arr| arr.iter().find_map(|tr| tr.get("artwork_url").and_then(|u| u.as_str())))
        })
        .or_else(|| v.pointer("/user/avatar_url").and_then(|u| u.as_str()))
        .map(upscale_art);
    let track_count = v.get("track_count").and_then(|n| n.as_u64()).unwrap_or(0);
    let is_album = v.get("is_album").and_then(|b| b.as_bool()).unwrap_or(false);
    let release_date = v
        .get("release_date")
        .or_else(|| v.get("created_at"))
        .and_then(|s| s.as_str())
        .map(|s| s.chars().take(4).collect::<String>());
    let permalink_url = v
        .get("permalink_url")
        .and_then(|u| u.as_str())
        .unwrap_or("")
        .to_string();

    Some(AlbumSummary {
        id: id.to_string(),
        title,
        artist,
        artist_id,
        cover_url,
        track_count,
        is_album,
        release_date,
        permalink_url,
    })
}

fn parse_sc_track_sync(v: &Value) -> Option<(Track, String)> {
    let id_num = v.get("id")?.as_u64()?;
    let title = v.get("title")?.as_str()?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let artist = v
        .pointer("/user/username")
        .and_then(|u| u.as_str())
        .unwrap_or("Unknown Artist")
        .to_string();
    let artist_id = v
        .pointer("/user/id")
        .and_then(|u| u.as_u64())
        .map(|n| n.to_string());
    let permalink = v
        .get("permalink_url")
        .and_then(|u| u.as_str())
        .unwrap_or("")
        .to_string();
    if permalink.is_empty() {
        return None;
    }
    let duration_ms = v.get("duration").and_then(|d| d.as_u64()).unwrap_or(0);
    let duration_sec = duration_ms / 1000;
    let cover_url = v
        .get("artwork_url")
        .and_then(|u| u.as_str())
        .or_else(|| v.pointer("/user/avatar_url").and_then(|u| u.as_str()))
        .map(upscale_art);
    let album = v
        .pointer("/publisher_metadata/album_title")
        .and_then(|a| a.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let playback_count = v.get("playback_count").and_then(|n| n.as_u64());
    let likes_count = v.get("likes_count").and_then(|n| n.as_u64());
    let genre = v
        .get("genre")
        .and_then(|g| g.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let created_at = v
        .get("created_at")
        .and_then(|s| s.as_str())
        .map(|s| s.chars().take(10).collect::<String>());
    let explicit = v
        .pointer("/publisher_metadata/explicit")
        .and_then(|b| b.as_bool())
        .unwrap_or(false);

    let id_str = id_num.to_string();
    let source = TrackSource {
        platform: Platform::SoundCloud,
        id: id_str.clone(),
        url: permalink,
        stream_url: None,
        duration_sec: if duration_sec > 0 { Some(duration_sec) } else { None },
        bitrate_label: Some("128k".to_string()),
    };

    Some((
        Track {
            id: format!("sc_{}", id_num),
            title,
            artist,
            artist_id,
            album,
            cover_url,
            duration_sec,
            playback_count,
            likes_count,
            genre,
            created_at,
            active_source: source.clone(),
            sources: vec![source],
            explicit,
            is_local: false,
            local_path: None,
        },
        id_str,
    ))
}

async fn parse_and_cache_tracks(items: &[Value], limit: usize) -> Vec<Track> {
    let mut out = Vec::new();
    for v in items {
        if out.len() >= limit {
            break;
        }
        if let Some((track, id_str)) = parse_sc_track_sync(v) {
            store_transcodings(&id_str, v).await;
            if let Some(ref aid) = track.artist_id {
                let followers = v.pointer("/user/followers_count").and_then(|n| n.as_u64());
                let track_count = v.pointer("/user/track_count").and_then(|n| n.as_u64());
                let verified = v.pointer("/user/verified").and_then(|b| b.as_bool());
                if followers.is_some() || track_count.is_some() {
                    let mut w = user_stats_cache().write().await;
                    if w.len() > 800 {
                        w.clear();
                    }
                    w.insert(aid.clone(), (followers, track_count));
                }
                if let Some(ver) = verified {
                    let mut w = user_verified_cache().write().await;
                    if w.len() > 800 {
                        w.clear();
                    }
                    w.insert(aid.clone(), ver);
                }
            }
            out.push(track);
        }
    }
    out
}

async fn sc_get_json(client: &Client, url: &str) -> Option<Value> {
    let r = client.get(url).send().await.ok()?;
    if r.status().as_u16() == 401 || r.status().as_u16() == 403 {
        let mut w = sc_cache().write().await;
        *w = None;
        return None;
    }
    if !r.status().is_success() {
        return None;
    }
    r.json::<Value>().await.ok()
}

pub async fn search(client: &Client, query: &str, limit: usize) -> Vec<Track> {
    let Some(cid) = get_client_id(client).await else {
        return vec![];
    };
    let url = format!(
        "https://api-v2.soundcloud.com/search/tracks?q={}&client_id={}&limit={}",
        urlencoding::encode(query),
        cid,
        limit
    );
    let Some(json) = sc_get_json(client, &url).await else {
        return vec![];
    };
    let Some(arr) = json.get("collection").and_then(|v| v.as_array()) else {
        return vec![];
    };
    parse_and_cache_tracks(arr, limit).await
}

async fn fetch_rotating_scene(
    client: &Client,
    core_artists: &[&str],
    peer_artists: &[&str],
    core_pick: usize,
    peer_pick: usize,
    min_plays_for_pop: u64,
    limit: usize,
    salt: usize,
) -> Vec<Track> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static ROTATION: AtomicUsize = AtomicUsize::new(0);

    let tick = ROTATION.fetch_add(1, Ordering::Relaxed);
    let now_seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_secs() as usize) / 60 ^ (d.subsec_nanos() as usize))
        .unwrap_or(0)
        .wrapping_add(tick.wrapping_mul(7))
        .wrapping_add(salt.wrapping_mul(31));

    let mut selected: Vec<&str> = Vec::with_capacity(core_pick + peer_pick);
    if !core_artists.is_empty() {
        let core_start = now_seed % core_artists.len();
        for i in 0..core_pick.min(core_artists.len()) {
            let candidate = core_artists[(core_start + i * 2) % core_artists.len()];
            if !selected.contains(&candidate) {
                selected.push(candidate);
            }
        }
        // Fill if step*len caused collisions
        for candidate in core_artists {
            if selected.len() >= core_pick.min(core_artists.len()) {
                break;
            }
            if !selected.contains(candidate) {
                selected.push(candidate);
            }
        }
    }
    if !peer_artists.is_empty() {
        let peer_start = (now_seed.wrapping_mul(3) + 5) % peer_artists.len();
        let target_total = selected.len() + peer_pick.min(peer_artists.len());
        for i in 0..peer_artists.len() {
            if selected.len() >= target_total {
                break;
            }
            let candidate = peer_artists[(peer_start + i * 3) % peer_artists.len()];
            if !selected.contains(&candidate) {
                selected.push(candidate);
            }
        }
    }

    let futs = selected.into_iter().map(|artist_name| {
        let c = client.clone();
        async move {
            let tracks = search(&c, artist_name, 14).await;
            (artist_name, tracks)
        }
    });
    let batches = join_all(futs).await;

    let is_junk = |t: &Track| -> bool {
        if t.duration_sec > 420 || (t.duration_sec > 0 && t.duration_sec < 45) {
            return true;
        }
        let tl = t.title.to_lowercase();
        tl.contains("bass boost")
            || tl.contains("slowed")
            || tl.contains("sped up")
            || tl.contains("speed up")
            || tl.contains("nightcore")
            || tl.contains("reverb")
            || tl.contains("1.1x")
            || tl.contains("1.2x")
            || tl.contains("type beat")
            || tl.contains("free beat")
            || tl.contains("mashup")
            || tl.contains("full album")
            || tl.contains("snippet")
            || tl.contains("leak")
            || tl.contains(".mp3")
    };

    let mut per_artist_picks: Vec<Vec<Track>> = Vec::new();
    for (artist_query, raw) in batches {
        let q_norm: String = artist_query
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect();
        let mut clean: Vec<Track> = raw
            .into_iter()
            .filter(|t| !is_junk(t) && t.playback_count.unwrap_or(0) >= min_plays_for_pop)
            .collect();
        if clean.is_empty() {
            continue;
        }

        // Prefer tracks uploaded by the artist themselves or mentioning the artist in title
        let matches_artist = |t: &Track| -> bool {
            let a_norm: String = t
                .artist
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect();
            let t_norm: String = t
                .title
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect();
            q_norm.len() >= 3 && (a_norm.contains(&q_norm) || q_norm.contains(&a_norm) || t_norm.contains(&q_norm))
        };
        let verified_clean: Vec<Track> = clean.iter().filter(|t| matches_artist(t)).cloned().collect();
        if verified_clean.len() >= 2 {
            clean = verified_clean;
        }

        let mut by_plays = clean.clone();
        by_plays.sort_by(|a, b| b.playback_count.unwrap_or(0).cmp(&a.playback_count.unwrap_or(0)));

        // Newest releases (sort by date descending, break ties by plays)
        clean.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.playback_count.unwrap_or(0).cmp(&a.playback_count.unwrap_or(0)))
        });

        let mut picks: Vec<Track> = Vec::new();
        let mut local_ids = HashSet::new();

        // Pick 2 rotated top-played tracks (preferring ones with artwork)
        let pop_pool = by_plays.len().min(6);
        if pop_pool > 0 {
            let o1 = now_seed % pop_pool;
            let o2 = (now_seed + 2) % pop_pool;
            for idx in [o1, o2] {
                let t = &by_plays[idx];
                if local_ids.insert(t.id.clone()) {
                    picks.push(t.clone());
                }
            }
        }
        // Plus 1 newest release (with real artwork preferred)
        for t in &clean {
            if t.cover_url.is_some() && local_ids.insert(t.id.clone()) {
                picks.push(t.clone());
                break;
            }
        }
        if picks.len() < 3 {
            for t in &clean {
                if local_ids.insert(t.id.clone()) {
                    picks.push(t.clone());
                    break;
                }
            }
        }
        if !picks.is_empty() {
            per_artist_picks.push(picks);
        }
    }

    // Round-robin interleave across artists so the playlist stays diverse
    let mut out: Vec<Track> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut seen_titles: HashSet<String> = HashSet::new();

    for round in 0..3 {
        let len = per_artist_picks.len();
        if len == 0 {
            break;
        }
        let shift = (now_seed + round * 3) % len;
        for i in 0..len {
            let bucket = &per_artist_picks[(shift + i) % len];
            if let Some(t) = bucket.get(round) {
                let mut core = t.title.to_lowercase();
                if let Some((_, right)) = core.split_once(" - ") {
                    core = right.to_string();
                } else if let Some((_, right)) = core.split_once(" — ") {
                    core = right.to_string();
                }
                if let Some((left, _)) = core.split_once('(') {
                    core = left.to_string();
                }
                let norm: String = core.chars().filter(|c| c.is_alphanumeric()).collect();
                if seen_ids.insert(t.id.clone())
                    && (norm.len() < 3 || seen_titles.insert(norm))
                {
                    out.push(t.clone());
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
        }
    }
    out
}

/// Fetches a rotating curated mix of the most popular & newest tracks from
/// core RU underground/new-school artists plus closely related scene peers.
pub async fn fetch_popular_ru_scene(client: &Client, limit: usize) -> Vec<Track> {
    const CORE_ARTISTS: &[&str] = &[
        "163ONMYNECK",
        "тёмный принц",
        "madk1d",
        "og buda",
        "Слава КПСС",
        "VILLIAN",
        "fleurnothappy",
        "Anonymous Ember",
        "SCALLY MILANO",
        "3g0th2002",
    ];

    const PEER_ARTISTS: &[&str] = &[
        "tewiq",
        "greyrock",
        "Fortuna 812",
        "elyaplugg!",
        "Kai Angel",
        "9mice",
        "Heronwater",
        "WormGanger",
        "YUNGWAY",
        "nkeeei",
        "Voskresenskii",
        "bushido zho",
        "Toxi$",
        "SODA LUV",
        "MAYOT",
        "LIL KRYSTALLL",
        "PLATINA",
        "cupsize",
        "baby melo",
        "Lovv66",
    ];

    fetch_rotating_scene(client, CORE_ARTISTS, PEER_ARTISTS, 6, 5, 2_000, limit, 1).await
}

/// Fetches a rotating curated mix of popular & fresh tracks from the modern US
/// underground rage / digicore / hyper-trap scene.
pub async fn fetch_us_scene_fresh(client: &Client, limit: usize) -> Vec<Track> {
    const CORE_ARTISTS: &[&str] = &[
        "slayr",
        "osamason",
        "LAZER DIM 700",
        "lucy bedroque",
        "bleood",
    ];

    const PEER_ARTISTS: &[&str] = &[
        "nettspend",
        "che",
        "xaviersobased",
        "prettifun",
        "2hollis",
        "edward skeletrix",
        "1oneam",
        "glokk40spaz",
        "yhapojj",
        "fakemink",
        "jane remover",
        "wifiskeleton",
        "egobreak",
        "lil shine",
        "nine vicious",
    ];

    fetch_rotating_scene(client, CORE_ARTISTS, PEER_ARTISTS, 5, 5, 5_000, limit, 17).await
}

async fn resolve_external_entries_to_sc(
    client: &Client,
    entries: Vec<(String, String, Option<String>)>,
) -> Vec<Track> {
    if entries.is_empty() {
        return vec![];
    }
    let futs = entries.into_iter().map(|(artist, title, art)| {
        let c = client.clone();
        async move {
            let q = format!("{} {}", artist, title);
            let candidates = search(&c, &q, 6).await;
            let title_low = title.to_lowercase();
            let pick = candidates
                .iter()
                .find(|t| {
                    let tl = t.title.to_lowercase();
                    !tl.contains("slowed")
                        && !tl.contains("sped up")
                        && !tl.contains("speed up")
                        && !tl.contains("bass boost")
                        && !tl.contains("nightcore")
                        && !tl.contains("reverb")
                        && (tl.contains(&title_low) || title_low.contains(&tl))
                        && (t.duration_sec == 0 || (t.duration_sec >= 55 && t.duration_sec <= 420))
                })
                .or_else(|| candidates.first())
                .cloned()?;
            let mut resolved = pick;
            if resolved.cover_url.is_none() {
                resolved.cover_url = art;
            }
            Some(resolved)
        }
    });

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in join_all(futs).await.into_iter().flatten() {
        if seen.insert(item.id.clone()) {
            out.push(item);
        }
    }
    out
}

fn extract_ym_cover(track_obj: &Value) -> Option<String> {
    let uri = track_obj
        .get("coverUri")
        .and_then(|u| u.as_str())
        .or_else(|| track_obj.pointer("/albums/0/coverUri").and_then(|u| u.as_str()))?;
    Some(format!("https://{}", uri.replace("%%", "400x400")))
}

fn extract_ym_entries(
    raw_items: &[Value],
    limit: usize,
    max_per_artist: usize,
    rotate: bool,
) -> Vec<(String, String, Option<String>)> {
    let mut parsed: Vec<(String, String, String, Option<String>)> = Vec::new();
    for item in raw_items {
        let tr = item.get("track").unwrap_or(item);
        let Some(title) = tr.get("title").and_then(|s| s.as_str()).map(|s| s.trim()) else {
            continue;
        };
        let artists: Vec<&str> = tr
            .get("artists")
            .and_then(|a| a.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.get("name").and_then(|n| n.as_str()))
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        if title.is_empty() || artists.is_empty() {
            continue;
        }
        let lead = artists[0].to_lowercase();
        let artist_display = artists.join(", ");
        let cover = extract_ym_cover(tr);
        parsed.push((lead, artist_display, title.to_string(), cover));
    }

    if rotate && parsed.len() > limit {
        let slot = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| (d.as_secs() / 900) as usize)
            .unwrap_or(0);
        let offset = (slot * 7) % parsed.len();
        parsed.rotate_left(offset);
    }

    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut out = Vec::new();
    for (lead, artist, title, cover) in parsed {
        let c = counts.entry(lead).or_insert(0);
        if *c >= max_per_artist {
            continue;
        }
        *c += 1;
        out.push((artist, title, cover));
        if out.len() >= limit {
            break;
        }
    }
    out
}

/// Fetches the live Yandex Music Russia Top-100 chart (public JSON, no token required),
/// capping at `max_per_artist` tracks per lead artist (default 2) so one album dump cannot dominate.
pub async fn fetch_yandex_chart_ru(
    client: &Client,
    limit: usize,
    max_per_artist: usize,
) -> Vec<Track> {
    let cache_key = format!("ym_chart_{}_{}", limit, max_per_artist);
    {
        let r = ym_cache().read().await;
        if let Some((ts, tracks)) = r.get(&cache_key) {
            if ts.elapsed().as_secs() < 1800 && !tracks.is_empty() {
                return tracks.clone();
            }
        }
    }

    let url = "https://api.music.yandex.net/landing3/chart";
    let resp = match client.get(url).send().await {
        Ok(r) if r.status().is_success() => r,
        _ => return vec![],
    };
    let Ok(json) = resp.json::<Value>().await else {
        return vec![];
    };
    let Some(items) = json.pointer("/result/chart/tracks").and_then(|v| v.as_array()) else {
        return vec![];
    };

    let entries = extract_ym_entries(items, limit, max_per_artist, false);
    let resolved = resolve_external_entries_to_sc(client, entries).await;
    if !resolved.is_empty() {
        ym_cache_insert(cache_key, resolved.clone()).await;
    }
    resolved
}

/// Fetches an open editorial playlist from Yandex Music (no token required)
/// and resolves tracks onto playable SoundCloud streams with a per-artist cap.
pub async fn fetch_yandex_playlist(
    client: &Client,
    owner: &str,
    kind: u64,
    limit: usize,
    max_per_artist: usize,
    rotate: bool,
) -> Vec<Track> {
    let cache_key = format!("ym_pl_{}_{}_{}", owner, kind, limit);
    {
        let r = ym_cache().read().await;
        if let Some((ts, tracks)) = r.get(&cache_key) {
            if ts.elapsed().as_secs() < 1800 && !tracks.is_empty() {
                return tracks.clone();
            }
        }
    }

    let url = format!(
        "https://api.music.yandex.net/users/{}/playlists/{}",
        owner, kind
    );
    let resp = match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => r,
        _ => return vec![],
    };
    let Ok(json) = resp.json::<Value>().await else {
        return vec![];
    };
    let Some(items) = json.pointer("/result/tracks").and_then(|v| v.as_array()) else {
        return vec![];
    };

    let entries = extract_ym_entries(items, limit, max_per_artist, rotate);
    let resolved = resolve_external_entries_to_sc(client, entries).await;
    if !resolved.is_empty() {
        ym_cache_insert(cache_key, resolved.clone()).await;
    }
    resolved
}

/// Fetches playable tracks from a public curated SoundCloud playlist,
/// hydrating stub track entries (id-only) via `/tracks?ids=...`.
pub async fn fetch_sc_playlist_tracks(client: &Client, playlist_id: &str, limit: usize) -> Vec<Track> {
    let cache_key = format!("sc_pl_{}_{}", playlist_id, limit);
    {
        let r = ym_cache().read().await;
        if let Some((ts, tracks)) = r.get(&cache_key) {
            if ts.elapsed().as_secs() < 1800 && !tracks.is_empty() {
                return tracks.clone();
            }
        }
    }

    let Some(cid) = get_client_id(client).await else {
        return vec![];
    };
    let url = format!(
        "https://api-v2.soundcloud.com/playlists/{}?client_id={}",
        playlist_id, cid
    );
    let Some(json) = sc_get_json(client, &url).await else {
        return vec![];
    };
    let Some(arr) = json.get("tracks").and_then(|v| v.as_array()) else {
        return vec![];
    };

    let mut full_values: Vec<Value> = Vec::new();
    let mut stub_ids: Vec<String> = Vec::new();

    for t in arr.iter().take(limit.max(24)) {
        if t.get("title").and_then(|s| s.as_str()).is_some() {
            full_values.push(t.clone());
        } else if let Some(id) = t.get("id").and_then(|n| n.as_u64()) {
            stub_ids.push(id.to_string());
        }
    }

    if !stub_ids.is_empty() {
        let ids_joined = stub_ids.into_iter().take(20).collect::<Vec<_>>().join(",");
        let hydrate_url = format!(
            "https://api-v2.soundcloud.com/tracks?ids={}&client_id={}",
            ids_joined, cid
        );
        if let Some(Value::Array(hydrated)) = sc_get_json(client, &hydrate_url).await {
            full_values.extend(hydrated);
        }
    }

    let tracks = parse_and_cache_tracks(&full_values, limit).await;
    if !tracks.is_empty() {
        ym_cache_insert(cache_key, tracks.clone()).await;
    }
    tracks
}

/// Resolves a list of numeric SoundCloud track IDs into full playable Track objects
/// in parallel batches of up to 40 IDs per request (used for compact `cosmos://` links).
pub async fn fetch_tracks_by_ids(client: &Client, ids: &[String]) -> Vec<Track> {
    let clean: Vec<String> = {
        let mut seen = HashSet::new();
        ids.iter()
            .map(|s| s.trim().trim_start_matches("sc_").to_string())
            .filter(|s| !s.is_empty() && s.len() <= 16 && s.chars().all(|c| c.is_ascii_digit()))
            .filter(|s| seen.insert(s.clone()))
            .take(5000)
            .collect()
    };
    if clean.is_empty() {
        return vec![];
    }
    let Some(cid) = get_client_id(client).await else {
        return vec![];
    };

    let mut by_id: HashMap<String, Track> = HashMap::new();
    let chunks: Vec<&[String]> = clean.chunks(40).collect();
    for wave in chunks.chunks(4) {
        let futs = wave.iter().map(|chunk| {
            let c = client.clone();
            let cid_c = cid.clone();
            let joined = chunk.join(",");
            async move {
                let url = format!(
                    "https://api-v2.soundcloud.com/tracks?ids={}&client_id={}",
                    joined, cid_c
                );
                let Some(Value::Array(arr)) = sc_get_json(&c, &url).await else {
                    return vec![];
                };
                parse_and_cache_tracks(&arr, arr.len()).await
            }
        });
        for batch in join_all(futs).await {
            for t in batch {
                by_id.insert(t.active_source.id.clone(), t);
            }
        }
    }
    // Preserve original ordering from the shared link
    clean.into_iter().filter_map(|id| by_id.remove(&id)).collect()
}

/// Fetches the most played Russian-language tracks uploaded in the last 30 days on SoundCloud.
pub async fn search_top_month_ru(client: &Client, limit: usize) -> Vec<Track> {
    let Some(cid) = get_client_id(client).await else {
        return vec![];
    };
    let queries = ["привет", "не", "я", "трек", "рэп"];
    let futs = queries.into_iter().map(|q| {
        let c = client.clone();
        let cid_c = cid.clone();
        async move {
            let url = format!(
                "https://api-v2.soundcloud.com/search/tracks?q={}&filter.created_at=last_month&client_id={}&limit=25",
                urlencoding::encode(q),
                cid_c
            );
            let json = sc_get_json(&c, &url).await?;
            let arr = json.get("collection")?.as_array()?;
            Some(parse_and_cache_tracks(arr, 25).await)
        }
    });
    let batches = join_all(futs).await;

    let mut by_id: HashMap<String, Track> = HashMap::new();
    for batch in batches.into_iter().flatten() {
        for t in batch {
            let combined = format!("{} {}", t.artist, t.title);
            let has_cyr = combined.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
            if !has_cyr {
                continue;
            }
            if t.duration_sec > 420 || (t.duration_sec > 0 && t.duration_sec < 55) {
                continue;
            }
            let tl = t.title.to_lowercase();
            if tl.contains("bass boost")
                || tl.contains("slowed")
                || tl.contains("sped up")
                || tl.contains("speed up")
                || tl.contains("nightcore")
                || tl.contains("reverb")
                || tl.contains("1.1x")
                || tl.contains("1.2x")
                || tl.contains("type beat")
                || tl.contains("mashup")
                || tl.contains("full album")
                || tl.contains(".mp3")
            {
                continue;
            }
            let plays = t.playback_count.unwrap_or(0);
            if plays < 1000 {
                continue;
            }
            by_id.entry(t.id.clone()).or_insert(t);
        }
    }

    let mut all: Vec<Track> = by_id.into_values().collect();
    all.sort_by(|a, b| b.playback_count.unwrap_or(0).cmp(&a.playback_count.unwrap_or(0)));

    // Deduplicate identical song titles uploaded by multiple accounts (keep highest-played)
    let mut seen_titles: HashSet<String> = HashSet::new();
    let mut out: Vec<Track> = Vec::new();
    for t in all {
        let mut core = t.title.to_lowercase();
        if let Some((_, right)) = core.split_once(" - ") {
            core = right.to_string();
        } else if let Some((_, right)) = core.split_once(" — ") {
            core = right.to_string();
        }
        if let Some((left, _)) = core.split_once('(') {
            core = left.to_string();
        }
        let norm: String = core.chars().filter(|c| c.is_alphanumeric()).collect();
        if norm.len() >= 3 && !seen_titles.insert(norm) {
            continue;
        }
        out.push(t);
        if out.len() >= limit {
            break;
        }
    }
    out
}

pub async fn search_users(client: &Client, query: &str, limit: usize) -> Vec<ArtistSummary> {
    let Some(cid) = get_client_id(client).await else {
        return vec![];
    };
    let url = format!(
        "https://api-v2.soundcloud.com/search/users?q={}&client_id={}&limit={}",
        urlencoding::encode(query),
        cid,
        limit
    );
    let Some(json) = sc_get_json(client, &url).await else {
        return vec![];
    };
    json.get("collection")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(parse_artist_summary).take(limit).collect())
        .unwrap_or_default()
}

pub async fn search_albums(client: &Client, query: &str, limit: usize) -> Vec<AlbumSummary> {
    let Some(cid) = get_client_id(client).await else {
        return vec![];
    };
    let q = urlencoding::encode(query);
    let alb_url = format!(
        "https://api-v2.soundcloud.com/search/albums?q={}&client_id={}&limit={}",
        q, cid, limit
    );
    let Some(j) = sc_get_json(client, &alb_url).await else {
        return vec![];
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    if let Some(arr) = j.get("collection").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(mut al) = parse_album_summary(item) {
                al.is_album = true;
                if seen.insert(al.id.clone()) {
                    out.push(al);
                }
            }
        }
    }
    out.truncate(limit);
    out
}

pub async fn search_playlists(client: &Client, query: &str, limit: usize) -> Vec<AlbumSummary> {
    let Some(cid) = get_client_id(client).await else {
        return vec![];
    };
    let q = urlencoding::encode(query);
    let pl_url = format!(
        "https://api-v2.soundcloud.com/search/playlists_without_albums?q={}&client_id={}&limit={}",
        q, cid, limit
    );
    let Some(j) = sc_get_json(client, &pl_url).await else {
        return vec![];
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    if let Some(arr) = j.get("collection").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(mut pl) = parse_album_summary(item) {
                pl.is_album = false;
                if seen.insert(pl.id.clone()) {
                    out.push(pl);
                }
            }
        }
    }
    out.truncate(limit);
    out
}

pub async fn get_artist_top_tracks(client: &Client, user_id: &str, limit: usize) -> Vec<Track> {
    let Some(cid) = get_client_id(client).await else {
        return vec![];
    };
    let top_url = format!(
        "https://api-v2.soundcloud.com/users/{}/toptracks?client_id={}&limit={}",
        user_id, cid, limit
    );
    if let Some(j) = sc_get_json(client, &top_url).await {
        if let Some(arr) = j.get("collection").and_then(|v| v.as_array()) {
            let parsed = parse_and_cache_tracks(arr, limit).await;
            if !parsed.is_empty() {
                return parsed;
            }
        }
    }
    let tr_url = format!(
        "https://api-v2.soundcloud.com/users/{}/tracks?client_id={}&limit={}",
        user_id,
        cid,
        limit.max(15)
    );
    if let Some(j) = sc_get_json(client, &tr_url).await {
        if let Some(arr) = j.get("collection").and_then(|v| v.as_array()) {
            let mut parsed = parse_and_cache_tracks(arr, limit.max(15)).await;
            parsed.sort_by(|a, b| b.playback_count.unwrap_or(0).cmp(&a.playback_count.unwrap_or(0)));
            parsed.truncate(limit);
            return parsed;
        }
    }
    vec![]
}

fn is_allowed_sc_next_href(url: &str) -> bool {
    url.starts_with("https://api-v2.soundcloud.com/")
        || url.starts_with("https://api.soundcloud.com/")
}

fn with_client_id(href: &str, cid: &str) -> String {
    if href.contains("client_id=") {
        href.to_string()
    } else {
        let sep = if href.contains('?') { '&' } else { '?' };
        format!("{}{}client_id={}", href, sep, cid)
    }
}

pub async fn fetch_artist_tracks_page(
    client: &Client,
    next_href: &str,
) -> (Vec<Track>, Option<String>) {
    if !is_allowed_sc_next_href(next_href) {
        return (vec![], None);
    }
    let Some(cid) = get_client_id(client).await else {
        return (vec![], None);
    };
    let page_url = with_client_id(next_href, &cid);
    let Some(j) = sc_get_json(client, &page_url).await else {
        return (vec![], None);
    };
    let tracks = j
        .get("collection")
        .and_then(|v| v.as_array())
        .map(|arr| arr.as_slice())
        .unwrap_or(&[]);
    let parsed = parse_and_cache_tracks(tracks, 30).await;
    let next = j
        .get("next_href")
        .and_then(|v| v.as_str())
        .filter(|u| is_allowed_sc_next_href(u))
        .map(|s| s.to_string());
    (parsed, next)
}

pub async fn fetch_artist_collections_page(
    client: &Client,
    next_href: &str,
    is_album: bool,
) -> (Vec<AlbumSummary>, Option<String>) {
    if !is_allowed_sc_next_href(next_href) {
        return (vec![], None);
    }
    let Some(cid) = get_client_id(client).await else {
        return (vec![], None);
    };
    let page_url = with_client_id(next_href, &cid);
    let Some(j) = sc_get_json(client, &page_url).await else {
        return (vec![], None);
    };
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    if let Some(arr) = j.get("collection").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(mut al) = parse_album_summary(item) {
                al.is_album = is_album;
                if seen.insert(al.id.clone()) {
                    items.push(al);
                }
            }
        }
    }
    let next = j
        .get("next_href")
        .and_then(|v| v.as_str())
        .filter(|u| is_allowed_sc_next_href(u))
        .map(|s| s.to_string());
    (items, next)
}

pub async fn get_artist_profile(client: &Client, user_id: &str) -> Result<ArtistProfile, String> {
    let cid = get_client_id(client)
        .await
        .ok_or_else(|| "SoundCloud client_id unavailable".to_string())?;

    let u_url = format!("https://api-v2.soundcloud.com/users/{}?client_id={}", user_id, cid);
    let top_url = format!(
        "https://api-v2.soundcloud.com/users/{}/toptracks?client_id={}&limit=10",
        user_id, cid
    );
    let tr_url = format!(
        "https://api-v2.soundcloud.com/users/{}/tracks?client_id={}&limit=10&linked_partitioning=1",
        user_id, cid
    );
    let alb_url = format!(
        "https://api-v2.soundcloud.com/users/{}/albums?client_id={}&limit=10&linked_partitioning=1",
        user_id, cid
    );
    let pl_url = format!(
        "https://api-v2.soundcloud.com/users/{}/playlists_without_albums?client_id={}&limit=10&linked_partitioning=1",
        user_id, cid
    );

    let (u_j, top_j, tr_j, alb_j, pl_j) = tokio::join!(
        sc_get_json(client, &u_url),
        sc_get_json(client, &top_url),
        sc_get_json(client, &tr_url),
        sc_get_json(client, &alb_url),
        sc_get_json(client, &pl_url),
    );

    let user_val = u_j.ok_or_else(|| "Не удалось загрузить профиль артиста".to_string())?;
    let artist = parse_artist_summary(&user_val)
        .ok_or_else(|| "Некорректный профиль артиста".to_string())?;
    let description = user_val
        .get("description")
        .and_then(|d| d.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string());

    let top_tracks = if let Some(arr) = top_j
        .as_ref()
        .and_then(|j| j.get("collection"))
        .and_then(|v| v.as_array())
    {
        parse_and_cache_tracks(arr, 10).await
    } else {
        vec![]
    };

    // Fetch only the first page (10 items) per section; more load on demand via «Ещё»
    let mut tracks: Vec<Track> = Vec::new();
    let mut seen_track_ids: HashSet<String> = HashSet::new();
    let mut tracks_next_href: Option<String> = None;

    if let Some(ref j) = tr_j {
        if let Some(arr) = j.get("collection").and_then(|v| v.as_array()) {
            for t in parse_and_cache_tracks(arr, 20).await {
                if seen_track_ids.insert(t.id.clone()) {
                    tracks.push(t);
                }
            }
        }
        tracks_next_href = j
            .get("next_href")
            .and_then(|v| v.as_str())
            .filter(|u| is_allowed_sc_next_href(u))
            .map(|s| s.to_string());
    }

    let mut albums = Vec::new();
    let mut seen_alb = HashSet::new();
    let mut albums_next_href: Option<String> = None;
    if let Some(ref j) = alb_j {
        if let Some(arr) = j.get("collection").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(mut al) = parse_album_summary(item) {
                    al.is_album = true;
                    if seen_alb.insert(al.id.clone()) {
                        albums.push(al);
                    }
                }
            }
        }
        albums_next_href = j
            .get("next_href")
            .and_then(|v| v.as_str())
            .filter(|u| is_allowed_sc_next_href(u))
            .map(|s| s.to_string());
    }

    let mut playlists = Vec::new();
    let mut seen_pl = HashSet::new();
    let mut playlists_next_href: Option<String> = None;
    if let Some(ref j) = pl_j {
        if let Some(arr) = j.get("collection").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(mut pl) = parse_album_summary(item) {
                    pl.is_album = false;
                    if seen_pl.insert(pl.id.clone()) {
                        playlists.push(pl);
                    }
                }
            }
        }
        playlists_next_href = j
            .get("next_href")
            .and_then(|v| v.as_str())
            .filter(|u| is_allowed_sc_next_href(u))
            .map(|s| s.to_string());
    }

    let final_top = if top_tracks.is_empty() {
        let mut sorted = tracks.clone();
        sorted.sort_by(|a, b| b.playback_count.unwrap_or(0).cmp(&a.playback_count.unwrap_or(0)));
        sorted.into_iter().take(10).collect()
    } else {
        top_tracks
    };

    Ok(ArtistProfile {
        artist,
        description,
        top_tracks: final_top,
        tracks,
        albums,
        playlists,
        tracks_next_href,
        albums_next_href,
        playlists_next_href,
    })
}

/// Resolves a SoundCloud user's public liked tracks by `@username`, `username`,
/// or `https://soundcloud.com/<username>[/likes]` (up to `max_tracks`).
pub async fn fetch_user_likes_by_handle(
    client: &Client,
    raw_input: &str,
    max_tracks: usize,
) -> Result<(String, Vec<Track>), String> {
    let cid = get_client_id(client)
        .await
        .ok_or_else(|| "SoundCloud client_id недоступен".to_string())?;

    let mut s = raw_input.trim().to_string();
    if s.is_empty() {
        return Err("Введи @username или ссылку на профиль SoundCloud".to_string());
    }
    if let Some(rest) = s
        .strip_prefix("https://soundcloud.com/")
        .or_else(|| s.strip_prefix("https://www.soundcloud.com/"))
        .or_else(|| s.strip_prefix("http://soundcloud.com/"))
        .or_else(|| s.strip_prefix("http://www.soundcloud.com/"))
    {
        s = rest.split('/').next().unwrap_or("").to_string();
    }
    let username = s
        .trim_start_matches('@')
        .split(&['?', '#', '/'][..])
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if username.is_empty()
        || !username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Некорректный username SoundCloud".to_string());
    }

    let profile_url = format!("https://soundcloud.com/{}", username);
    let resolve_url = format!(
        "https://api-v2.soundcloud.com/resolve?url={}&client_id={}",
        urlencoding::encode(&profile_url),
        cid
    );
    let user_val = sc_get_json(client, &resolve_url)
        .await
        .ok_or_else(|| format!("Профиль @{} не найден в SoundCloud", username))?;
    let user_id = user_val
        .get("id")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| format!("Не удалось определить ID для @{}", username))?;
    let display_name = user_val
        .get("username")
        .and_then(|v| v.as_str())
        .unwrap_or(&username)
        .to_string();

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut next_href = Some(format!(
        "https://api-v2.soundcloud.com/users/{}/track_likes?client_id={}&limit=50&linked_partitioning=1",
        user_id, cid
    ));

    for _page in 0..45 {
        let Some(href) = next_href.take() else {
            break;
        };
        if !is_allowed_sc_next_href(&href) {
            break;
        }
        let page_url = with_client_id(&href, &cid);
        let Some(json) = sc_get_json(client, &page_url).await else {
            break;
        };
        let Some(arr) = json.get("collection").and_then(|v| v.as_array()) else {
            break;
        };
        if arr.is_empty() {
            break;
        }
        let track_vals: Vec<Value> = arr
            .iter()
            .filter_map(|it| it.get("track").cloned())
            .collect();
        for t in parse_and_cache_tracks(&track_vals, 60).await {
            if seen.insert(t.id.clone()) {
                out.push(t);
                if out.len() >= max_tracks {
                    return Ok((format!("Лайки @{}", display_name), out));
                }
            }
        }
        next_href = json
            .get("next_href")
            .and_then(|v| v.as_str())
            .filter(|u| is_allowed_sc_next_href(u))
            .map(|s| s.to_string());
    }

    if out.is_empty() {
        return Err(format!(
            "У @{} не найдено публичных лайков (проверь приватность профиля)",
            display_name
        ));
    }
    Ok((format!("Лайки @{}", display_name), out))
}

/// Resolves a public SoundCloud playlist/album link (`https://soundcloud.com/<user>/sets/<slug>`).
pub async fn fetch_playlist_by_url(
    client: &Client,
    raw_url: &str,
) -> Result<(String, Vec<Track>), String> {
    let url = raw_url.trim();
    if !(url.starts_with("https://soundcloud.com/")
        || url.starts_with("https://www.soundcloud.com/")
        || url.starts_with("https://on.soundcloud.com/"))
    {
        return Err("Вставь ссылку вида https://soundcloud.com/.../sets/...".to_string());
    }
    let cid = get_client_id(client)
        .await
        .ok_or_else(|| "SoundCloud client_id недоступен".to_string())?;
    let resolve_url = format!(
        "https://api-v2.soundcloud.com/resolve?url={}&client_id={}",
        urlencoding::encode(url),
        cid
    );
    let json = sc_get_json(client, &resolve_url)
        .await
        .ok_or_else(|| "Не удалось открыть плейлист SoundCloud".to_string())?;
    let kind = json.get("kind").and_then(|k| k.as_str()).unwrap_or("");
    if kind != "playlist" {
        return Err("Эта ссылка ведёт не на плейлист/альбом SoundCloud".to_string());
    }
    let pid = json
        .get("id")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| "Некорректный ID плейлиста".to_string())?
        .to_string();
    let detail = get_album_detail(client, &pid).await?;
    Ok((detail.album.title, detail.tracks))
}

pub async fn get_album_detail(client: &Client, playlist_id: &str) -> Result<AlbumDetail, String> {
    let cid = get_client_id(client)
        .await
        .ok_or_else(|| "SoundCloud client_id unavailable".to_string())?;

    let url = format!(
        "https://api-v2.soundcloud.com/playlists/{}?client_id={}",
        playlist_id, cid
    );
    let json = sc_get_json(client, &url)
        .await
        .ok_or_else(|| "Не удалось загрузить альбом".to_string())?;
    let album = parse_album_summary(&json).ok_or_else(|| "Некорректный альбом".to_string())?;

    let raw_tracks = json
        .get("tracks")
        .and_then(|t| t.as_array())
        .cloned()
        .unwrap_or_default();

    let mut full_values: Vec<Value> = Vec::new();
    let mut missing_ids: Vec<String> = Vec::new();
    for item in &raw_tracks {
        if item.get("title").is_some() {
            full_values.push(item.clone());
        } else if let Some(id) = item.get("id").and_then(|x| x.as_u64()) {
            missing_ids.push(id.to_string());
        }
    }

    // Batch-hydrate stub tracks in chunks of 40
    for chunk in missing_ids.chunks(40) {
        let ids_str = chunk.join(",");
        let batch_url = format!(
            "https://api-v2.soundcloud.com/tracks?ids={}&client_id={}",
            ids_str, cid
        );
        if let Some(Value::Array(arr)) = sc_get_json(client, &batch_url).await {
            full_values.extend(arr);
        }
    }

    // Keep original album order
    let mut by_id: HashMap<String, Value> = HashMap::new();
    for v in full_values {
        if let Some(id) = v.get("id").and_then(|x| x.as_u64()) {
            by_id.insert(id.to_string(), v);
        }
    }
    let mut ordered_values = Vec::new();
    for item in &raw_tracks {
        if let Some(id) = item.get("id").and_then(|x| x.as_u64()) {
            if let Some(v) = by_id.remove(&id.to_string()) {
                ordered_values.push(v);
            }
        }
    }

    let mut tracks = parse_and_cache_tracks(&ordered_values, 100).await;
    for t in &mut tracks {
        if t.album.is_none() {
            t.album = Some(album.title.clone());
        }
        if t.cover_url.is_none() {
            t.cover_url = album.cover_url.clone();
        }
    }

    Ok(AlbumDetail { album, tracks })
}

pub async fn get_artist_wave(client: &Client, user_id: &str) -> Vec<Track> {
    let profile = match get_artist_profile(client, user_id).await {
        Ok(p) => p,
        Err(_) => return vec![],
    };
    let mut out = profile.top_tracks;
    if let Some(first) = out.first() {
        let rel = related(client, &first.active_source.id, 18).await;
        let mut seen: HashSet<String> = out.iter().map(|t| t.id.clone()).collect();
        for t in rel {
            if seen.insert(t.id.clone()) {
                out.push(t);
            }
        }
    }
    out
}

pub async fn related(client: &Client, track_id: &str, limit: usize) -> Vec<Track> {
    let Some(cid) = get_client_id(client).await else {
        return vec![];
    };
    let url = format!(
        "https://api-v2.soundcloud.com/tracks/{}/related?client_id={}&limit={}",
        track_id, cid, limit
    );
    let Some(json) = sc_get_json(client, &url).await else {
        return vec![];
    };
    let Some(arr) = json.get("collection").and_then(|v| v.as_array()) else {
        return vec![];
    };
    parse_and_cache_tracks(arr, limit).await
}

/// Resolves only unencrypted SoundCloud streams.
/// Returns Err("DRM_PROTECTED") when all available transcodings use encrypted HLS
/// (cbc-encrypted-hls / ctr-encrypted-hls) so we never feed encrypted noise into ffmpeg.
async fn resolve_from_transcodings(
    client: &Client,
    cid: &str,
    entries: &[(String, String, String)],
) -> Result<String, &'static str> {
    let playable: Vec<&(String, String, String)> = entries
        .iter()
        .filter(|(p, _, _)| !p.to_lowercase().contains("encrypted"))
        .collect();

    if playable.is_empty() {
        return Err("DRM_PROTECTED");
    }

    // Priority for pure-Rust native playback:
    // 1. Modern unencrypted HLS AAC (audio/mp4 — 160k crisp sound, decoded natively with zero ffmpeg via parallel init.mp4 + seg0!)
    // 2. Legacy progressive MP3 (fallback)
    // 3. Legacy HLS MP3 (last fallback only)
    let ordered = playable
        .iter()
        .filter(|(p, m, _)| p == "hls" && m.contains("mp4"))
        .chain(playable.iter().filter(|(p, _, _)| p == "progressive"))
        .chain(
            playable
                .iter()
                .filter(|(p, m, _)| !(p == "hls" && m.contains("mp4")) && p != "progressive"),
        );

    for (_, _, t_url) in ordered {
        let sep = if t_url.contains('?') { '&' } else { '?' };
        let stream_meta_url = format!("{}{}client_id={}", t_url, sep, cid);
        if let Some(sj) = sc_get_json(client, &stream_meta_url).await {
            if let Some(direct) = sj.get("url").and_then(|u| u.as_str()) {
                return Ok(direct.to_string());
            }
        }
    }
    Err("UNAVAILABLE")
}

fn mirror_version_tags(s: &str) -> HashSet<&'static str> {
    let sl = s.to_lowercase();
    let mut tags = HashSet::new();
    for (kw, tag) in [
        ("slowed", "slowed"),
        ("reverb", "reverb"),
        ("sped up", "spedup"),
        ("speed up", "spedup"),
        ("nightcore", "spedup"),
        ("remix", "remix"),
        ("mashup", "mashup"),
        ("bass", "bass"),
        ("flip", "remix"),
        ("cover", "cover"),
        ("live", "live"),
        ("acoustic", "acoustic"),
        ("instrumental", "instrumental"),
    ] {
        if sl.contains(kw) {
            tags.insert(tag);
        }
    }
    tags
}

fn mirror_tokens(s: &str) -> HashSet<String> {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .filter(|w| w.len() >= 2)
        .map(|w| w.to_string())
        .collect()
}

/// Legitimately searches SoundCloud for an unencrypted public upload of the same song
/// when the selected track is DRM-only (`encrypted-hls`). Never touches or decrypts DRM.
pub async fn find_unencrypted_mirror(client: &Client, target: &Track) -> Option<Track> {
    let clean_title = target
        .title
        .split(&['(', '[', '|'][..])
        .next()
        .unwrap_or(&target.title)
        .trim();
    let q = format!("{} {}", target.artist.trim(), clean_title);
    let results = search(client, &q, 20).await;
    if results.is_empty() {
        return None;
    }

    let t_title_toks = mirror_tokens(clean_title);
    let t_artist_toks = mirror_tokens(&target.artist);
    let t_tags = mirror_version_tags(&target.title);

    let mut best: Option<(f32, Track)> = None;

    for cand in results {
        if cand.id == target.id || cand.active_source.id == target.active_source.id {
            continue;
        }
        // Check cached transcodings (already populated by search()): skip DRM-only tracks
        let (has_unencrypted, has_progressive) = {
            let r = transcoding_cache().read().await;
            match r.get(&cand.active_source.id) {
                Some(entries) => {
                    let unenc = entries
                        .iter()
                        .any(|(p, _, _)| !p.to_lowercase().contains("encrypted"));
                    let prog = entries.iter().any(|(p, _, _)| p == "progressive");
                    (unenc, prog)
                }
                None => (false, false),
            }
        };
        if !has_unencrypted {
            continue;
        }

        // Reject slowed / sped up / reverb / mashup / bass-boost edits unless original has them
        let c_tags = mirror_version_tags(&cand.title);
        if c_tags != t_tags {
            continue;
        }

        // Require close duration when known
        let mut dur_score = 0.0f32;
        if target.duration_sec > 0 && cand.duration_sec > 0 {
            let diff = (cand.duration_sec as i64 - target.duration_sec as i64).abs() as f32;
            if diff > 18.0 {
                continue;
            }
            dur_score = (18.0 - diff) * 1.4;
        }

        // Match title + artist tokens across candidate's combined "artist title"
        let hay_toks = mirror_tokens(&format!("{} {}", cand.artist, cand.title));
        let title_hits = t_title_toks
            .iter()
            .filter(|tok| hay_toks.iter().any(|h| h == *tok))
            .count();
        if !t_title_toks.is_empty() && title_hits == 0 {
            continue;
        }
        let artist_hits = t_artist_toks
            .iter()
            .filter(|tok| hay_toks.iter().any(|h| h == *tok))
            .count();
        if !t_artist_toks.is_empty() && artist_hits == 0 && title_hits < t_title_toks.len() {
            continue;
        }

        let title_ratio = if t_title_toks.is_empty() {
            0.0
        } else {
            title_hits as f32 / t_title_toks.len() as f32
        };
        let artist_ratio = if t_artist_toks.is_empty() {
            0.0
        } else {
            artist_hits as f32 / t_artist_toks.len() as f32
        };
        if title_ratio < 0.65 {
            continue;
        }

        let mut score = title_ratio * 50.0 + artist_ratio * 35.0 + dur_score;
        if has_progressive {
            score += 8.0;
        }
        if let Some(pc) = cand.playback_count {
            if pc > 0 {
                score += (pc as f32).log10().min(5.0) * 1.2;
            }
        }

        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            best = Some((score, cand));
        }
    }

    best.filter(|(s, _)| *s >= 55.0).map(|(_, t)| t)
}

/// Returns multiple unencrypted SoundCloud candidates for a DRM-protected track,
/// ranked by title/artist/duration match and popularity so the user can swap away from covers/MIDI.
pub async fn search_mirror_candidates(client: &Client, target: &Track, limit: usize) -> Vec<Track> {
    let clean_title = target
        .title
        .split(&['(', '[', '|'][..])
        .next()
        .unwrap_or(&target.title)
        .trim();
    let q = format!("{} {}", target.artist.trim(), clean_title);
    let results = search(client, &q, 30).await;
    if results.is_empty() {
        return Vec::new();
    }

    let t_title_toks = mirror_tokens(clean_title);
    let t_artist_toks = mirror_tokens(&target.artist);
    let mut ranked: Vec<(f32, Track)> = Vec::new();

    for cand in results {
        if cand.id == target.id || cand.active_source.id == target.active_source.id {
            continue;
        }
        let (has_unencrypted, has_progressive) = {
            let r = transcoding_cache().read().await;
            match r.get(&cand.active_source.id) {
                Some(entries) => {
                    let unenc = entries
                        .iter()
                        .any(|(p, _, _)| !p.to_lowercase().contains("encrypted"));
                    let prog = entries.iter().any(|(p, _, _)| p == "progressive");
                    (unenc, prog)
                }
                None => (false, false),
            }
        };
        if !has_unencrypted {
            continue;
        }

        let hay_toks = mirror_tokens(&format!("{} {}", cand.artist, cand.title));
        let title_hits = t_title_toks
            .iter()
            .filter(|tok| hay_toks.iter().any(|h| h == *tok))
            .count();
        if !t_title_toks.is_empty() && title_hits == 0 {
            continue;
        }
        let artist_hits = t_artist_toks
            .iter()
            .filter(|tok| hay_toks.iter().any(|h| h == *tok))
            .count();
        let title_ratio = if t_title_toks.is_empty() {
            0.0
        } else {
            title_hits as f32 / t_title_toks.len() as f32
        };
        let artist_ratio = if t_artist_toks.is_empty() {
            0.0
        } else {
            artist_hits as f32 / t_artist_toks.len() as f32
        };
        if title_ratio < 0.4 {
            continue;
        }

        let mut dur_score = 0.0f32;
        if target.duration_sec > 0 && cand.duration_sec > 0 {
            let diff = (cand.duration_sec as i64 - target.duration_sec as i64).abs() as f32;
            if diff <= 30.0 {
                dur_score = (30.0 - diff) * 0.9;
            } else {
                dur_score = -15.0;
            }
        }

        let low = cand.title.to_lowercase();
        let mut penalty = 0.0f32;
        for bad in ["midi", "karaoke", "8-bit", "8bit", "piano cover", "music box", "ringtone"] {
            if low.contains(bad) && !target.title.to_lowercase().contains(bad) {
                penalty += 25.0;
            }
        }

        let mut score = title_ratio * 50.0 + artist_ratio * 30.0 + dur_score - penalty;
        if has_progressive {
            score += 6.0;
        }
        if let Some(pc) = cand.playback_count {
            if pc > 0 {
                score += (pc as f32).log10().min(6.0) * 2.2;
            }
        }
        ranked.push((score, cand));
    }

    ranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    ranked.into_iter().take(limit).map(|(_, t)| t).collect()
}

pub async fn resolve_stream_url(
    client: &Client,
    track_id: &str,
    permalink_url: &str,
) -> Result<String, String> {
    if let Some(cid) = get_client_id(client).await {
        // Fast path: 1 HTTP call using cached transcodings from search/profile/album!
        let cached_entries = { transcoding_cache().read().await.get(track_id).cloned() };
        if let Some(entries) = cached_entries {
            match resolve_from_transcodings(client, &cid, &entries).await {
                Ok(direct) => return Ok(direct),
                Err("DRM_PROTECTED") => {
                    return Err("DRM: этот трек защищён SoundCloud (выбери перезалив)".to_string());
                }
                Err(_) => {}
            }
        }

        // Standard path: fetch track metadata -> cache transcodings -> resolve
        let meta_url = format!(
            "https://api-v2.soundcloud.com/tracks/{}?client_id={}",
            track_id, cid
        );
        if let Some(json) = sc_get_json(client, &meta_url).await {
            store_transcodings(track_id, &json).await;
            let entries = { transcoding_cache().read().await.get(track_id).cloned() };
            if let Some(e) = entries {
                match resolve_from_transcodings(client, &cid, &e).await {
                    Ok(direct) => return Ok(direct),
                    Err("DRM_PROTECTED") => {
                        return Err("DRM: этот трек защищён SoundCloud (выбери перезалив)".to_string());
                    }
                    Err(_) => {}
                }
            }
        }
    }

    // Last-resort fallback: yt-dlp (only for verified soundcloud.com HTTPS URLs, `--` stops flag injection)
    if !permalink_url.starts_with("https://soundcloud.com/") && !permalink_url.starts_with("https://www.soundcloud.com/") {
        return Err("Invalid SoundCloud URL".to_string());
    }
    let ytdlp = yt_dlp_path();
    let mut cmd = Command::new(ytdlp);
    cmd.args([
        "-f",
        "bestaudio[protocol=https]/bestaudio[ext=mp3]/bestaudio",
        "-g",
        "--no-playlist",
        "--no-warnings",
        "--",
        permalink_url,
    ]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);

    let output = cmd
        .output()
        .await
        .map_err(|e| format!("Failed to run yt-dlp: {}", e))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .map(|l| l.trim())
        .find(|l| l.starts_with("http"))
        .map(|s| s.to_string())
        .ok_or_else(|| "No SoundCloud stream URL found".to_string())
}

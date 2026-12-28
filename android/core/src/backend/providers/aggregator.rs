use crate::models::{
    ArtistSummary, HomeCollection, HomeFeed, Platform, RichSearchResponse, Track, TrackSource,
};
use crate::providers::soundcloud;
use crate::AppState;
use futures_util::future::join_all;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Lightweight in-memory Rotor session state:
/// tracks which song/seed IDs were already served in the current wave session
/// so "Моя волна" never loops back into the same songs or tight SoundCloud clusters.
struct WaveSession {
    served_ids: HashSet<String>,
    recent_seeds: Vec<String>,
    recent_artists: Vec<String>,
    counter: usize,
}

impl WaveSession {
    fn new() -> Self {
        Self {
            served_ids: HashSet::new(),
            recent_seeds: Vec::new(),
            recent_artists: Vec::new(),
            counter: 0,
        }
    }

    fn bump_rand(&mut self) -> usize {
        self.counter = self.counter.wrapping_add(1);
        let t = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| (d.subsec_nanos() as usize) ^ (d.as_secs() as usize).wrapping_mul(2654435761))
            .unwrap_or(0);
        t.wrapping_add(self.counter.wrapping_mul(1103515245))
    }

    fn record_seed(&mut self, id: String) {
        self.recent_seeds.retain(|x| x != &id);
        self.recent_seeds.push(id);
        if self.recent_seeds.len() > 15 {
            self.recent_seeds.remove(0);
        }
    }

    fn mark_served(&mut self, tracks: &[Track]) {
        for t in tracks {
            self.served_ids.insert(t.id.clone());
        }
        // Keep session set bounded
        if self.served_ids.len() > 400 {
            self.served_ids.clear();
        }
        for t in tracks.iter().take(16) {
            self.recent_artists.push(normalized_artist_core(&t.artist));
        }
        if self.recent_artists.len() > 60 {
            let drain = self.recent_artists.len() - 60;
            self.recent_artists.drain(0..drain);
        }
    }
}

static WAVE_SESSION: OnceLock<Mutex<WaveSession>> = OnceLock::new();

fn session() -> &'static Mutex<WaveSession> {
    WAVE_SESSION.get_or_init(|| Mutex::new(WaveSession::new()))
}

pub fn reset_wave_session() {
    if let Ok(mut s) = session().lock() {
        s.served_ids.clear();
        s.recent_artists.clear();
        s.recent_seeds.clear();
    }
}

fn normalized_title_core(title: &str) -> String {
    let mut s = title.to_lowercase();
    if let Some((_, right)) = s.split_once(" - ") {
        s = right.to_string();
    } else if let Some((_, right)) = s.split_once(" — ") {
        s = right.to_string();
    }
    if let Some((left, _)) = s.split_once('(') {
        s = left.to_string();
    }
    if let Some((left, _)) = s.split_once('[') {
        s = left.to_string();
    }
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
}

/// Normalizes an artist name so fan/archive/reupload accounts (e.g. "тёмный принц архив",
/// "dark prince (type)") group under the same artist key during wave diversity checks.
fn normalized_artist_core(artist: &str) -> String {
    let mut s = artist.trim().to_lowercase();
    for sep in ['(', '[', '|', '/'] {
        if let Some((left, _)) = s.split_once(sep) {
            if left.trim().len() >= 2 {
                s = left.trim().to_string();
            }
        }
    }
    for tail in [
        " archive", " архив", " reupload", " fan", " фан", " official",
        " music", " beats", " soundcloud", " unreleased", " сливы", " треки",
    ] {
        if let Some(stripped) = s.strip_suffix(tail) {
            if stripped.trim().len() >= 2 {
                s = stripped.trim().to_string();
            }
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_real_genre(g: &str) -> bool {
    let gl = g.to_lowercase();
    const KNOWN: &[&str] = &[
        "rap", "hip-hop", "hip hop", "trap", "plugg", "rage", "drill", "cloud",
        "phonk", "rock", "indie", "pop", "electronic", "r&b", "rnb", "soul",
        "alt", "ambient", "punk", "metal", "lo-fi", "lofi", "house", "techno",
        "hyperpop", "sigilkore", "hoodtrap", "new jazz", "underground", "glitch",
        "breakcore", "drum", "dnb", "dubstep", "funk", "jazz", "wave", "synth",
        "рэп", "хип-хоп", "трэп", "плагг", "рок", "поп", "инди", "фонк", "андерграунд",
    ];
    KNOWN.iter().any(|kw| gl.contains(kw))
}

fn has_foreign_script(s: &str) -> bool {
    s.chars().any(|c| {
        let o = c as u32;
        (0x0600..=0x06FF).contains(&o) // Arabic
            || (0x0750..=0x077F).contains(&o) // Arabic Supplement
            || (0x08A0..=0x08FF).contains(&o) // Arabic Extended-A
            || (0xFB50..=0xFDFF).contains(&o) // Arabic Presentation Forms-A
            || (0xFE70..=0xFEFF).contains(&o) // Arabic Presentation Forms-B
            || (0x0590..=0x05FF).contains(&o) // Hebrew
            || (0x0900..=0x0DFF).contains(&o) // Indic scripts
            || (0x0E00..=0x0E7F).contains(&o) // Thai
            || (0x3040..=0x9FFF).contains(&o) // CJK / Japanese
            || (0xAC00..=0xD7AF).contains(&o) // Korean Hangul
    })
}

fn is_low_quality_spam(t: &Track) -> bool {
    let tl = t.title.to_lowercase();
    if t.duration_sec > 540 || (t.duration_sec > 0 && t.duration_sec < 45) {
        return true;
    }
    tl.contains("type beat")
        || tl.contains("[free]")
        || tl.contains("(free)")
        || tl.contains("free beat")
        || tl.contains("full album")
        || tl.contains("mixtape 20")
        || tl.contains(".mp3")
        || tl.contains("(256k)")
        || tl.contains("(320k)")
        || tl.contains("(128k)")
}

/// Filters out dead/obscure uploads AND suspected AI upload farms:
/// - Known artists (already in user's likes) are always trusted.
/// - Older than 7 days (or missing release date): require >= 500 plays.
/// - Fresh (<= 7 days): require >= 100 plays AND (if known) >= 50 followers.
/// - Upload-farm heuristic: huge track_count with tiny followers_count.
async fn is_suspicious_or_low_audience(
    t: &Track,
    today: chrono::NaiveDate,
    known_artists: &HashSet<String>,
) -> bool {
    let art_l = t.artist.to_lowercase();
    if known_artists.contains(&art_l) {
        return false;
    }

    let plays = t.playback_count.unwrap_or(0);
    let (followers, track_count) = if let Some(ref aid) = t.artist_id {
        soundcloud::get_cached_user_stats(aid)
            .await
            .unwrap_or((None, None))
    } else {
        (None, None)
    };

    // AI upload-farm heuristic (mass-uploading with tiny audience)
    if let (Some(tc), Some(fc)) = (track_count, followers) {
        if (tc >= 40 && fc < 80) || (tc >= 25 && fc < 25) {
            return true;
        }
    }

    let is_fresh = match t.created_at {
        Some(ref date_str) => {
            let prefix: String = date_str.chars().take(10).collect();
            chrono::NaiveDate::parse_from_str(&prefix, "%Y-%m-%d")
                .map(|d| (today - d).num_days() <= 7)
                .unwrap_or(false)
        }
        None => false,
    };

    if !is_fresh {
        // Released more than a week ago (or unknown date): require >= 1500 plays in Wave/discovery
        return plays < 1500;
    }

    // Fresh upload (<= 7 days) from an unknown artist: require live audience
    if plays < 300 {
        return true;
    }
    if let Some(fc) = followers {
        if fc < 50 {
            return true;
        }
    }
    false
}

pub async fn search_rich(state: &AppState, query: &str) -> RichSearchResponse {
    let q = query.trim();
    if q.is_empty() {
        return RichSearchResponse {
            top_artist: None,
            top_artist_tracks: vec![],
            top_track: None,
            artists: vec![],
            albums: vec![],
            tracks: vec![],
        };
    }

    let client = &state.http;
    let (tracks, artists, albums) = tokio::join!(
        soundcloud::search(client, q, 30),
        soundcloud::search_users(client, q, 10),
        soundcloud::search_albums(client, q, 10),
    );

    let top_artist = pick_top_artist(&artists, &tracks, q);

    let top_artist_tracks = if let Some(ref artist) = top_artist {
        soundcloud::get_artist_top_tracks(client, &artist.id, 5).await
    } else {
        vec![]
    };

    let top_track = if top_artist.is_some() && !top_artist_tracks.is_empty() {
        top_artist_tracks.first().cloned()
    } else {
        pick_top_track(&tracks, q)
    };

    RichSearchResponse {
        top_artist,
        top_artist_tracks,
        top_track,
        artists,
        albums,
        tracks,
    }
}

fn norm_tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .map(|w| w.to_string())
        .collect()
}

fn norm_compact(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// Ranks matching artists using both query relevance AND real-artist signals
/// (followers, verified badge, track count, ownership of top search tracks)
/// so a 12-follower squatter account named "sewerslvt" never beats "Sewerslvt / Cynthoni" (92K).
/// Also keeps "Artist Track" queries (e.g. "WormGanger G19") returning None so the matching track wins.
fn pick_top_artist(artists: &[ArtistSummary], tracks: &[Track], q: &str) -> Option<ArtistSummary> {
    let q_comp = norm_compact(q);
    let q_toks = norm_tokens(q);
    if q_comp.is_empty() || artists.is_empty() {
        return None;
    }

    let top_track_artists: HashSet<String> = tracks
        .iter()
        .take(5)
        .map(|t| norm_compact(&t.artist))
        .collect();
    let top_track_artist_ids: HashSet<&str> = tracks
        .iter()
        .take(5)
        .filter_map(|t| t.artist_id.as_deref())
        .collect();

    let mut best: Option<(f32, &ArtistSummary)> = None;

    for a in artists {
        let a_comp = norm_compact(&a.name);
        let a_toks = norm_tokens(&a.name);
        if a_comp.is_empty() {
            continue;
        }

        let base_score: f32 = if a_comp == q_comp {
            100.0
        } else if q_toks.len() == 1 {
            let qt = &q_toks[0];
            if a_comp.starts_with(qt) || a_toks.iter().any(|t| t == qt) {
                88.0
            } else {
                continue;
            }
        } else {
            // Multi-token query: require >=80% token match to avoid matching "g19" for "WormGanger G19"
            if a_toks.is_empty() {
                continue;
            }
            let hits = q_toks
                .iter()
                .filter(|qt| {
                    a_toks
                        .iter()
                        .any(|at| at == *qt || (qt.len() >= 3 && at.starts_with(qt.as_str())))
                })
                .count();
            if hits == q_toks.len() {
                92.0
            } else if hits as f32 / q_toks.len() as f32 >= 0.8 {
                78.0
            } else {
                continue;
            }
        };

        // Popularity & authenticity signals
        let pop_bonus = ((a.followers_count + 1) as f32).log10() * 18.0;
        let verified_bonus = if a.verified { 20.0 } else { 0.0 };
        let tracks_bonus = if a.track_count > 0 { 12.0 } else { -30.0 };
        let owns_top_track = top_track_artist_ids.contains(a.id.as_str())
            || top_track_artists.contains(&a_comp);
        let track_owner_bonus = if owns_top_track { 22.0 } else { 0.0 };

        let total = base_score + pop_bonus + verified_bonus + tracks_bonus + track_owner_bonus;
        if best.as_ref().map(|(s, _)| total > *s).unwrap_or(true) {
            best = Some((total, a));
        }
    }

    let (_, winner) = best?;

    // For multi-word queries where a track title matches the exact full query, prefer the track card
    if q_toks.len() > 1 {
        let has_exact_track_title = tracks
            .iter()
            .take(5)
            .any(|t| norm_compact(&t.title) == q_comp);
        if has_exact_track_title && norm_compact(&winner.name) != q_comp {
            return None;
        }
    }

    Some(winner.clone())
}

fn pick_top_track(tracks: &[Track], q: &str) -> Option<Track> {
    let q_toks = norm_tokens(q);
    if tracks.is_empty() {
        return None;
    }
    if q_toks.is_empty() {
        return tracks.first().cloned();
    }
    tracks
        .iter()
        .take(15)
        .enumerate()
        .max_by(|(idx_a, a), (idx_b, b)| {
            let score = |t: &Track, idx: usize| -> f32 {
                let hay = format!("{} {}", t.artist, t.title);
                let h_toks = norm_tokens(&hay);
                let t_toks = norm_tokens(&t.title);
                let hits = q_toks.iter().filter(|qt| h_toks.iter().any(|ht| ht.contains(qt.as_str()))).count() as f32;
                let title_hits = q_toks.iter().filter(|qt| t_toks.iter().any(|tt| tt.contains(qt.as_str()))).count() as f32;
                let coverage = hits / q_toks.len() as f32;
                let play_bonus = t.playback_count.map(|p| (p.max(1) as f32).log10() * 0.4).unwrap_or(0.0);
                coverage * 10.0 + title_hits * 2.0 + play_bonus - (idx as f32) * 0.15
            };
            score(a, *idx_a)
                .partial_cmp(&score(b, *idx_b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(_, t)| t.clone())
}

pub async fn search_all(
    state: &AppState,
    query: &str,
    _platform_filter: Option<&str>,
) -> Vec<Track> {
    search_rich(state, query).await.tracks
}

pub async fn find_track_sources(
    state: &AppState,
    artist: &str,
    title: &str,
) -> Vec<TrackSource> {
    let q = format!("{} {}", artist, title);
    soundcloud::search(&state.http, &q, 5)
        .await
        .into_iter()
        .map(|t| t.active_source)
        .collect()
}

fn build_home_feed_snapshot(
    likes: &[Track],
    history: &[Track],
    popular_ru: &[Track],
    us_fresh: &[Track],
    ym_chart: &[Track],
    ym_new_rap: &[Track],
    ym_loud_rap: &[Track],
    ym_discover_rap: &[Track],
    sc_buzzing: &[Track],
    sc_lookout: &[Track],
) -> HomeFeed {
    let first_cover = |tracks: &[Track]| -> Option<String> {
        tracks
            .iter()
            .filter_map(|t| t.cover_url.as_ref())
            .find(|u| !u.is_empty() && !u.contains("default_avatar"))
            .cloned()
            .or_else(|| tracks.iter().find_map(|t| t.cover_url.clone()))
    };

    let daily_tracks = if !likes.is_empty() {
        let mut t = likes.to_vec();
        t.extend(popular_ru.iter().take(6).cloned());
        t
    } else {
        popular_ru.iter().take(12).cloned().collect::<Vec<_>>()
    };

    let repeat_tracks = if !history.is_empty() {
        history.to_vec()
    } else {
        popular_ru.iter().skip(6).take(12).cloned().collect::<Vec<_>>()
    };

    let mut collections = Vec::new();
    if !daily_tracks.is_empty() {
        collections.push(HomeCollection {
            id: "daily".to_string(),
            title: "Плейлист дня".to_string(),
            subtitle: "Твои лайки и хиты".to_string(),
            cover_url: first_cover(&daily_tracks),
            tracks: daily_tracks,
        });
    }
    if !repeat_tracks.is_empty() {
        collections.push(HomeCollection {
            id: "repeat".to_string(),
            title: "На повторе".to_string(),
            subtitle: "Недавно прослушанное".to_string(),
            cover_url: first_cover(&repeat_tracks),
            tracks: repeat_tracks,
        });
    }
    if !popular_ru.is_empty() {
        collections.push(HomeCollection {
            id: "popular_ru".to_string(),
            title: "Популярные треки".to_string(),
            subtitle: "Хиты и новинки RU сцены".to_string(),
            cover_url: first_cover(popular_ru),
            tracks: popular_ru.to_vec(),
        });
    }
    if !us_fresh.is_empty() {
        collections.push(HomeCollection {
            id: "us_fresh".to_string(),
            title: "Новинки США".to_string(),
            subtitle: "slayr, osamason, lazerdim700 и др.".to_string(),
            cover_url: first_cover(us_fresh),
            tracks: us_fresh.to_vec(),
        });
    }
    if !sc_buzzing.is_empty() {
        collections.push(HomeCollection {
            id: "sc_buzzing_rap".to_string(),
            title: "Buzzing Hip Hop & Rap".to_string(),
            subtitle: "SoundCloud · андерграунд".to_string(),
            cover_url: first_cover(sc_buzzing),
            tracks: sc_buzzing.to_vec(),
        });
    }
    if !sc_lookout.is_empty() {
        collections.push(HomeCollection {
            id: "sc_lookout_rap".to_string(),
            title: "Tomorrow's Rap Hits".to_string(),
            subtitle: "SoundCloud · The Lookout".to_string(),
            cover_url: first_cover(sc_lookout),
            tracks: sc_lookout.to_vec(),
        });
    }
    if !ym_chart.is_empty() {
        collections.push(HomeCollection {
            id: "ym_chart_ru".to_string(),
            title: "Чарт Яндекс Музыки".to_string(),
            subtitle: "Топ России · до 2 от артиста".to_string(),
            cover_url: first_cover(ym_chart),
            tracks: ym_chart.to_vec(),
        });
    }
    if !ym_new_rap.is_empty() {
        collections.push(HomeCollection {
            id: "ym_new_ru_rap".to_string(),
            title: "Новые хиты русского рэпа".to_string(),
            subtitle: "Яндекс Музыка".to_string(),
            cover_url: first_cover(ym_new_rap),
            tracks: ym_new_rap.to_vec(),
        });
    }
    if !ym_loud_rap.is_empty() {
        collections.push(HomeCollection {
            id: "ym_loud_rap".to_string(),
            title: "Громкие новинки: рэп".to_string(),
            subtitle: "Свежие релизы недели".to_string(),
            cover_url: first_cover(ym_loud_rap),
            tracks: ym_loud_rap.to_vec(),
        });
    }
    if !ym_discover_rap.is_empty() {
        collections.push(HomeCollection {
            id: "ym_discover_rap".to_string(),
            title: "Русский рэп: открытия".to_string(),
            subtitle: "Новые имена с Яндекса".to_string(),
            cover_url: first_cover(ym_discover_rap),
            tracks: ym_discover_rap.to_vec(),
        });
    }

    let mut recent_and_liked = Vec::new();
    let mut seen = HashSet::new();
    for t in likes
        .iter()
        .cloned()
        .chain(history.iter().cloned())
        .chain(popular_ru.iter().take(6).cloned())
        .chain(us_fresh.iter().take(4).cloned())
    {
        if seen.insert(t.id.clone()) {
            recent_and_liked.push(t);
        }
        if recent_and_liked.len() >= 10 {
            break;
        }
    }

    HomeFeed {
        collections,
        recent_and_liked,
        wave_seed_tracks: vec![],
    }
}

pub fn has_remote_tracks(feed: &HomeFeed) -> bool {
    feed.collections.iter().any(|c| {
        !c.tracks.is_empty()
            && (c.id == "popular_ru"
                || c.id == "us_fresh"
                || c.id.starts_with("sc_")
                || c.id.starts_with("ym_"))
    })
}

/// Progressive 2-wave Home loader tuned for Android mobile networks:
/// - Resolves SoundCloud `client_id` once (singleflight) before fanning out
/// - Wave 1 (fast SoundCloud core, 25s cap): emits immediately via `on_update`
/// - Wave 2 (Yandex Music playlists resolved to SC, 30s cap): appends & emits updated feed
pub async fn get_home_feed_progressive(
    state: &AppState,
    mut on_update: impl FnMut(HomeFeed),
) -> HomeFeed {
    let client = &state.http;
    let likes = state.db.get_likes().unwrap_or_default();
    let history = state.db.get_history(20).unwrap_or_default();
    let blocked_artists = state.db.get_blocked_artist_keys();

    let filter_blocked = |list: Vec<Track>| -> Vec<Track> {
        list.into_iter()
            .filter(|t| !blocked_artists.contains(&t.artist.trim().to_lowercase()))
            .collect()
    };

    async fn with_to<F: std::future::Future<Output = Vec<Track>>>(
        label: &'static str,
        secs: u64,
        fut: F,
    ) -> Vec<Track> {
        match tokio::time::timeout(std::time::Duration::from_secs(secs), fut).await {
            Ok(v) => {
                log::info!("home_feed source {}: {} tracks", label, v.len());
                v
            }
            Err(_) => {
                log::warn!("home_feed source {}: timeout after {}s", label, secs);
                vec![]
            }
        }
    }

    // Ensure SoundCloud client_id is ready ONCE before firing parallel scrapers
    if let Some(cid) = soundcloud::get_client_id(client).await {
        state.db.set_kv("sc_client_id", &cid);
    } else {
        log::warn!("home_feed: soundcloud client_id unavailable");
    }

    // Wave 1: SoundCloud core (fast, direct playlists + rotating scenes)
    let (popular_ru, us_fresh, sc_buzzing, sc_lookout) = tokio::join!(
        with_to("popular_ru", 25, soundcloud::fetch_popular_ru_scene(client, 20)),
        with_to("us_fresh", 25, soundcloud::fetch_us_scene_fresh(client, 20)),
        with_to("sc_buzzing", 20, soundcloud::fetch_sc_playlist_tracks(client, "1780168467", 18)),
        with_to("sc_lookout", 20, soundcloud::fetch_sc_playlist_tracks(client, "728644707", 18)),
    );
    let popular_ru = filter_blocked(popular_ru);
    let us_fresh = filter_blocked(us_fresh);
    let sc_buzzing = filter_blocked(sc_buzzing);
    let sc_lookout = filter_blocked(sc_lookout);

    let wave1 = build_home_feed_snapshot(
        &likes,
        &history,
        &popular_ru,
        &us_fresh,
        &[],
        &[],
        &[],
        &[],
        &sc_buzzing,
        &sc_lookout,
    );
    log::info!(
        "home_feed wave1 done: {} collections (remote={})",
        wave1.collections.len(),
        has_remote_tracks(&wave1)
    );
    if has_remote_tracks(&wave1) {
        on_update(wave1.clone());
    }

    // Wave 2: Yandex Music charts & curated rap playlists resolved to SoundCloud
    let (ym_chart, ym_new_rap, ym_loud_rap, ym_discover_rap) = tokio::join!(
        with_to("ym_chart", 30, soundcloud::fetch_yandex_chart_ru(client, 18, 2)),
        with_to(
            "ym_new_rap",
            30,
            soundcloud::fetch_yandex_playlist(client, "music-blog", 2135, 16, 2, false)
        ),
        with_to(
            "ym_loud_rap",
            30,
            soundcloud::fetch_yandex_playlist(client, "music-blog", 2441, 16, 2, false)
        ),
        with_to(
            "ym_discover_rap",
            30,
            soundcloud::fetch_yandex_playlist(client, "music-blog", 2071, 14, 2, true)
        ),
    );
    let ym_chart = filter_blocked(ym_chart);
    let ym_new_rap = filter_blocked(ym_new_rap);
    let ym_loud_rap = filter_blocked(ym_loud_rap);
    let ym_discover_rap = filter_blocked(ym_discover_rap);

    let full = build_home_feed_snapshot(
        &likes,
        &history,
        &popular_ru,
        &us_fresh,
        &ym_chart,
        &ym_new_rap,
        &ym_loud_rap,
        &ym_discover_rap,
        &sc_buzzing,
        &sc_lookout,
    );
    log::info!(
        "home_feed wave2 done: {} collections (remote={})",
        full.collections.len(),
        has_remote_tracks(&full)
    );
    full
}

pub async fn get_home_feed(state: &AppState) -> HomeFeed {
    get_home_feed_progressive(state, |_| {}).await
}

/// Yandex Music Rotor-inspired Wave Engine:
/// 1. Multi-seed candidate generation (up to 3 diverse seeds from last 25 likes + live session seed)
/// 2. Hard exclusion of: ALL liked tracks, current-session already-served tracks,
///    recent history (cooldown), and recently skipped tracks
/// 3. Feedback-weighted scoring (likes + completes boost artist/genre; quick skips penalize)
/// 4. Strict artist-diversity re-ranking (no repeating the same artist within 5 tracks!)
/// 5. Normalized title deduplication (no duplicate uploads of the same song)
pub async fn get_my_wave(
    state: &AppState,
    seed_track: Option<Track>,
    _mood: Option<&str>,
) -> Result<Vec<Track>, String> {
    let client = &state.http;
    let likes = state.db.get_likes().unwrap_or_default();
    if likes.is_empty() && seed_track.is_none() {
        return Err("Лайкни хотя бы один трек, чтобы открыть Мою волну".to_string());
    }

    let liked_ids: HashSet<String> = likes.iter().map(|t| t.id.clone()).collect();
    let liked_title_cores: HashSet<String> = likes
        .iter()
        .map(|t| normalized_title_core(&t.title))
        .filter(|s| s.len() >= 3)
        .collect();
    let recent_history_tracks = state.db.get_history(180).unwrap_or_default();
    let recent_history_ids: HashSet<String> = recent_history_tracks
        .iter()
        .map(|t| t.id.clone())
        .collect();
    let recent_history_title_cores: HashSet<String> = recent_history_tracks
        .iter()
        .take(90)
        .map(|t| normalized_title_core(&t.title))
        .filter(|s| s.len() >= 3)
        .collect();
    let db_served_ids = state.db.get_recently_served_wave_ids(7 * 86_400, 400);
    let track_stats_map = state.db.get_track_stats_map();
    let artist_engagement = state.db.get_artist_engagement_scores();

    // Load explicit & implicit feedback signals (likes, completions, quick skips)
    let feedback = state.db.get_recent_wave_feedback(300);
    let mut artist_score: HashMap<String, f32> = HashMap::new();
    let mut genre_score: HashMap<String, f32> = HashMap::new();
    let mut heard_over_5s_ids: HashSet<String> = HashSet::new();
    let mut completed_track_ids: HashSet<String> = HashSet::new();
    let liked_artist_cores: HashSet<String> = likes
        .iter()
        .map(|t| normalized_artist_core(&t.artist))
        .filter(|s| !s.is_empty())
        .collect();

    // Integrate offline `track_stats` softly:
    // - Never ban tracks or artists just because a track wasn't finished to 100%!
    // - Tracks listened >= 5s are treated as already heard (cooldown, not artist penalty).
    // - Tracks switched in < 5s stay completely eligible (restores old quickly-skipped tracks!).
    for (art_key, eng) in artist_engagement {
        let core = normalized_artist_core(&art_key);
        *artist_score.entry(core).or_insert(0.0) += eng;
    }
    for (tid, (_plays, completes, _skips, total_sec, avg_comp)) in &track_stats_map {
        if *completes > 0 || *avg_comp >= 0.72 {
            completed_track_ids.insert(tid.clone());
        }
        if *total_sec >= 5.0 && !liked_ids.contains(tid) {
            heard_over_5s_ids.insert(tid.clone());
        }
    }

    // Small single genre nudge from likes (do NOT aggressively boost liked artist itself —
    // otherwise liking one artist floods every 2nd track with that same artist!)
    for l in likes.iter().take(25) {
        if let Some(ref g) = l.genre {
            if is_real_genre(g) {
                *genre_score.entry(g.to_lowercase()).or_insert(0.0) += 0.8;
            }
        }
    }
    for (tid, art, gen, act, age_secs) in feedback {
        let decay = if age_secs < 3600 {
            1.0
        } else if age_secs < 86_400 {
            0.7
        } else {
            0.35
        };
        let art_core = normalized_artist_core(&art);
        match act.as_str() {
            "like" => {
                // Keep like boost gentle so discovery brings related NEW artists instead of cloning one artist
                *artist_score.entry(art_core).or_insert(0.0) += 0.6 * decay;
                if let Some(g) = gen {
                    if is_real_genre(&g) {
                        *genre_score.entry(g).or_insert(0.0) += 1.0 * decay;
                    }
                }
            }
            "complete" => {
                completed_track_ids.insert(tid);
                *artist_score.entry(art_core).or_insert(0.0) += 1.0 * decay;
                if let Some(g) = gen {
                    if is_real_genre(&g) {
                        *genre_score.entry(g).or_insert(0.0) += 0.8 * decay;
                    }
                }
            }
            "skip" => {
                // Softened: a skip only gently nudges the artist/genre down without banning tracks
                *artist_score.entry(art_core).or_insert(0.0) -= 0.25 * decay;
                if let Some(g) = gen {
                    if is_real_genre(&g) {
                        *genre_score.entry(g).or_insert(0.0) -= 0.08 * decay;
                    }
                }
            }
            _ => {}
        }
    }

    // Pick up to 10 diverse seeds from the last 25 liked tracks (plus small-library fallback)
    // and shuffle so every wave session evenly mixes across the whole recent taste profile.
    const MAX_SEEDS: usize = 10;
    let (seeds, mut rand_state, session_seen, recent_artists_snapshot) = {
        let mut s = session().lock().unwrap();
        let r = s.bump_rand();
        let mut chosen: Vec<Track> = Vec::new();
        let mut chosen_ids: HashSet<String> = HashSet::new();
        let mut chosen_artists: HashSet<String> = HashSet::new();

        // Keep live seed_track as at most 1 out of MAX_SEEDS seeds so it never dominates
        if let Some(ref st) = seed_track {
            if st.active_source.platform == Platform::SoundCloud {
                chosen.push(st.clone());
                chosen_ids.insert(st.id.clone());
                chosen_artists.insert(st.artist.to_lowercase());
                s.record_seed(st.id.clone());
            }
        }

        // Pool: ALL last 25 liked SoundCloud tracks (never exclude liked seeds for incomplete listens!)
        let mut pool: Vec<Track> = likes
            .iter()
            .take(25)
            .filter(|t| t.active_source.platform == Platform::SoundCloud)
            .cloned()
            .collect();

        // Also enrich the seed pool with up to 5 top-engaged likes from offline analysis (even older ones!)
        let mut engaged_likes: Vec<(f64, Track)> = likes
            .iter()
            .filter(|t| t.active_source.platform == Platform::SoundCloud)
            .filter_map(|t| {
                let &(plays, completes, _skips, sec, avg_comp) = track_stats_map.get(&t.id)?;
                if sec >= 45.0 || completes >= 1 {
                    let eng = sec + (completes as f64) * 120.0 + (plays as f64) * 20.0 + avg_comp * 60.0;
                    Some((eng, t.clone()))
                } else {
                    None
                }
            })
            .collect();
        engaged_likes.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        for (_, t) in engaged_likes.into_iter().take(5) {
            if !pool.iter().any(|p| p.id == t.id) {
                pool.push(t);
            }
        }

        let allow_foreign = likes
            .iter()
            .any(|t| has_foreign_script(&t.title) || has_foreign_script(&t.artist));

        if pool.len() < 8 {
            // Pull completed history tracks first, then other history tracks
            for h in recent_history_tracks.iter() {
                if h.active_source.platform == Platform::SoundCloud
                    && completed_track_ids.contains(&h.id)
                    && (allow_foreign || (!has_foreign_script(&h.title) && !has_foreign_script(&h.artist)))
                    && !pool.iter().any(|p| p.id == h.id)
                {
                    pool.push(h.clone());
                }
            }
            for h in recent_history_tracks.iter().take(20) {
                if h.active_source.platform == Platform::SoundCloud
                    && (allow_foreign || (!has_foreign_script(&h.title) && !has_foreign_script(&h.artist)))
                    && !pool.iter().any(|p| p.id == h.id)
                {
                    pool.push(h.clone());
                }
                if pool.len() >= 14 {
                    break;
                }
            }
        }

        // Fisher-Yates shuffle the pool, preferring seeds not used in the very last batch
        let mut rng = r;
        let mut fresh_pool: Vec<Track> = pool
            .iter()
            .filter(|t| !s.recent_seeds.contains(&t.id))
            .cloned()
            .collect();
        let mut rest_pool: Vec<Track> = pool
            .iter()
            .filter(|t| s.recent_seeds.contains(&t.id))
            .cloned()
            .collect();

        let shuffle = |arr: &mut Vec<Track>, st: &mut usize| {
            for i in (1..arr.len()).rev() {
                *st = st.wrapping_mul(1103515245).wrapping_add(12345);
                let j = *st % (i + 1);
                arr.swap(i, j);
            }
        };
        shuffle(&mut fresh_pool, &mut rng);
        shuffle(&mut rest_pool, &mut rng);

        let ordered: Vec<Track> = fresh_pool.into_iter().chain(rest_pool).collect();

        // Pass 1: strictly distinct artists across the whole batch of up to 10 seeds
        for candidate in &ordered {
            if chosen.len() >= MAX_SEEDS {
                break;
            }
            let al = candidate.artist.to_lowercase();
            if !chosen_artists.contains(&al) && chosen_ids.insert(candidate.id.clone()) {
                chosen.push(candidate.clone());
                chosen_artists.insert(al);
                s.record_seed(candidate.id.clone());
            }
        }
        // Pass 2: fill remaining slots up to MAX_SEEDS even if an artist has multiple likes
        for candidate in &ordered {
            if chosen.len() >= MAX_SEEDS {
                break;
            }
            if chosen_ids.insert(candidate.id.clone()) {
                chosen.push(candidate.clone());
                s.record_seed(candidate.id.clone());
            }
        }

        if chosen.is_empty() {
            if let Some(first) = pool.first() {
                chosen.push(first.clone());
            } else if let Some(first_any) = likes.first() {
                chosen.push(first_any.clone());
            }
        }

        (chosen, rng, s.served_ids.clone(), s.recent_artists.clone())
    };
    let mut all_served_ids = session_seen;
    all_served_ids.extend(db_served_ids);

    // Fetch related candidates concurrently for ALL selected seeds
    let per_seed_limit = if seeds.len() <= 3 { 25 } else if seeds.len() <= 6 { 18 } else { 14 };
    let futs = seeds.iter().map(|seed| {
        let c = client.clone();
        let id = seed.active_source.id.clone();
        async move { soundcloud::related(&c, &id, per_seed_limit).await }
    });
    let mut seed_buckets: Vec<Vec<(Track, usize)>> = join_all(futs)
        .await
        .into_iter()
        .map(|list| list.into_iter().enumerate().map(|(r, t)| (t, r)).collect())
        .collect();

    // Reposts channel from user's most-listened SoundCloud artists,
    // strictly gated to verified accounts OR > 10,000 followers.
    let top_artists = state.db.get_top_listened_artists(12);
    if !top_artists.is_empty() {
        let ver_futs = top_artists.iter().map(|(aid, _, _)| {
            let c = client.clone();
            let id = aid.clone();
            async move {
                let ok = soundcloud::is_verified_or_popular_user(&c, &id).await;
                (id, ok)
            }
        });
        let trusted_ids: Vec<String> = join_all(ver_futs)
            .await
            .into_iter()
            .filter_map(|(id, ok)| if ok { Some(id) } else { None })
            .take(4)
            .collect();

        if !trusted_ids.is_empty() {
            let rep_futs = trusted_ids.into_iter().map(|aid| {
                let c = client.clone();
                async move { soundcloud::fetch_artist_reposts(&c, &aid, 12).await }
            });
            for list in join_all(rep_futs).await {
                if !list.is_empty() {
                    // Cap max 2 reposts per source artist inside each bucket
                    let bucket: Vec<(Track, usize)> = list
                        .into_iter()
                        .take(8)
                        .enumerate()
                        .map(|(r, t)| (t, r + 1))
                        .collect();
                    seed_buckets.push(bucket);
                }
            }
        }
    }

    let today = chrono::Utc::now().date_naive();
    let blocked_artists = state.db.get_blocked_artist_keys();
    let known_artists: HashSet<String> = likes
        .iter()
        .map(|t| t.artist.to_lowercase())
        .collect();

    let allow_foreign_script = likes
        .iter()
        .any(|t| has_foreign_script(&t.title) || has_foreign_script(&t.artist));

    // Hop 2 (graph expansion): only when total fresh 1-hop candidates across all seeds is thin
    let mut approx_fresh = 0usize;
    for b in &seed_buckets {
        for (t, _) in b {
            if !liked_ids.contains(&t.id)
                && !all_served_ids.contains(&t.id)
                && !heard_over_5s_ids.contains(&t.id)
                && !recent_history_ids.contains(&t.id)
                && !blocked_artists.contains(&t.artist.trim().to_lowercase())
                && !is_low_quality_spam(t)
                && !is_suspicious_or_low_audience(t, today, &known_artists).await
            {
                approx_fresh += 1;
            }
        }
    }

    if approx_fresh < 16 {
        let mut seen_a = HashSet::new();
        for l in &likes {
            seen_a.insert(normalized_artist_core(&l.artist));
        }
        let mut hop1_picks = Vec::new();
        for bucket in &seed_buckets {
            for (t, _) in bucket {
                let al = normalized_artist_core(&t.artist);
                if !liked_ids.contains(&t.id)
                    && !all_served_ids.contains(&t.id)
                    && !heard_over_5s_ids.contains(&t.id)
                    && !recent_history_ids.contains(&t.id)
                    && !blocked_artists.contains(&t.artist.trim().to_lowercase())
                    && !is_low_quality_spam(t)
                    && !is_suspicious_or_low_audience(t, today, &known_artists).await
                    && (allow_foreign_script
                        || (!has_foreign_script(&t.title) && !has_foreign_script(&t.artist)))
                    && t.active_source.platform == Platform::SoundCloud
                    && seen_a.insert(al)
                {
                    hop1_picks.push(t.clone());
                    break;
                }
            }
            if hop1_picks.len() >= 3 {
                break;
            }
        }
        if !hop1_picks.is_empty() {
            let hfuts = hop1_picks.iter().map(|t| {
                let c = client.clone();
                let id = t.active_source.id.clone();
                async move { soundcloud::related(&c, &id, 18).await }
            });
            for list in join_all(hfuts).await {
                if !list.is_empty() {
                    seed_buckets.push(list.into_iter().enumerate().map(|(r, t)| (t, r + 4)).collect());
                }
            }
        }
    }

    // Score & hard-filter PER SEED BUCKET so no single popular seed can dominate the wave!
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut seen_titles: HashSet<String> = HashSet::new();
    let mut fresh_buckets: Vec<Vec<Track>> = Vec::new();
    let mut fallback_buckets: Vec<Vec<Track>> = Vec::new();

    for bucket in seed_buckets {
        let mut b_fresh: Vec<(f32, Track)> = Vec::new();
        let mut b_fallback: Vec<(f32, Track)> = Vec::new();

        for (track, rank) in bucket {
            if blocked_artists.contains(&track.artist.trim().to_lowercase()) {
                continue;
            }
            if !allow_foreign_script
                && (has_foreign_script(&track.title) || has_foreign_script(&track.artist))
            {
                continue;
            }
            if is_low_quality_spam(&track)
                || is_suspicious_or_low_audience(&track, today, &known_artists).await
            {
                continue;
            }
            if liked_ids.contains(&track.id) {
                continue;
            }
            let t_core = normalized_title_core(&track.title);
            if t_core.len() >= 3 && liked_title_cores.contains(&t_core) {
                continue;
            }
            // User rule: if a track was already listened to for >= 5s, don't re-recommend it!
            if heard_over_5s_ids.contains(&track.id) {
                continue;
            }
            if !seen_ids.insert(track.id.clone()) {
                continue;
            }
            if t_core.len() >= 3 && !seen_titles.insert(t_core.clone()) {
                continue;
            }

            let art_core = normalized_artist_core(&track.artist);
            let gen_l = track.genre.as_deref().unwrap_or("").to_lowercase();

            // Popularity-forward scoring: prioritize real high-play tracks ahead of obscure uploads
            let plays = track.playback_count.unwrap_or(0);
            let pop_score = if plays > 0 {
                ((plays as f32).log10() * 1.45).clamp(0.0, 9.5)
            } else {
                0.0
            };
            let mut score = 6.0 + pop_score - (rank as f32) * 0.18;

            // Gentle engagement/feedback score tightly clamped so one artist never dominates or gets wiped!
            score += artist_score.get(&art_core).copied().unwrap_or(0.0).clamp(-1.2, 2.4);
            if !gen_l.is_empty() {
                score += genre_score.get(&gen_l).copied().unwrap_or(0.0).clamp(-1.0, 2.4);
            }
            // Tiny nudge for already-liked artists (keeps familiar vibe without flooding one artist)
            if liked_artist_cores.contains(&art_core) {
                score -= 0.25;
            }
            let recent_art_hits = recent_artists_snapshot
                .iter()
                .rev()
                .take(24)
                .filter(|a| normalized_artist_core(a) == art_core)
                .count();
            score -= (recent_art_hits as f32) * 3.0;

            rand_state = rand_state.wrapping_mul(1103515245).wrapping_add(12345);
            let jitter = ((rand_state % 1000) as f32 / 1000.0) * 1.25;
            score += jitter;

            let already_seen_or_heard = all_served_ids.contains(&track.id)
                || recent_history_ids.contains(&track.id)
                || (t_core.len() >= 3 && recent_history_title_cores.contains(&t_core));

            if already_seen_or_heard {
                b_fallback.push((score - 6.0, track));
            } else {
                b_fresh.push((score, track));
            }
        }

        b_fresh.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        b_fallback.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        if !b_fresh.is_empty() {
            fresh_buckets.push(b_fresh.into_iter().map(|(_, t)| t).collect());
        }
        if !b_fallback.is_empty() {
            fallback_buckets.push(b_fallback.into_iter().map(|(_, t)| t).collect());
        }
    }

    // Round-robin interleave across ALL seed buckets (shuffled order per round!)
    // so every single batch evenly blends all sampled liked tracks.
    let interleave = |buckets: Vec<Vec<Track>>, rng: &mut usize| -> Vec<Track> {
        let mut flat = Vec::new();
        let max_len = buckets.iter().map(|b| b.len()).max().unwrap_or(0);
        for round in 0..max_len {
            let mut order: Vec<usize> = (0..buckets.len()).collect();
            for i in (1..order.len()).rev() {
                *rng = rng.wrapping_mul(1103515245).wrapping_add(12345);
                let j = *rng % (i + 1);
                order.swap(i, j);
            }
            for idx in order {
                if let Some(t) = buckets[idx].get(round) {
                    flat.push(t.clone());
                }
            }
        }
        flat
    };

    let mixed_fresh = interleave(fresh_buckets, &mut rand_state);
    let mixed_fallback = interleave(fallback_buckets, &mut rand_state);

    // Strict artist-diversity re-ranking:
    // - Seed the spacing window with the previous batch's tail so refills never repeat back-to-back!
    // - Never repeat the same normalized artist within a window of 8 consecutive tracks!
    // - Hard cap: at most 1 track per already-liked artist (and at most 2 per any artist) per batch!
    let mut final_wave: Vec<Track> = Vec::new();
    let mut overflow: Vec<Track> = Vec::new();
    let mut recent_window: Vec<String> = recent_artists_snapshot
        .iter()
        .rev()
        .take(6)
        .rev()
        .cloned()
        .collect();
    let mut batch_artist_counts: HashMap<String, usize> = HashMap::new();

    for t in mixed_fresh.into_iter().chain(mixed_fallback.into_iter()) {
        let art_core = normalized_artist_core(&t.artist);
        let max_for_artist = if liked_artist_cores.contains(&art_core) { 1 } else { 2 };
        let used = batch_artist_counts.get(&art_core).copied().unwrap_or(0);
        if used >= max_for_artist {
            overflow.push(t);
            continue;
        }
        if recent_window.contains(&art_core) {
            overflow.push(t);
            continue;
        }
        *batch_artist_counts.entry(art_core.clone()).or_insert(0) += 1;
        recent_window.push(art_core);
        if recent_window.len() > 8 {
            recent_window.remove(0);
        }
        final_wave.push(t);
        if final_wave.len() >= 35 {
            break;
        }
    }

    // Fill from overflow only while respecting a minimum 3-track spacing (never back-to-back!)
    if final_wave.len() < 12 {
        let mut remaining_overflow: Vec<Track> = Vec::new();
        for t in overflow {
            let art_core = normalized_artist_core(&t.artist);
            let used = batch_artist_counts.get(&art_core).copied().unwrap_or(0);
            if used >= 2 {
                continue;
            }
            let tail_has_artist = recent_window.iter().rev().take(3).any(|a| a == &art_core);
            if tail_has_artist {
                remaining_overflow.push(t);
                continue;
            }
            *batch_artist_counts.entry(art_core.clone()).or_insert(0) += 1;
            recent_window.push(art_core);
            if recent_window.len() > 8 {
                recent_window.remove(0);
            }
            final_wave.push(t);
            if final_wave.len() >= 20 {
                break;
            }
        }
        if final_wave.len() < 8 {
            for t in remaining_overflow {
                let art_core = normalized_artist_core(&t.artist);
                let last_same = recent_window.last().map(|a| a == &art_core).unwrap_or(false);
                if last_same {
                    continue;
                }
                recent_window.push(art_core);
                if recent_window.len() > 8 {
                    recent_window.remove(0);
                }
                final_wave.push(t);
                if final_wave.len() >= 12 {
                    break;
                }
            }
        }
    }

    if let Ok(mut s) = session().lock() {
        s.mark_served(&final_wave);
    }
    state.db.record_wave_served(&final_wave);

    Ok(final_wave)
}

pub async fn get_similar_tracks(state: &AppState, track: &Track) -> Vec<Track> {
    if track.active_source.platform != Platform::SoundCloud {
        return vec![];
    }
    let blocked_artists = state.db.get_blocked_artist_keys();
    let mut out: Vec<Track> = Vec::new();
    let mut seen = HashSet::new();
    seen.insert(track.id.clone());

    let raw = soundcloud::related(&state.http, &track.active_source.id, 24).await;
    for t in raw {
        if seen.insert(t.id.clone())
            && !is_low_quality_spam(&t)
            && !blocked_artists.contains(&t.artist.trim().to_lowercase())
        {
            out.push(t);
        }
    }

    // Fallback when SoundCloud's /related graph is empty or sparse for underground uploads
    if out.len() < 8 {
        if let Some(ref aid) = track.artist_id {
            let artist_top = soundcloud::get_artist_top_tracks(&state.http, aid, 12).await;
            for t in artist_top {
                if seen.insert(t.id.clone()) && !is_low_quality_spam(&t) {
                    out.push(t);
                }
            }
        }
    }
    if out.len() < 8 {
        let q = track
            .genre
            .as_deref()
            .filter(|g| is_real_genre(g))
            .map(|g| g.to_string())
            .unwrap_or_else(|| track.artist.clone());
        let searched = soundcloud::search(&state.http, &q, 16).await;
        for t in searched {
            if seen.insert(t.id.clone()) && !is_low_quality_spam(&t) {
                out.push(t);
            }
        }
    }

    out.truncate(18);
    out
}

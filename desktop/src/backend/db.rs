use crate::models::{AppSettings, DownloadRecord, Platform, Playlist, Track};
use chrono::Utc;
use rusqlite::{params, Connection, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;
use uuid::Uuid;

fn default_key_pc() -> u8 {
    255
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioProfile {
    pub track_id: String,
    pub energy: f32,
    pub sub_bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub centroid: f32,
    pub bpm: f32,
    pub dyn_range: f32,
    pub outro_quiet_sec: f32,
    #[serde(default = "default_key_pc")]
    pub key_pc: u8,
    #[serde(default)]
    pub key_minor: bool,
    pub updated_at: i64,
}

impl AudioProfile {
    pub fn key_label(&self) -> Option<String> {
        if self.key_pc > 11 {
            return None;
        }
        const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
        const CAMELOT_MAJ: [u8; 12] = [8, 3, 10, 5, 12, 7, 2, 9, 4, 11, 6, 1];
        const CAMELOT_MIN: [u8; 12] = [5, 12, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10];
        let pc = self.key_pc as usize;
        if self.key_minor {
            Some(format!("{}m · {}A", NAMES[pc], CAMELOT_MIN[pc]))
        } else {
            Some(format!("{} · {}B", NAMES[pc], CAMELOT_MAJ[pc]))
        }
    }

    /// Shortest signed semitone ramp (`-3..=+3`) to glide `from`'s key into `to`'s natural key.
    /// Converts major keys to their relative minor so C major <-> A minor gives `0` semitones!
    pub fn shortest_key_shift(from: &AudioProfile, to: &AudioProfile) -> i8 {
        if from.key_pc > 11 || to.key_pc > 11 {
            return 0;
        }
        let rel_pc = |pc: u8, minor: bool| -> i32 {
            if minor {
                pc as i32
            } else {
                (pc as i32 + 9) % 12
            }
        };
        let a = rel_pc(from.key_pc, from.key_minor);
        let b = rel_pc(to.key_pc, to.key_minor);
        let mut diff = (b - a + 12) % 12;
        if diff > 6 {
            diff -= 12;
        }
        // Only smoothly ramp within +-3 semitones so vocals & bass stay completely natural!
        if diff.abs() <= 3 {
            diff as i8
        } else {
            0
        }
    }
    /// 8-dim normalized vibe vector inspired by AudioMuse-AI sonic embeddings (pure Rust, 0 MB deps!).
    pub fn vec8(&self) -> [f32; 8] {
        let bpm_n = ((self.bpm - 60.0) / 120.0).clamp(0.0, 1.0);
        let raw = [
            self.energy,
            self.sub_bass * 1.15,
            self.mid,
            self.treble,
            self.centroid,
            bpm_n * 0.9,
            self.dyn_range,
            (self.outro_quiet_sec / 10.0).clamp(0.0, 1.0) * 0.25,
        ];
        let norm = raw.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm > 1e-6 {
            raw.map(|x| x / norm)
        } else {
            raw
        }
    }

    pub fn cosine_sim(&self, other: &AudioProfile) -> f32 {
        let a = self.vec8();
        let b = other.vec8();
        a.iter().zip(b.iter()).map(|(x, y)| x * y).sum::<f32>().clamp(-1.0, 1.0)
    }

    pub fn avg(profiles: &[AudioProfile]) -> Option<AudioProfile> {
        if profiles.is_empty() {
            return None;
        }
        let n = profiles.len() as f32;
        let mut out = AudioProfile {
            track_id: "__avg__".to_string(),
            energy: 0.0,
            sub_bass: 0.0,
            mid: 0.0,
            treble: 0.0,
            centroid: 0.0,
            bpm: 0.0,
            dyn_range: 0.0,
            outro_quiet_sec: 0.0,
            key_pc: 255,
            key_minor: false,
            updated_at: 0,
        };
        let mut bpm_sum = 0.0f32;
        let mut bpm_cnt = 0.0f32;
        for p in profiles {
            out.energy += p.energy;
            out.sub_bass += p.sub_bass;
            out.mid += p.mid;
            out.treble += p.treble;
            out.centroid += p.centroid;
            out.dyn_range += p.dyn_range;
            out.outro_quiet_sec += p.outro_quiet_sec;
            if p.bpm >= 55.0 && p.bpm <= 195.0 {
                bpm_sum += p.bpm;
                bpm_cnt += 1.0;
            }
        }
        out.energy /= n;
        out.sub_bass /= n;
        out.mid /= n;
        out.treble /= n;
        out.centroid /= n;
        out.dyn_range /= n;
        out.outro_quiet_sec /= n;
        out.bpm = if bpm_cnt > 0.0 { bpm_sum / bpm_cnt } else { 0.0 };
        Some(out)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TasteAudioSummary {
    pub profiled_count: usize,
    pub avg: Option<AudioProfile>,
    pub liked_centroid: Option<AudioProfile>,
    pub disliked_centroid: Option<AudioProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedArtist {
    pub artist_key: String,
    pub artist_name: String,
    pub blocked_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LikedTrackInsight {
    pub track: Track,
    pub liked_at: i64,
    pub play_count: u64,
    pub complete_count: u64,
    pub skip_count: u64,
    pub total_listen_sec: f64,
    pub avg_completion: f64,
    pub last_played_at: Option<i64>,
    pub last_skipped_at: Option<i64>,
    pub keep_in_likes: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LikesInsights {
    pub total_likes: usize,
    pub tracked_likes: usize,
    pub top_listened: Vec<LikedTrackInsight>,
    pub cooling_off: Vec<LikedTrackInsight>,
    pub cleanup_candidates: Vec<LikedTrackInsight>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CosmosBundlePlaylist {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CosmosBundle {
    pub format: String,
    pub version: u32,
    pub exported_at: i64,
    #[serde(default)]
    pub likes: Vec<Track>,
    #[serde(default)]
    pub history: Vec<Track>,
    #[serde(default)]
    pub playlists: Vec<CosmosBundlePlaylist>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportStats {
    pub likes_added: usize,
    pub history_added: usize,
    pub playlists_added: usize,
    pub tracks_added: usize,
}

fn sanitize_track_for_export(mut t: Track) -> Option<Track> {
    if t.active_source.platform == Platform::Local {
        return None;
    }
    t.is_local = false;
    t.local_path = None;
    Some(t)
}

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        if let Some(parent) = path.as_ref().parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA busy_timeout = 3000;
            CREATE TABLE IF NOT EXISTS likes (
                track_id TEXT PRIMARY KEY,
                track_json TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS playlists (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT,
                cover_url TEXT,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS playlist_tracks (
                playlist_id TEXT NOT NULL,
                track_id TEXT NOT NULL,
                track_json TEXT NOT NULL,
                position INTEGER NOT NULL,
                added_at INTEGER NOT NULL,
                PRIMARY KEY (playlist_id, track_id)
            );
            CREATE TABLE IF NOT EXISTS history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                track_id TEXT NOT NULL,
                track_json TEXT NOT NULL,
                played_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS downloads (
                id TEXT PRIMARY KEY,
                track_id TEXT NOT NULL,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album TEXT NOT NULL,
                file_path TEXT NOT NULL,
                folder_path TEXT NOT NULL,
                cover_path TEXT,
                quality TEXT NOT NULL,
                platform TEXT NOT NULL,
                duration_sec INTEGER NOT NULL,
                downloaded_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS wave_feedback (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                track_id TEXT NOT NULL,
                artist TEXT NOT NULL,
                genre TEXT,
                action TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_wave_feedback_track ON wave_feedback(track_id);
            CREATE INDEX IF NOT EXISTS idx_wave_feedback_time ON wave_feedback(created_at);
            CREATE TABLE IF NOT EXISTS wave_served (
                track_id TEXT PRIMARY KEY,
                served_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS audio_profiles (
                track_id TEXT PRIMARY KEY,
                energy REAL NOT NULL,
                sub_bass REAL NOT NULL,
                mid REAL NOT NULL,
                treble REAL NOT NULL,
                centroid REAL NOT NULL,
                bpm REAL NOT NULL,
                dyn_range REAL NOT NULL,
                outro_quiet_sec REAL NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS musicbrainz_cache (
                track_id TEXT PRIMARY KEY,
                recording_id TEXT,
                canonical_title TEXT,
                canonical_artist TEXT,
                release_title TEXT,
                release_year TEXT,
                label TEXT,
                isrc TEXT,
                genres_json TEXT NOT NULL DEFAULT '[]',
                updated_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_wave_served_time ON wave_served(served_at);
            CREATE TABLE IF NOT EXISTS blocked_artists (
                artist_key TEXT PRIMARY KEY,
                artist_name TEXT NOT NULL,
                blocked_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS track_stats (
                track_id TEXT PRIMARY KEY,
                artist TEXT NOT NULL,
                artist_id TEXT,
                title TEXT NOT NULL,
                duration_sec INTEGER NOT NULL DEFAULT 0,
                play_count INTEGER NOT NULL DEFAULT 0,
                complete_count INTEGER NOT NULL DEFAULT 0,
                skip_count INTEGER NOT NULL DEFAULT 0,
                total_listen_sec REAL NOT NULL DEFAULT 0,
                avg_completion REAL NOT NULL DEFAULT 0,
                first_played_at INTEGER,
                last_played_at INTEGER,
                last_skipped_at INTEGER,
                keep_in_likes INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_track_stats_artist ON track_stats(artist_id);
            "#,
        )?;
        // Safe idempotent migration for harmonic key detection columns
        let _ = conn.execute(
            "ALTER TABLE audio_profiles ADD COLUMN key_pc INTEGER NOT NULL DEFAULT 255",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE audio_profiles ADD COLUMN key_minor INTEGER NOT NULL DEFAULT 0",
            [],
        );
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn add_like(&self, track: &Track) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let json = serde_json::to_string(track).unwrap_or_default();
        conn.execute(
            "INSERT OR IGNORE INTO likes (track_id, track_json, created_at) VALUES (?1, ?2, ?3)",
            params![track.id, json, Utc::now().timestamp()],
        )?;
        Ok(())
    }

    pub fn toggle_like(&self, track: &Track) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM likes WHERE track_id = ?1",
            params![track.id],
            |row| row.get(0),
        )?;
        if exists > 0 {
            conn.execute("DELETE FROM likes WHERE track_id = ?1", params![track.id])?;
            Ok(false)
        } else {
            let json = serde_json::to_string(track).unwrap_or_default();
            conn.execute(
                "INSERT OR REPLACE INTO likes (track_id, track_json, created_at) VALUES (?1, ?2, ?3)",
                params![track.id, json, Utc::now().timestamp()],
            )?;
            Ok(true)
        }
    }

    pub fn get_likes(&self) -> Result<Vec<Track>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt =
            conn.prepare("SELECT track_json FROM likes ORDER BY created_at DESC LIMIT 5000")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut tracks = Vec::new();
        for r in rows.flatten() {
            if let Ok(t) = serde_json::from_str::<Track>(&r) {
                tracks.push(t);
            }
        }
        Ok(tracks)
    }

    pub fn get_playlists(&self) -> Result<Vec<Playlist>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, description, cover_url, created_at FROM playlists ORDER BY created_at DESC",
        )?;
        let pl_rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })?;
        let mut list = Vec::new();
        for pl in pl_rows.flatten() {
            let mut t_stmt = conn.prepare(
                "SELECT track_json FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position ASC, added_at DESC",
            )?;
            let t_rows = t_stmt.query_map(params![pl.0], |row| row.get::<_, String>(0))?;
            let mut tracks = Vec::new();
            for tr in t_rows.flatten() {
                if let Ok(t) = serde_json::from_str::<Track>(&tr) {
                    tracks.push(t);
                }
            }
            let cover_url = pl
                .3
                .or_else(|| tracks.first().and_then(|t| t.cover_url.clone()));
            list.push(Playlist {
                id: pl.0,
                name: pl.1,
                description: pl.2,
                cover_url,
                created_at: pl.4,
                track_count: tracks.len(),
                tracks,
            });
        }
        Ok(list)
    }

    pub fn create_playlist(&self, name: &str, description: Option<&str>) -> Result<Playlist> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO playlists (id, name, description, cover_url, created_at) VALUES (?1, ?2, ?3, NULL, ?4)",
            params![id, name, description, now],
        )?;
        Ok(Playlist {
            id,
            name: name.to_string(),
            description: description.map(|s| s.to_string()),
            cover_url: None,
            created_at: now,
            track_count: 0,
            tracks: vec![],
        })
    }

    pub fn delete_playlist(&self, playlist_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
        )?;
        conn.execute("DELETE FROM playlists WHERE id = ?1", params![playlist_id])?;
        Ok(())
    }

    pub fn add_to_playlist(&self, playlist_id: &str, track: &Track) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let pos: i64 = conn.query_row(
            "SELECT COALESCE(MAX(position), 0) + 1 FROM playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
            |row| row.get(0),
        )?;
        let json = serde_json::to_string(track).unwrap_or_default();
        conn.execute(
            "INSERT OR REPLACE INTO playlist_tracks (playlist_id, track_id, track_json, position, added_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![playlist_id, track.id, json, pos, Utc::now().timestamp()],
        )?;
        if let Some(ref cover) = track.cover_url {
            let _ = conn.execute(
                "UPDATE playlists SET cover_url = ?1 WHERE id = ?2 AND (cover_url IS NULL OR cover_url = '')",
                params![cover, playlist_id],
            );
        }
        Ok(())
    }

    pub fn remove_from_playlist(&self, playlist_id: &str, track_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
            params![playlist_id, track_id],
        )?;
        Ok(())
    }

    pub fn record_history(&self, track: &Track) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let json = serde_json::to_string(track).unwrap_or_default();
        conn.execute(
            "DELETE FROM history WHERE track_id = ?1",
            params![track.id],
        )?;
        conn.execute(
            "INSERT INTO history (track_id, track_json, played_at) VALUES (?1, ?2, ?3)",
            params![track.id, json, Utc::now().timestamp()],
        )?;
        conn.execute(
            "DELETE FROM history WHERE id NOT IN (SELECT id FROM history ORDER BY played_at DESC LIMIT 200)",
            [],
        )?;
        Ok(())
    }

    pub fn get_history(&self, limit: usize) -> Result<Vec<Track>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt =
            conn.prepare("SELECT track_json FROM history ORDER BY played_at DESC LIMIT ?1")?;
        let rows = stmt.query_map(params![limit as i64], |row| row.get::<_, String>(0))?;
        let mut tracks = Vec::new();
        for r in rows.flatten() {
            if let Ok(t) = serde_json::from_str::<Track>(&r) {
                tracks.push(t);
            }
        }
        Ok(tracks)
    }

    pub fn clear_history(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM history", [])?;
        Ok(())
    }

    pub fn save_download(&self, rec: &DownloadRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM downloads WHERE track_id = ?1 OR file_path = ?2", params![rec.track_id, rec.file_path])?;
        conn.execute(
            "INSERT INTO downloads (id, track_id, title, artist, album, file_path, folder_path, cover_path, quality, platform, duration_sec, downloaded_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                rec.id, rec.track_id, rec.title, rec.artist, rec.album,
                rec.file_path, rec.folder_path, rec.cover_path, rec.quality,
                rec.platform, rec.duration_sec as i64, rec.downloaded_at
            ],
        )?;
        Ok(())
    }

    pub fn get_downloads(&self) -> Result<Vec<DownloadRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, track_id, title, artist, album, file_path, folder_path, cover_path, quality, platform, duration_sec, downloaded_at FROM downloads ORDER BY downloaded_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(DownloadRecord {
                id: row.get(0)?,
                track_id: row.get(1)?,
                title: row.get(2)?,
                artist: row.get(3)?,
                album: row.get(4)?,
                file_path: row.get(5)?,
                folder_path: row.get(6)?,
                cover_path: row.get(7)?,
                quality: row.get(8)?,
                platform: row.get(9)?,
                duration_sec: row.get::<_, i64>(10)?.max(0) as u64,
                downloaded_at: row.get(11)?,
            })
        })?;
        Ok(rows.flatten().collect())
    }

    pub fn remove_missing_downloads(&self) -> Result<()> {
        let rows: Vec<(String, String)> = {
            let conn = self.conn.lock().unwrap();
            let mut stmt = conn.prepare("SELECT id, file_path FROM downloads")?;
            let mapped = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            mapped.flatten().collect()
        };
        let conn = self.conn.lock().unwrap();
        for (id, fp) in rows {
            if !Path::new(&fp).exists() {
                let _ = conn.execute("DELETE FROM downloads WHERE id = ?1", params![id]);
            }
        }
        Ok(())
    }

    pub fn has_download_path(&self, path: &str) -> bool {
        let conn = self.conn.lock().unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM downloads WHERE LOWER(file_path) = LOWER(?1)",
                params![path],
                |row| row.get(0),
            )
            .unwrap_or(0);
        count > 0
    }

    pub fn get_settings(&self) -> Result<AppSettings> {
        let conn = self.conn.lock().unwrap();
        let val: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'app_settings'",
                [],
                |row| row.get(0),
            )
            .ok();
        if let Some(json) = val {
            if let Ok(s) = serde_json::from_str::<AppSettings>(&json) {
                return Ok(s);
            }
        }
        Ok(AppSettings::default())
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let json = serde_json::to_string(settings).unwrap_or_default();
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('app_settings', ?1)",
            params![json],
        )?;
        Ok(())
    }

    pub fn get_kv(&self, key: &str) -> Option<String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .ok()
    }

    pub fn set_kv(&self, key: &str, value: &str) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                params![key, value],
            );
        }
    }

    pub fn record_wave_feedback(
        &self,
        track_id: &str,
        artist: &str,
        genre: Option<&str>,
        action: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO wave_feedback (track_id, artist, genre, action, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![track_id, artist, genre, action, Utc::now().timestamp()],
        )?;
        // Trim old feedback rows to keep DB tiny
        let _ = conn.execute(
            "DELETE FROM wave_feedback WHERE id NOT IN (SELECT id FROM wave_feedback ORDER BY id DESC LIMIT 1000)",
            [],
        );
        Ok(())
    }

    /// Returns recent (track_id, artist_lower, genre_lower, action, age_secs) for Rotor scoring
    pub fn get_recent_wave_feedback(&self, limit: usize) -> Vec<(String, String, Option<String>, String, i64)> {
        let now = Utc::now().timestamp();
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT track_id, artist, genre, action, created_at FROM wave_feedback ORDER BY id DESC LIMIT ?1",
        ) else {
            return vec![];
        };
        let Ok(rows) = stmt.query_map(params![limit as i64], |r| {
            let tid: String = r.get(0)?;
            let art: String = r.get(1)?;
            let gen: Option<String> = r.get(2)?;
            let act: String = r.get(3)?;
            let ts: i64 = r.get(4)?;
            Ok((tid, art.to_lowercase(), gen.map(|g| g.to_lowercase()), act, (now - ts).max(0)))
        }) else {
            return vec![];
        };
        rows.flatten().collect()
    }

    /// Persists tracks already served by My Wave across app restarts (capped to 400 recent tracks).
    pub fn record_wave_served(&self, tracks: &[Track]) {
        let now = Utc::now().timestamp();
        let Ok(conn) = self.conn.lock() else {
            return;
        };
        for t in tracks {
            let _ = conn.execute(
                "INSERT OR REPLACE INTO wave_served (track_id, served_at) VALUES (?1, ?2)",
                params![t.id, now],
            );
        }
        let _ = conn.execute(
            "DELETE FROM wave_served WHERE track_id NOT IN (SELECT track_id FROM wave_served ORDER BY served_at DESC LIMIT 400)",
            [],
        );
    }

    /// Returns track IDs served by My Wave within `max_age_secs` so repeats never loop across restarts.
    pub fn get_recently_served_wave_ids(&self, max_age_secs: i64, limit: usize) -> HashSet<String> {
        let cutoff = Utc::now().timestamp() - max_age_secs;
        let Ok(conn) = self.conn.lock() else {
            return HashSet::new();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT track_id FROM wave_served WHERE served_at >= ?1 ORDER BY served_at DESC LIMIT ?2",
        ) else {
            return HashSet::new();
        };
        let Ok(rows) = stmt.query_map(params![cutoff, limit as i64], |r| r.get::<_, String>(0)) else {
            return HashSet::new();
        };
        rows.flatten().collect()
    }

    /// Returns per-track offline engagement stats: (plays, completes, skips, total_listen_sec, avg_completion).
    pub fn get_track_stats_map(&self) -> std::collections::HashMap<String, (u64, u64, u64, f64, f64)> {
        let mut map = std::collections::HashMap::new();
        let Ok(conn) = self.conn.lock() else {
            return map;
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT track_id, play_count, complete_count, skip_count, total_listen_sec, avg_completion FROM track_stats",
        ) else {
            return map;
        };
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?.max(0) as u64,
                r.get::<_, i64>(2)?.max(0) as u64,
                r.get::<_, i64>(3)?.max(0) as u64,
                r.get::<_, f64>(4)?.max(0.0),
                r.get::<_, f64>(5)?.clamp(0.0, 1.0),
            ))
        }) {
            for (tid, p, c, s, sec, avg) in rows.flatten() {
                map.insert(tid, (p, c, s, sec, avg));
            }
        }
        map
    }

    /// Returns normalized artist engagement scores derived from offline `track_stats`
    /// (boosts truly listened/completed artists, penalizes skipped/abandoned ones).
    pub fn get_artist_engagement_scores(&self) -> std::collections::HashMap<String, f32> {
        let mut map = std::collections::HashMap::new();
        let Ok(conn) = self.conn.lock() else {
            return map;
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT LOWER(TRIM(artist)), SUM(complete_count), SUM(skip_count), SUM(total_listen_sec), AVG(avg_completion), COUNT(*) FROM track_stats GROUP BY LOWER(TRIM(artist))",
        ) else {
            return map;
        };
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?.max(0) as f32,
                r.get::<_, i64>(2)?.max(0) as f32,
                r.get::<_, f64>(3)?.max(0.0) as f32,
                r.get::<_, f64>(4)?.clamp(0.0, 1.0) as f32,
                r.get::<_, i64>(5)?.max(1) as f32,
            ))
        }) {
            for (art, completes, skips, total_sec, avg_comp, _cnt) in rows.flatten() {
                if art.is_empty() {
                    continue;
                }
                let raw = completes * 0.6 + (total_sec / 300.0).min(1.6)
                    - (skips - completes).max(0.0) * 0.08;
                map.insert(art, raw.clamp(-0.6, 2.0));
            }
        }
        map
    }

    pub fn export_bundle(&self) -> Result<CosmosBundle> {
        let likes: Vec<Track> = self
            .get_likes()?
            .into_iter()
            .filter_map(sanitize_track_for_export)
            .collect();
        let history: Vec<Track> = self
            .get_history(200)?
            .into_iter()
            .filter_map(sanitize_track_for_export)
            .collect();
        let playlists: Vec<CosmosBundlePlaylist> = self
            .get_playlists()?
            .into_iter()
            .map(|pl| {
                let tracks: Vec<Track> = pl
                    .tracks
                    .into_iter()
                    .filter_map(sanitize_track_for_export)
                    .collect();
                CosmosBundlePlaylist {
                    name: pl.name,
                    description: pl.description,
                    cover_url: pl.cover_url,
                    tracks,
                }
            })
            .collect();

        Ok(CosmosBundle {
            format: "cosmos-library".to_string(),
            version: 1,
            exported_at: Utc::now().timestamp(),
            likes,
            history,
            playlists,
        })
    }

    pub fn export_likes(&self) -> Result<CosmosBundle> {
        let likes: Vec<Track> = self
            .get_likes()?
            .into_iter()
            .filter_map(sanitize_track_for_export)
            .collect();
        Ok(CosmosBundle {
            format: "cosmos-library".to_string(),
            version: 1,
            exported_at: Utc::now().timestamp(),
            likes,
            history: vec![],
            playlists: vec![],
        })
    }

    pub fn export_playlist(&self, playlist_id: &str) -> Result<Option<CosmosBundle>> {
        let pl = self
            .get_playlists()?
            .into_iter()
            .find(|p| p.id == playlist_id);
        let Some(pl) = pl else {
            return Ok(None);
        };
        let tracks: Vec<Track> = pl
            .tracks
            .into_iter()
            .filter_map(sanitize_track_for_export)
            .collect();
        Ok(Some(CosmosBundle {
            format: "cosmos-library".to_string(),
            version: 1,
            exported_at: Utc::now().timestamp(),
            likes: vec![],
            history: vec![],
            playlists: vec![CosmosBundlePlaylist {
                name: pl.name,
                description: pl.description,
                cover_url: pl.cover_url,
                tracks,
            }],
        }))
    }

    pub fn import_bundle(&self, bundle: &CosmosBundle) -> Result<ImportStats> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let now = Utc::now().timestamp();

        let mut likes_added = 0usize;
        let mut history_added = 0usize;
        let mut playlists_added = 0usize;
        let mut tracks_added = 0usize;

        // Likes (preserve chronological order so first item stays newest)
        let likes_len = bundle.likes.len();
        for (i, raw_t) in bundle.likes.iter().enumerate() {
            let Some(t) = sanitize_track_for_export(raw_t.clone()) else {
                continue;
            };
            let json = serde_json::to_string(&t).unwrap_or_default();
            let ts = now - i as i64;
            let changed = tx.execute(
                "INSERT OR IGNORE INTO likes (track_id, track_json, created_at) VALUES (?1, ?2, ?3)",
                params![t.id, json, ts.max(0)],
            )?;
            if changed > 0 {
                likes_added += 1;
            }
        }
        let _ = likes_len;

        // History (insert only missing tracks, keep trimmed to 200)
        let mut existing_hist: HashSet<String> = HashSet::new();
        {
            let mut stmt = tx.prepare("SELECT track_id FROM history")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            for id in rows.flatten() {
                existing_hist.insert(id);
            }
        }
        for (i, raw_t) in bundle.history.iter().rev().enumerate() {
            let Some(t) = sanitize_track_for_export(raw_t.clone()) else {
                continue;
            };
            if existing_hist.contains(&t.id) {
                continue;
            }
            let json = serde_json::to_string(&t).unwrap_or_default();
            let ts = now - (bundle.history.len().saturating_sub(i)) as i64;
            tx.execute(
                "INSERT INTO history (track_id, track_json, played_at) VALUES (?1, ?2, ?3)",
                params![t.id, json, ts.max(0)],
            )?;
            existing_hist.insert(t.id);
            history_added += 1;
        }
        tx.execute(
            "DELETE FROM history WHERE id NOT IN (SELECT id FROM history ORDER BY played_at DESC LIMIT 200)",
            [],
        )?;

        // Playlists (match existing by trimmed lowercase name; otherwise create new)
        let mut existing_pls: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        {
            let mut stmt = tx.prepare("SELECT id, name FROM playlists")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for (pid, pname) in rows.flatten() {
                existing_pls.insert(pname.trim().to_lowercase(), pid);
            }
        }

        for pl in &bundle.playlists {
            let name = pl.name.trim();
            if name.is_empty() {
                continue;
            }
            let key = name.to_lowercase();
            let playlist_id = if let Some(eid) = existing_pls.get(&key) {
                eid.clone()
            } else {
                let new_id = Uuid::new_v4().to_string();
                let cover = pl
                    .cover_url
                    .clone()
                    .or_else(|| pl.tracks.iter().find_map(|t| t.cover_url.clone()));
                tx.execute(
                    "INSERT INTO playlists (id, name, description, cover_url, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![new_id, name, pl.description, cover, now],
                )?;
                existing_pls.insert(key, new_id.clone());
                playlists_added += 1;
                new_id
            };

            let mut next_pos: i64 = tx.query_row(
                "SELECT COALESCE(MAX(position), 0) + 1 FROM playlist_tracks WHERE playlist_id = ?1",
                params![playlist_id],
                |r| r.get(0),
            )?;

            for raw_t in &pl.tracks {
                let Some(t) = sanitize_track_for_export(raw_t.clone()) else {
                    continue;
                };
                let json = serde_json::to_string(&t).unwrap_or_default();
                let changed = tx.execute(
                    "INSERT OR IGNORE INTO playlist_tracks (playlist_id, track_id, track_json, position, added_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![playlist_id, t.id, json, next_pos, now],
                )?;
                if changed > 0 {
                    next_pos += 1;
                    tracks_added += 1;
                    if let Some(ref cov) = t.cover_url {
                        let _ = tx.execute(
                            "UPDATE playlists SET cover_url = ?1 WHERE id = ?2 AND (cover_url IS NULL OR cover_url = '')",
                            params![cov, playlist_id],
                        );
                    }
                }
            }
        }

        tx.commit()?;
        Ok(ImportStats {
            likes_added,
            history_added,
            playlists_added,
            tracks_added,
        })
    }

    /// Imports all unique remote tracks from a `.cosmos` bundle (likes + playlist tracks)
    /// directly into the user's "Любимые" table.
    pub fn import_as_likes(&self, bundle: &CosmosBundle) -> Result<usize> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let now = Utc::now().timestamp();

        let mut added = 0usize;
        let mut seen = HashSet::new();

        let iter = bundle
            .likes
            .iter()
            .chain(bundle.playlists.iter().flat_map(|pl| pl.tracks.iter()));

        for (i, raw_t) in iter.enumerate() {
            let Some(t) = sanitize_track_for_export(raw_t.clone()) else {
                continue;
            };
            if !seen.insert(t.id.clone()) {
                continue;
            }
            let json = serde_json::to_string(&t).unwrap_or_default();
            let ts = (now - i as i64).max(0);
            let changed = tx.execute(
                "INSERT OR IGNORE INTO likes (track_id, track_json, created_at) VALUES (?1, ?2, ?3)",
                params![t.id, json, ts],
            )?;
            if changed > 0 {
                added += 1;
            }
        }

        tx.commit()?;
        Ok(added)
    }

    pub fn block_artist(&self, artist_name: &str) -> Result<BlockedArtist> {
        let trimmed = artist_name.trim();
        let key = trimmed.to_lowercase();
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO blocked_artists (artist_key, artist_name, blocked_at) VALUES (?1, ?2, ?3)",
            params![key, trimmed, now],
        )?;
        Ok(BlockedArtist {
            artist_key: key,
            artist_name: trimmed.to_string(),
            blocked_at: now,
        })
    }

    pub fn unblock_artist(&self, artist_key: &str) -> Result<()> {
        let key = artist_key.trim().to_lowercase();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM blocked_artists WHERE artist_key = ?1",
            params![key],
        )?;
        Ok(())
    }

    pub fn get_blocked_artists(&self) -> Vec<BlockedArtist> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT artist_key, artist_name, blocked_at FROM blocked_artists ORDER BY blocked_at DESC",
        ) else {
            return vec![];
        };
        let Ok(rows) = stmt.query_map([], |r| {
            Ok(BlockedArtist {
                artist_key: r.get(0)?,
                artist_name: r.get(1)?,
                blocked_at: r.get(2)?,
            })
        }) else {
            return vec![];
        };
        rows.flatten().collect()
    }

    pub fn get_blocked_artist_keys(&self) -> HashSet<String> {
        self.get_blocked_artists()
            .into_iter()
            .map(|b| b.artist_key)
            .collect()
    }

    pub fn record_track_listen(
        &self,
        track: &Track,
        listen_sec: f64,
        duration_sec: f64,
        is_complete: bool,
        is_skip: bool,
    ) -> Result<()> {
        let listen = if listen_sec.is_finite() {
            listen_sec.clamp(0.0, 1800.0)
        } else {
            0.0
        };
        if listen < 2.0 && !is_complete && !is_skip {
            return Ok(());
        }
        let dur = if duration_sec.is_finite() && duration_sec > 0.0 {
            duration_sec
        } else {
            track.duration_sec as f64
        };
        let ratio = if dur > 0.0 {
            (listen / dur).clamp(0.0, 1.0)
        } else if is_complete {
            1.0
        } else {
            0.0
        };

        let now = Utc::now().timestamp();
        let conn = self.conn.lock().unwrap();

        let existing: Option<(i64, i64, i64, f64, f64, Option<i64>, Option<i64>, Option<i64>)> = conn
            .query_row(
                "SELECT play_count, complete_count, skip_count, total_listen_sec, avg_completion, first_played_at, last_played_at, last_skipped_at FROM track_stats WHERE track_id = ?1",
                params![track.id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                    ))
                },
            )
            .ok();

        let (mut plays, mut completes, mut skips, mut total_sec, mut avg_comp, mut first_at, mut last_at, mut last_skip_at) =
            existing.unwrap_or((0, 0, 0, 0.0, 0.0, None, None, None));

        let prev_events = (plays + skips).max(0) as f64;
        if listen >= 3.0 || is_complete {
            plays += 1;
            if first_at.is_none() {
                first_at = Some(now);
            }
            last_at = Some(now);
        }
        if is_complete {
            completes += 1;
        }
        if is_skip {
            skips += 1;
            last_skip_at = Some(now);
        }
        total_sec += listen;
        let new_events = (plays + skips).max(1) as f64;
        if is_complete || is_skip || listen >= 3.0 {
            avg_comp = ((avg_comp * prev_events) + ratio) / new_events;
        }

        conn.execute(
            r#"INSERT INTO track_stats (
                track_id, artist, artist_id, title, duration_sec,
                play_count, complete_count, skip_count, total_listen_sec,
                avg_completion, first_played_at, last_played_at, last_skipped_at, keep_in_likes
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 0)
            ON CONFLICT(track_id) DO UPDATE SET
                artist = excluded.artist,
                artist_id = COALESCE(excluded.artist_id, track_stats.artist_id),
                title = excluded.title,
                duration_sec = CASE WHEN excluded.duration_sec > 0 THEN excluded.duration_sec ELSE track_stats.duration_sec END,
                play_count = excluded.play_count,
                complete_count = excluded.complete_count,
                skip_count = excluded.skip_count,
                total_listen_sec = excluded.total_listen_sec,
                avg_completion = excluded.avg_completion,
                first_played_at = COALESCE(track_stats.first_played_at, excluded.first_played_at),
                last_played_at = excluded.last_played_at,
                last_skipped_at = excluded.last_skipped_at"#,
            params![
                track.id,
                track.artist,
                track.artist_id,
                track.title,
                dur.max(0.0) as i64,
                plays,
                completes,
                skips,
                total_sec,
                avg_comp.clamp(0.0, 1.0),
                first_at,
                last_at,
                last_skip_at
            ],
        )?;
        Ok(())
    }

    pub fn set_like_keep(&self, track: &Track, keep: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let val = if keep { 1i64 } else { 0i64 };
        conn.execute(
            r#"INSERT INTO track_stats (track_id, artist, artist_id, title, duration_sec, keep_in_likes)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6)
               ON CONFLICT(track_id) DO UPDATE SET keep_in_likes = excluded.keep_in_likes"#,
            params![track.id, track.artist, track.artist_id, track.title, track.duration_sec as i64, val],
        )?;
        Ok(())
    }

    /// Returns top SoundCloud artist IDs ranked by actual listening time & completions.
    /// Falls back to liked artists if listening history is still sparse.
    pub fn get_top_listened_artists(&self, limit: usize) -> Vec<(String, String, f64)> {
        let mut by_id: std::collections::HashMap<String, (String, f64)> =
            std::collections::HashMap::new();
        {
            let Ok(conn) = self.conn.lock() else {
                return vec![];
            };
            if let Ok(mut stmt) = conn.prepare(
                "SELECT artist_id, artist, SUM(total_listen_sec) + SUM(complete_count) * 90.0 + SUM(play_count) * 25.0 - SUM(skip_count) * 35.0 AS score
                 FROM track_stats
                 WHERE artist_id IS NOT NULL AND artist_id != ''
                 GROUP BY artist_id
                 ORDER BY score DESC
                 LIMIT ?1",
            ) {
                if let Ok(rows) = stmt.query_map(params![(limit * 2) as i64], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?))
                }) {
                    for (aid, name, sc) in rows.flatten() {
                        if sc > 0.0 && aid.chars().all(|c| c.is_ascii_digit()) {
                            by_id.insert(aid, (name, sc));
                        }
                    }
                }
            }

            // Fill remaining candidates from liked artists (useful before stats accumulate)
            if by_id.len() < limit {
                if let Ok(mut stmt) = conn.prepare(
                    "SELECT track_json FROM likes ORDER BY created_at DESC LIMIT 80",
                ) {
                    if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                        for raw in rows.flatten() {
                            if let Ok(t) = serde_json::from_str::<Track>(&raw) {
                                if t.active_source.platform != Platform::SoundCloud {
                                    continue;
                                }
                                if let Some(aid) = t.artist_id {
                                    if aid.chars().all(|c| c.is_ascii_digit()) {
                                        let entry = by_id.entry(aid).or_insert((t.artist, 0.0));
                                        entry.1 += 10.0;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut list: Vec<(String, String, f64)> = by_id
            .into_iter()
            .map(|(aid, (name, sc))| (aid, name, sc))
            .collect();
        list.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        list.truncate(limit);
        list
    }

    /// Offline Likes analysis — NO immunity period: analyzes every liked track immediately.
    pub fn get_likes_insights(&self) -> LikesInsights {
        let now = Utc::now().timestamp();
        let Ok(conn) = self.conn.lock() else {
            return LikesInsights {
                total_likes: 0,
                tracked_likes: 0,
                top_listened: vec![],
                cooling_off: vec![],
                cleanup_candidates: vec![],
            };
        };

        let Ok(mut stmt) = conn.prepare(
            r#"SELECT l.track_json, l.created_at,
                      COALESCE(s.play_count, 0),
                      COALESCE(s.complete_count, 0),
                      COALESCE(s.skip_count, 0),
                      COALESCE(s.total_listen_sec, 0.0),
                      COALESCE(s.avg_completion, 0.0),
                      s.last_played_at,
                      s.last_skipped_at,
                      COALESCE(s.keep_in_likes, 0)
               FROM likes l
               LEFT JOIN track_stats s ON s.track_id = l.track_id
               ORDER BY l.created_at DESC
               LIMIT 500"#,
        ) else {
            return LikesInsights {
                total_likes: 0,
                tracked_likes: 0,
                top_listened: vec![],
                cooling_off: vec![],
                cleanup_candidates: vec![],
            };
        };

        let mut all: Vec<LikedTrackInsight> = Vec::new();
        let mut tracked_likes = 0usize;

        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?.max(0) as u64,
                r.get::<_, i64>(3)?.max(0) as u64,
                r.get::<_, i64>(4)?.max(0) as u64,
                r.get::<_, f64>(5)?.max(0.0),
                r.get::<_, f64>(6)?.clamp(0.0, 1.0),
                r.get::<_, Option<i64>>(7)?,
                r.get::<_, Option<i64>>(8)?,
                r.get::<_, i64>(9)? != 0,
            ))
        }) {
            for (json, liked_at, plays, completes, skips, total_sec, avg_comp, last_played, last_skipped, keep) in rows.flatten() {
                let Ok(track) = serde_json::from_str::<Track>(&json) else {
                    continue;
                };
                if plays > 0 || skips > 0 || total_sec >= 2.0 {
                    tracked_likes += 1;
                }
                all.push(LikedTrackInsight {
                    track,
                    liked_at,
                    play_count: plays,
                    complete_count: completes,
                    skip_count: skips,
                    total_listen_sec: total_sec,
                    avg_completion: avg_comp,
                    last_played_at: last_played,
                    last_skipped_at: last_skipped,
                    keep_in_likes: keep,
                    reason: String::new(),
                });
            }
        }

        let total_likes = all.len();

        // 1. Top listened liked tracks
        let mut top_listened: Vec<LikedTrackInsight> = all
            .iter()
            .filter(|i| i.total_listen_sec >= 15.0 || i.complete_count > 0 || i.play_count >= 1)
            .cloned()
            .map(|mut i| {
                if i.complete_count >= 2 {
                    i.reason = format!("Дослушан {} раз", i.complete_count);
                } else if i.play_count >= 2 {
                    i.reason = format!("Включался {} раз", i.play_count);
                } else if i.total_listen_sec >= 60.0 {
                    i.reason = format!("{} мин прослушивания", (i.total_listen_sec / 60.0).round() as u64);
                } else {
                    i.reason = format!("{}% дослушивания", (i.avg_completion * 100.0).round() as u64);
                }
                i
            })
            .collect();
        top_listened.sort_by(|a, b| {
            b.total_listen_sec
                .partial_cmp(&a.total_listen_sec)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.complete_count.cmp(&a.complete_count))
        });
        top_listened.truncate(25);

        // 2. Cooling off (tracks played before whose interest dropped RELATIVE to user's listening habits)
        let mut cooling_off: Vec<(f64, LikedTrackInsight)> = Vec::new();
        for mut i in all.iter().cloned() {
            if i.play_count == 0 && i.total_listen_sec < 15.0 {
                continue;
            }
            let days_since_play = i
                .last_played_at
                .map(|ts| (now - ts).max(0) as f64 / 86_400.0)
                .unwrap_or(0.0);
            let skipped_after_play = match (i.last_skipped_at, i.last_played_at) {
                (Some(s), Some(p)) => s > p,
                (Some(_), None) => true,
                _ => false,
            };
            // Protect actively replayed tracks even if the user rarely listens all the way to 100%
            let actively_enjoyed = (i.play_count >= 3 && i.total_listen_sec >= 120.0 && days_since_play < 7.0)
                || (i.total_listen_sec >= 180.0 && days_since_play < 10.0 && !skipped_after_play);
            if actively_enjoyed {
                continue;
            }

            let (severity, reason) = if i.skip_count >= 2 && i.skip_count > i.play_count {
                (
                    100.0 + i.skip_count as f64 * 12.0 - i.avg_completion * 20.0,
                    format!("Скипнут {} раз при {} вкл.", i.skip_count, i.play_count),
                )
            } else if skipped_after_play && i.skip_count >= 1 && i.total_listen_sec < 90.0 {
                (
                    85.0 + i.skip_count as f64 * 8.0,
                    "В последнее время скипаешь".to_string(),
                )
            } else if days_since_play >= 10.0 {
                (
                    50.0 + days_since_play.min(90.0),
                    format!("Не включался {} дн.", days_since_play.floor() as u64),
                )
            } else if i.play_count <= 2 && i.total_listen_sec < 45.0 && i.avg_completion < 0.30 {
                (
                    60.0 + (1.0 - i.avg_completion) * 25.0,
                    format!("Короткое прослушивание ({}%)", (i.avg_completion * 100.0).round() as u64),
                )
            } else {
                continue;
            };
            i.reason = reason;
            cooling_off.push((severity, i));
        }
        cooling_off.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let cooling_off: Vec<LikedTrackInsight> = cooling_off.into_iter().take(25).map(|(_, i)| i).collect();

        // 3. Cleanup candidates (IMMEDIATE, zero immunity — BUT never flags tracks the user
        //    keeps replaying or spends real time listening to, even without finishing to 100%!)
        let mut cleanup: Vec<(f64, LikedTrackInsight)> = Vec::new();
        for mut i in all {
            if i.keep_in_likes {
                continue;
            }
            let days_since_play = i
                .last_played_at
                .map(|ts| (now - ts).max(0) as f64 / 86_400.0)
                .unwrap_or_else(|| (now - i.liked_at).max(0) as f64 / 86_400.0);

            // Real positive engagement protects the track regardless of `complete_count == 0`
            let genuinely_liked = (i.play_count >= 2 && i.total_listen_sec >= 60.0)
                || i.total_listen_sec >= 120.0
                || (i.complete_count >= 1 && i.complete_count >= i.skip_count)
                || (i.avg_completion >= 0.45 && i.play_count >= 1);
            if genuinely_liked {
                continue;
            }

            let (severity, reason) = if i.skip_count >= 2 && i.total_listen_sec < 60.0 {
                (
                    120.0 + i.skip_count as f64 * 15.0,
                    format!("Скипнут {} раз в начале", i.skip_count),
                )
            } else if i.play_count == 0 && i.total_listen_sec < 3.0 {
                (
                    80.0 + days_since_play.min(60.0) * 0.4,
                    "Ни разу не включался".to_string(),
                )
            } else if i.play_count == 1 && i.total_listen_sec < 25.0 && i.avg_completion < 0.25 {
                (
                    70.0 + (1.0 - i.avg_completion) * 20.0,
                    format!("Выключен в самом начале ({}%)", (i.avg_completion * 100.0).round() as u64),
                )
            } else if days_since_play >= 21.0 && i.play_count <= 1 && i.total_listen_sec < 60.0 {
                (
                    55.0 + days_since_play.min(90.0) * 0.3,
                    format!("Лежит без интереса {} дн.", days_since_play.floor() as u64),
                )
            } else {
                continue;
            };
            i.reason = reason;
            cleanup.push((severity, i));
        }
        cleanup.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let cleanup_candidates: Vec<LikedTrackInsight> = cleanup.into_iter().take(40).map(|(_, i)| i).collect();

        LikesInsights {
            total_likes,
            tracked_likes,
            top_listened,
            cooling_off,
            cleanup_candidates,
        }
    }

    pub fn upsert_audio_profile(&self, p: &AudioProfile) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            r#"
            INSERT INTO audio_profiles (
                track_id, energy, sub_bass, mid, treble, centroid, bpm, dyn_range, outro_quiet_sec, key_pc, key_minor, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            ON CONFLICT(track_id) DO UPDATE SET
                energy = (energy * 0.4 + excluded.energy * 0.6),
                sub_bass = (sub_bass * 0.4 + excluded.sub_bass * 0.6),
                mid = (mid * 0.4 + excluded.mid * 0.6),
                treble = (treble * 0.4 + excluded.treble * 0.6),
                centroid = (centroid * 0.4 + excluded.centroid * 0.6),
                bpm = CASE WHEN excluded.bpm > 55.0 THEN excluded.bpm ELSE bpm END,
                dyn_range = (dyn_range * 0.4 + excluded.dyn_range * 0.6),
                outro_quiet_sec = MAX(outro_quiet_sec, excluded.outro_quiet_sec),
                key_pc = CASE WHEN excluded.key_pc <= 11 THEN excluded.key_pc ELSE key_pc END,
                key_minor = CASE WHEN excluded.key_pc <= 11 THEN excluded.key_minor ELSE key_minor END,
                updated_at = excluded.updated_at
            "#,
            params![
                p.track_id,
                p.energy,
                p.sub_bass,
                p.mid,
                p.treble,
                p.centroid,
                p.bpm,
                p.dyn_range,
                p.outro_quiet_sec,
                p.key_pc as i64,
                if p.key_minor { 1i64 } else { 0i64 },
                now
            ],
        )?;
        Ok(())
    }

    pub fn get_audio_profiles(&self) -> std::collections::HashMap<String, AudioProfile> {
        let Ok(conn) = self.conn.lock() else {
            return std::collections::HashMap::new();
        };
        let mut out = std::collections::HashMap::new();
        let Ok(mut stmt) = conn.prepare(
            "SELECT track_id, energy, sub_bass, mid, treble, centroid, bpm, dyn_range, outro_quiet_sec, key_pc, key_minor, updated_at FROM audio_profiles",
        ) else {
            return out;
        };
        if let Ok(rows) = stmt.query_map([], |row| {
            Ok(AudioProfile {
                track_id: row.get(0)?,
                energy: row.get::<_, f64>(1)? as f32,
                sub_bass: row.get::<_, f64>(2)? as f32,
                mid: row.get::<_, f64>(3)? as f32,
                treble: row.get::<_, f64>(4)? as f32,
                centroid: row.get::<_, f64>(5)? as f32,
                bpm: row.get::<_, f64>(6)? as f32,
                dyn_range: row.get::<_, f64>(7)? as f32,
                outro_quiet_sec: row.get::<_, f64>(8)? as f32,
                key_pc: (row.get::<_, i64>(9)?.clamp(0, 255)) as u8,
                key_minor: row.get::<_, i64>(10)? != 0,
                updated_at: row.get(11)?,
            })
        }) {
            for p in rows.flatten() {
                out.insert(p.track_id.clone(), p);
            }
        }
        out
    }

    pub fn get_taste_audio_summary(&self) -> TasteAudioSummary {
        let profiles = self.get_audio_profiles();
        let liked_ids: HashSet<String> = self
            .get_likes()
            .unwrap_or_default()
            .into_iter()
            .map(|t| t.id)
            .collect();
        let mut disliked_ids: HashSet<String> = HashSet::new();
        if let Ok(conn) = self.conn.lock() {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT DISTINCT track_id FROM wave_feedback WHERE action IN ('dislike', 'skip')",
            ) {
                if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) {
                    for id in rows.flatten() {
                        disliked_ids.insert(id);
                    }
                }
            }
        }
        let all: Vec<AudioProfile> = profiles.values().cloned().collect();
        let liked_v: Vec<AudioProfile> = profiles
            .values()
            .filter(|p| liked_ids.contains(&p.track_id))
            .cloned()
            .collect();
        let disliked_v: Vec<AudioProfile> = profiles
            .values()
            .filter(|p| !liked_ids.contains(&p.track_id) && disliked_ids.contains(&p.track_id))
            .cloned()
            .collect();
        let avg = AudioProfile::avg(&all);
        let liked_centroid = AudioProfile::avg(&liked_v).or_else(|| avg.clone());
        let disliked_centroid = AudioProfile::avg(&disliked_v);
        TasteAudioSummary {
            profiled_count: all.len(),
            avg,
            liked_centroid,
            disliked_centroid,
        }
    }

    pub fn get_musicbrainz_cache(&self, track_id: &str) -> Option<crate::models::MusicBrainzMeta> {
        let conn = self.conn.lock().ok()?;
        let mut stmt = conn
            .prepare(
                "SELECT track_id, recording_id, canonical_title, canonical_artist, release_title, release_year, label, isrc, genres_json, updated_at
                 FROM musicbrainz_cache WHERE track_id = ?1 LIMIT 1",
            )
            .ok()?;
        stmt.query_row(params![track_id], |row| {
            let genres_json: String = row.get(8)?;
            let genres: Vec<String> = serde_json::from_str(&genres_json).unwrap_or_default();
            Ok(crate::models::MusicBrainzMeta {
                track_id: row.get(0)?,
                recording_id: row.get(1)?,
                canonical_title: row.get(2)?,
                canonical_artist: row.get(3)?,
                release_title: row.get(4)?,
                release_year: row.get(5)?,
                label: row.get(6)?,
                isrc: row.get(7)?,
                genres,
                updated_at: row.get(9)?,
            })
        })
        .ok()
    }

    pub fn save_musicbrainz_cache(&self, m: &crate::models::MusicBrainzMeta) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        let genres_json = serde_json::to_string(&m.genres).unwrap_or_else(|_| "[]".to_string());
        conn.execute(
            r#"
            INSERT INTO musicbrainz_cache (
                track_id, recording_id, canonical_title, canonical_artist,
                release_title, release_year, label, isrc, genres_json, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(track_id) DO UPDATE SET
                recording_id = excluded.recording_id,
                canonical_title = excluded.canonical_title,
                canonical_artist = excluded.canonical_artist,
                release_title = excluded.release_title,
                release_year = excluded.release_year,
                label = excluded.label,
                isrc = excluded.isrc,
                genres_json = excluded.genres_json,
                updated_at = excluded.updated_at
            "#,
            params![
                m.track_id,
                m.recording_id,
                m.canonical_title,
                m.canonical_artist,
                m.release_title,
                m.release_year,
                m.label,
                m.isrc,
                genres_json,
                now
            ],
        )?;
        Ok(())
    }
}

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    YouTubeMusic,
    SoundCloud,
    Bandcamp,
    Audius,
    VkMusic,
    Local,
}

impl Platform {
    pub fn as_str(&self) -> &'static str {
        match self {
            Platform::YouTubeMusic => "you_tube_music",
            Platform::SoundCloud => "sound_cloud",
            Platform::Bandcamp => "bandcamp",
            Platform::Audius => "audius",
            Platform::VkMusic => "vk_music",
            Platform::Local => "local",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "youtube_music" | "you_tube_music" | "ytmusic" | "yt" => Platform::YouTubeMusic,
            "soundcloud" | "sound_cloud" | "sc" => Platform::SoundCloud,
            "bandcamp" | "bc" => Platform::Bandcamp,
            "audius" => Platform::Audius,
            "vk" | "vk_music" | "vkmusic" => Platform::VkMusic,
            "local" => Platform::Local,
            _ => Platform::SoundCloud,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackSource {
    pub platform: Platform,
    pub id: String,
    pub url: String,
    pub stream_url: Option<String>,
    pub duration_sec: Option<u64>,
    pub bitrate_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub artist_id: Option<String>,
    pub album: Option<String>,
    pub cover_url: Option<String>,
    pub duration_sec: u64,
    #[serde(default)]
    pub playback_count: Option<u64>,
    #[serde(default)]
    pub likes_count: Option<u64>,
    #[serde(default)]
    pub genre: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    pub active_source: TrackSource,
    pub sources: Vec<TrackSource>,
    pub explicit: bool,
    pub is_local: bool,
    pub local_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistSummary {
    pub id: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub followers_count: u64,
    pub track_count: u64,
    pub verified: bool,
    pub city: Option<String>,
    pub permalink_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumSummary {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub cover_url: Option<String>,
    pub track_count: u64,
    pub is_album: bool,
    pub release_date: Option<String>,
    pub permalink_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RichSearchResponse {
    pub top_artist: Option<ArtistSummary>,
    #[serde(default)]
    pub top_artist_tracks: Vec<Track>,
    pub top_track: Option<Track>,
    pub artists: Vec<ArtistSummary>,
    pub albums: Vec<AlbumSummary>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistProfile {
    pub artist: ArtistSummary,
    pub description: Option<String>,
    pub top_tracks: Vec<Track>,
    pub tracks: Vec<Track>,
    pub albums: Vec<AlbumSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumDetail {
    pub album: AlbumSummary,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub cover_url: Option<String>,
    pub created_at: i64,
    pub track_count: usize,
    pub tracks: Vec<Track>,
}

fn default_vibe_style() -> String {
    "mercury".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub download_dir: String,
    pub quality: String,
    pub default_platform: String,
    pub eq_enabled: bool,
    pub eq_preset: String,
    pub eq_bands: [f32; 10],
    pub vibe_enabled: bool,
    pub vibe_intensity: f32,
    #[serde(default = "default_vibe_style")]
    pub vibe_style: String,
    #[serde(default = "default_true")]
    pub vibe_dither: bool,
    #[serde(default)]
    pub vk_token: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            #[cfg(target_os = "android")]
            download_dir: String::new(),
            #[cfg(not(target_os = "android"))]
            download_dir: r"E:\cosmos\downloads".to_string(),
            quality: "128".to_string(),
            default_platform: "sound_cloud".to_string(),
            eq_enabled: true,
            eq_preset: "Flat".to_string(),
            eq_bands: [0.0; 10],
            vibe_enabled: true,
            vibe_intensity: 0.85,
            vibe_style: "mercury".to_string(),
            vibe_dither: true,
            vk_token: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VkStatus {
    pub connected: bool,
    pub user_name: Option<String>,
    pub audio_count: Option<usize>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsResult {
    pub synced_lyrics: Option<String>,
    pub plain_lyrics: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRecord {
    pub id: String,
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub file_path: String,
    pub folder_path: String,
    pub cover_path: Option<String>,
    pub quality: String,
    pub platform: String,
    pub duration_sec: u64,
    pub downloaded_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgressEvent {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub stage: String,
    pub message: String,
    pub progress: f32,
    pub file_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeCollection {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub cover_url: Option<String>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeFeed {
    pub collections: Vec<HomeCollection>,
    pub recent_and_liked: Vec<Track>,
    pub wave_seed_tracks: Vec<Track>,
}

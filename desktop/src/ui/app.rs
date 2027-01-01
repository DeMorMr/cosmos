use crate::audio::AudioEngine;
use crate::backend::db::{AudioProfile, BlockedArtist, LikesInsights, TasteAudioSummary};
use crate::backend::models::{
    AlbumDetail, ArtistProfile, DownloadRecord, HomeFeed, LyricSearchHit, LyricsResult,
    MusicBrainzMeta, Playlist, RichSearchResponse, Track,
};
use crate::backend::providers::{aggregator, importer, metadata, soundcloud};
use crate::backend::AppState;
use crate::cosmos_link;
use crate::discord_rpc::{DiscordEvent, DiscordPresenceData, DiscordRpc};
use crate::updater::{self, UpdateState};
use crate::downloader::{self, DownloadEvent};
use crate::icons;
use crate::images::{hero_url, thumb_url, ImageCache};
use crate::media::{MediaAction, SystemMedia};
use crate::tray::{self, TrayEvent};
use crate::ui::dock::{DockCmd, DockSnapshot, DockWindowView};
use crate::ui::home::render_home;
use crate::ui::import_view::render_import;
use crate::ui::lyrics::render_lyrics_dock;
use crate::ui::player_bar::render_player_bar;
use crate::ui::search::render_search;
use crate::ui::sidebar::render_sidebar;
use crate::ui::theme::{c, BG_BASE, BG_PILL, BG_SIDEBAR, TEXT_SECONDARY};
use crate::ui::transfer_modal::{render_transfer_modal, TransferMode};
use crate::ui::views::{
    render_album, render_analog_modal, render_artist, render_collection, render_downloads,
    render_equalizer, render_history, render_insights, render_library, render_likes,
    render_playlist, render_playlist_picker_modal, render_settings,
};
use crate::vibe::{extract_palette_from_file, vibe_backdrop_bg, VibePalette, VibeStyle};
use gpui::{
    div, point, prelude::*, px, size, AppContext, Bounds, Context, FocusHandle, KeyDownEvent,
    Pixels, Window, WindowBackgroundAppearance, WindowBounds, WindowControlArea, WindowHandle,
    WindowKind, WindowOptions,
};
use parking_lot::Mutex;
use rand::seq::SliceRandom;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Home,
    Search,
    Likes,
    Insights,
    Library,
    Downloads,
    History,
    Equalizer,
    Playlist(String),
    Collection(usize),
    Artist(String),
    Album(String),
    Import,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportPlatform {
    None,
    SoundCloud,
    YandexMusic,
    Spotify,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportDest {
    Likes,
    NewPlaylist,
    ExistingPlaylist(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportKind {
    ScLikes,
    ScPlaylist,
    YmPlaylist,
    YmLikes,
    SpPlaylist,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFieldFocus {
    NewPlaylistName,
    ScUser,
    ScPlaylist,
    YmPlaylist,
    YmToken,
    SpPlaylist,
}

#[derive(Debug, Clone)]
pub enum ImportStatus {
    Idle,
    Busy(String),
    Done {
        message: String,
        open_route: Option<Route>,
    },
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsightsTab {
    Cleanup,
    Cooling,
    Top,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricsTab {
    Lyrics,
    Similar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchTab {
    All,
    Tracks,
    Artists,
    Albums,
    Playlists,
    LyricLines,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsFieldFocus {
    DiscordAppId,
    GithubRepo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchSort {
    Relevance,
    Popular,
    Newest,
    Oldest,
}

/// Lightweight zero-allocation live DSP profiler fed by the existing 60 Hz FFT metrics!
#[derive(Debug, Clone)]
pub struct DspAccumulator {
    pub track_id: String,
    pub samples: u64,
    pub sum_energy: f64,
    pub sum_bass: f64,
    pub sum_mid: f64,
    pub sum_treble: f64,
    pub sum_centroid: f64,
    pub min_e: f32,
    pub max_e: f32,
    pub prev_bass: f32,
    pub last_onset: Option<Instant>,
    pub bpm_sum: f64,
    pub bpm_cnt: u64,
    pub chroma_sum: [f64; 12],
    pub quiet_outro_sec: f32,
    pub smart_fade_fired: bool,
    pub saved: bool,
}

/// Krumhansl-Schmuckler 24-key harmonic profile matcher (reuses audio::estimate_key_from_chroma).
fn estimate_key_from_chroma(chroma: &[f64; 12]) -> (u8, bool) {
    crate::audio::estimate_key_from_chroma(chroma)
}

impl DspAccumulator {
    pub fn new(track_id: String) -> Self {
        Self {
            track_id,
            samples: 0,
            sum_energy: 0.0,
            sum_bass: 0.0,
            sum_mid: 0.0,
            sum_treble: 0.0,
            sum_centroid: 0.0,
            min_e: 1.0,
            max_e: 0.0,
            prev_bass: 0.0,
            last_onset: None,
            bpm_sum: 0.0,
            bpm_cnt: 0,
            chroma_sum: [0.0; 12],
            quiet_outro_sec: 0.0,
            smart_fade_fired: false,
            saved: false,
        }
    }

    pub fn push(&mut self, m: &crate::audio::AudioMetrics, now: Instant) {
        if m.energy < 0.015 {
            return;
        }
        self.samples += 1;
        self.sum_energy += m.energy as f64;
        self.sum_bass += m.sub_bass as f64;
        self.sum_mid += m.mid as f64;
        self.sum_treble += m.treble as f64;
        for i in 0..12 {
            self.chroma_sum[i] += m.chroma[i] as f64 * m.energy as f64;
        }
        // Spectral centroid (brightness) across the 48 log-spaced bars
        let mut num = 0.0f64;
        let mut den = 0.0f64;
        for (i, &v) in m.bars.iter().enumerate() {
            let fv = v as f64;
            num += fv * (i as f64 / 47.0);
            den += fv;
        }
        if den > 1e-4 {
            self.sum_centroid += num / den;
        }
        if m.energy < self.min_e {
            self.min_e = m.energy;
        }
        if m.energy > self.max_e {
            self.max_e = m.energy;
        }
        // Simple kick/onset BPM estimator folded into [70..175]
        let rise = m.sub_bass - self.prev_bass;
        self.prev_bass = m.sub_bass;
        if rise > 0.09 && m.sub_bass > 0.42 {
            if let Some(prev_t) = self.last_onset {
                let dt = now.duration_since(prev_t).as_secs_f64();
                if dt >= 0.28 {
                    let mut bpm = 60.0 / dt;
                    while bpm < 70.0 {
                        bpm *= 2.0;
                    }
                    while bpm > 175.0 {
                        bpm *= 0.5;
                    }
                    if (70.0..=175.0).contains(&bpm) {
                        self.bpm_sum += bpm;
                        self.bpm_cnt += 1;
                    }
                    self.last_onset = Some(now);
                }
            } else {
                self.last_onset = Some(now);
            }
        }
    }

    pub fn build(&self) -> Option<AudioProfile> {
        // Require at least ~10 samples (~2.5s active audio; flushed after ~10s or track end)
        if self.samples < 8 {
            return None;
        }
        let n = self.samples as f64;
        let (key_pc, key_minor) = estimate_key_from_chroma(&self.chroma_sum);
        Some(AudioProfile {
            track_id: self.track_id.clone(),
            energy: (self.sum_energy / n) as f32,
            sub_bass: (self.sum_bass / n) as f32,
            mid: (self.sum_mid / n) as f32,
            treble: (self.sum_treble / n) as f32,
            centroid: (self.sum_centroid / n) as f32,
            bpm: if self.bpm_cnt >= 4 {
                (self.bpm_sum / self.bpm_cnt as f64) as f32
            } else {
                0.0
            },
            dyn_range: (self.max_e - self.min_e).clamp(0.0, 1.0),
            outro_quiet_sec: self.quiet_outro_sec,
            key_pc,
            key_minor,
            updated_at: 0,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatMode {
    Off,
    All,
    One,
}

pub struct CosmosApp {
    pub state: Arc<AppState>,
    pub rt: Arc<tokio::runtime::Runtime>,
    pub audio: Arc<AudioEngine>,
    pub images: ImageCache,
    pub focus_handle: FocusHandle,

    pub route: Route,
    pub nav_history: Vec<Route>,

    // Native D3D11 HLSL real-time shader state (0ms startup, true monitor Hz, zero baking!)
    pub vibe_style: VibeStyle,
    pub vibe_palette: VibePalette,
    pub vibe_phase: f32,
    pub vibe_last_frame: Instant,
    pub vibe_cur_track: [f32; 3],
    pub vibe_cur_lumen: [f32; 3],
    pub vibe_cur_play: f32,
    pub vibe_bass_punch: f32,
    pub vibe_bass_ceil: f32,
    pub vibe_cur_bass: f32,
    pub audio_metrics: crate::audio::AudioMetrics,
    pub waveform_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub vol_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub eq_band_bounds: [Rc<Cell<Bounds<Pixels>>>; 10],

    // Equalizer & Downloads UI state (persisted to SQLite)
    pub eq_enabled: bool,
    pub eq_preset: String,
    pub eq_bands: [f32; 10],
    pub mp3_quality: String,
    pub dl_sort_newest: bool,
    pub smart_fade: bool,
    pub automix_enabled: bool,
    pub automix_seconds: f32,
    pub automix_eq_swap: bool,
    pub automix_key_match: bool,
    pub automix_fired_for_gen: u64,
    pub automix_pending_until: Option<Instant>,
    pub preanalyzed_track_id: Option<String>,
    pub discord_rpc: Arc<DiscordRpc>,
    pub discord_rpc_enabled: bool,
    pub discord_app_id: String,
    pub discord_display_mode: u8,
    pub discord_invite_mode: bool,
    pub pending_seek_after_load: Option<(String, f64)>,
    pub musicbrainz_enabled: bool,
    pub mb_current: Option<MusicBrainzMeta>,
    pub github_repo: String,
    pub update_state: UpdateState,
    pub settings_focus: Option<SettingsFieldFocus>,
    pub audio_profiles: HashMap<String, AudioProfile>,
    pub taste_audio: TasteAudioSummary,
    pub dsp_acc: Option<DspAccumulator>,

    // Native Windows Tray + Floating Mini-Player Dock window
    pub dock_shared: Arc<Mutex<DockSnapshot>>,
    pub dock_window: Option<WindowHandle<DockWindowView>>,
    pub dock_cmd_tx: async_channel::Sender<DockCmd>,

    // Local DB snapshots
    pub likes: Vec<Track>,
    pub likes_view_snapshot: Vec<Track>,
    pub liked_ids: HashSet<String>,
    pub playlists: Vec<Playlist>,
    pub creating_playlist: bool,
    pub new_playlist_name: String,
    pub playlist_picker_track: Option<Track>,
    pub picker_new_pl_name: String,
    pub confirm_delete_playlist: Option<String>,
    pub history: Vec<Track>,
    pub downloads: Vec<DownloadRecord>,
    pub download_map: HashMap<String, PathBuf>,
    pub cover_map: HashMap<String, PathBuf>,
    pub download_progress: HashMap<String, f32>,
    pub download_tx: async_channel::Sender<DownloadEvent>,
    pub stream_url_cache: Arc<Mutex<HashMap<String, (String, Instant)>>>,
    pub blocked_artists: Vec<BlockedArtist>,
    pub insights: LikesInsights,
    pub insights_tab: InsightsTab,

    // Remote data
    pub home_feed: Option<HomeFeed>,
    pub home_loading: bool,

    pub search_query: String,
    pub search_focused: bool,
    pub caret_started_at: Instant,
    pub search_tab: SearchTab,
    pub search_sort: SearchSort,
    pub search_loading: bool,
    pub search_results: Option<RichSearchResponse>,
    pub lyric_search_loading: bool,
    pub lyric_search_hits: Vec<LyricSearchHit>,

    pub artist_loading: bool,
    pub artist_profile: Option<ArtistProfile>,
    pub artist_tracks_more_loading: bool,
    pub artist_albums_more_loading: bool,
    pub artist_playlists_more_loading: bool,
    pub album_loading: bool,
    pub album_detail: Option<AlbumDetail>,

    // Playback queue with Fisher-Yates shuffle bag + LIFO back/forward stacks
    pub queue: Vec<Track>,
    pub current_track: Option<Track>,
    pub current_index: usize,
    pub shuffle: bool,
    pub shuffle_bag: Vec<usize>,
    pub back_stack: Vec<Track>,
    pub forward_stack: Vec<Track>,
    pub repeat_mode: RepeatMode,
    pub my_wave_active: bool,
    pub wave_loading: bool,
    pub last_handled_end_gen: u64,
    pub last_error_skip_gen: u64,

    // Lyrics & similar panel
    pub lyrics_open: bool,
    pub lyrics_tab: LyricsTab,
    pub lyrics_loading: bool,
    pub lyrics_result: Option<LyricsResult>,
    pub similar_loading: bool,
    pub similar_tracks: Vec<Track>,
    pub lyrics_for_id: Option<String>,
    pub lyrics_scroll: gpui::ScrollHandle,
    pub lyrics_panel_scroll: gpui::ScrollHandle,
    pub lyrics_user_scroll_until: Rc<Cell<Option<Instant>>>,
    pub system_media: Option<SystemMedia>,
    pub transfer_modal: Option<TransferMode>,
    pub analog_modal_open: bool,
    pub analog_loading: bool,
    pub analog_source_track: Option<Track>,
    pub analog_candidates: Vec<Track>,
    pub analog_active_mirror_id: Option<String>,
    pub shortcut_status: Option<(bool, String)>,
    pub storage_status: Option<(bool, String)>,
    pub pending_db_path: Option<PathBuf>,

    // Cached Arc<Vec<Track>> snapshots to avoid cloning 1,500+ tracks every frame at 180 Hz
    pub list_arc_cache: std::cell::RefCell<HashMap<String, (u64, Arc<Vec<Track>>)>>,
    pub list_rev: u64,
    // External Import page & first-visit sidebar border state
    pub import_menu_seen: bool,
    pub import_platform: ImportPlatform,
    pub import_dest: ImportDest,
    pub import_focus: Option<ImportFieldFocus>,
    pub import_new_pl_name: String,
    pub import_sc_user: String,
    pub import_sc_pl_url: String,
    pub import_ym_pl_url: String,
    pub import_ym_token: String,
    pub import_sp_pl_url: String,
    pub import_status: ImportStatus,
    pub import_cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub cloned_album_ids: HashSet<String>,
}

impl CosmosApp {
    pub fn new(
        state: Arc<AppState>,
        rt: Arc<tokio::runtime::Runtime>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let saved_settings = state.db.get_settings().unwrap_or_default();
        let initial_cover_dir = if saved_settings.cover_cache_dir.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(saved_settings.cover_cache_dir.trim()))
        };
        let audio = Arc::new(AudioEngine::new());
        let images = ImageCache::new(state.http.clone(), initial_cover_dir);
        let focus_handle = cx.focus_handle();

        let likes = state.db.get_likes().unwrap_or_default();
        let liked_ids: HashSet<String> = likes.iter().map(|t| t.id.clone()).collect();
        let playlists = state.db.get_playlists().unwrap_or_default();
        let history = state.db.get_history(120).unwrap_or_default();
        let downloads = state.db.get_downloads().unwrap_or_default();
        let download_map: HashMap<String, PathBuf> = downloads
            .iter()
            .filter_map(|d| {
                let p = PathBuf::from(&d.file_path);
                if p.exists() {
                    Some((d.track_id.clone(), p))
                } else {
                    None
                }
            })
            .collect();
        let cover_map: HashMap<String, PathBuf> = downloads
            .iter()
            .filter_map(|d| {
                let cp = d.cover_path.as_ref()?;
                let p = PathBuf::from(cp);
                if p.exists() {
                    Some((d.track_id.clone(), p))
                } else {
                    None
                }
            })
            .collect();
        let blocked_artists = state.db.get_blocked_artists();
        let insights = state.db.get_likes_insights();

        let import_menu_seen = state.db.get_kv("import_menu_seen").as_deref() == Some("1");
        audio.set_eq(saved_settings.eq_enabled, saved_settings.eq_bands);
        let saved_style = VibeStyle::from_str(&saved_settings.vibe_style);
        let vibe_palette = VibePalette::default();

        let dock_shared = Arc::new(Mutex::new(DockSnapshot {
            accent_rgb: vibe_palette.track,
            ..Default::default()
        }));
        let (dock_cmd_tx, dock_cmd_rx) = async_channel::bounded::<DockCmd>(16);
        let (download_tx, download_rx) = async_channel::bounded::<DownloadEvent>(128);
        let (tray_tx, tray_rx) = async_channel::bounded::<TrayEvent>(16);
        tray::spawn_tray_icon(tray_tx);

        let (media_tx, media_rx) = async_channel::bounded::<MediaAction>(16);
        let system_media = SystemMedia::attach_to_window(window, media_tx);

        let audio_profiles = state.db.get_audio_profiles();
        let taste_audio = state.db.get_taste_audio_summary();
        let (discord_ev_tx, discord_ev_rx) = async_channel::bounded::<DiscordEvent>(16);
        let discord_rpc = Arc::new(DiscordRpc::new(discord_ev_tx));

        let mut app = Self {
            state,
            rt,
            audio,
            images,
            focus_handle,
            route: Route::Home,
            nav_history: Vec::new(),
            vibe_style: saved_style,
            vibe_palette,
            vibe_phase: 1.0,
            vibe_last_frame: Instant::now(),
            vibe_cur_track: vibe_palette.track,
            vibe_cur_lumen: vibe_palette.lumen,
            vibe_cur_play: 0.0,
            vibe_bass_punch: 0.0,
            vibe_bass_ceil: 0.78,
            vibe_cur_bass: 0.0,
            audio_metrics: crate::audio::AudioMetrics::default(),
            waveform_bounds: Rc::new(Cell::new(Bounds::default())),
            vol_bounds: Rc::new(Cell::new(Bounds::default())),
            eq_band_bounds: std::array::from_fn(|_| Rc::new(Cell::new(Bounds::default()))),
            eq_enabled: saved_settings.eq_enabled,
            eq_preset: saved_settings.eq_preset,
            eq_bands: saved_settings.eq_bands,
            mp3_quality: saved_settings.quality,
            dl_sort_newest: true,
            smart_fade: saved_settings.smart_fade,
            automix_enabled: saved_settings.automix_enabled,
            automix_seconds: saved_settings.automix_seconds.clamp(2.0, 14.0),
            automix_eq_swap: saved_settings.automix_eq_swap,
            automix_key_match: saved_settings.automix_key_match,
            automix_fired_for_gen: 0,
            automix_pending_until: None,
            preanalyzed_track_id: None,
            discord_rpc,
            discord_rpc_enabled: saved_settings.discord_rpc_enabled,
            discord_app_id: saved_settings.discord_app_id,
            discord_display_mode: saved_settings.discord_display_mode,
            discord_invite_mode: saved_settings.discord_invite_mode,
            pending_seek_after_load: None,
            musicbrainz_enabled: saved_settings.musicbrainz_enabled,
            mb_current: None,
            github_repo: if saved_settings.github_repo.trim().is_empty() {
                "imsosha/cosmos".to_string()
            } else {
                saved_settings.github_repo
            },
            update_state: UpdateState::Idle,
            settings_focus: None,
            audio_profiles,
            taste_audio,
            dsp_acc: None,
            dock_shared,
            dock_window: None,
            dock_cmd_tx,
            likes: likes.clone(),
            likes_view_snapshot: likes,
            liked_ids,
            playlists,
            creating_playlist: false,
            new_playlist_name: String::new(),
            playlist_picker_track: None,
            picker_new_pl_name: String::new(),
            confirm_delete_playlist: None,
            history,
            downloads,
            download_map,
            cover_map,
            download_progress: HashMap::new(),
            download_tx,
            stream_url_cache: Arc::new(Mutex::new(HashMap::new())),
            blocked_artists,
            shortcut_status: None,
            storage_status: None,
            pending_db_path: None,
            insights,
            insights_tab: InsightsTab::Cleanup,
            home_feed: None,
            home_loading: true,
            search_query: String::new(),
            search_focused: false,
            caret_started_at: Instant::now(),
            search_tab: SearchTab::All,
            search_sort: SearchSort::Relevance,
            search_loading: false,
            search_results: None,
            lyric_search_loading: false,
            lyric_search_hits: Vec::new(),
            artist_loading: false,
            artist_profile: None,
            artist_tracks_more_loading: false,
            artist_albums_more_loading: false,
            artist_playlists_more_loading: false,
            album_loading: false,
            album_detail: None,
            queue: Vec::new(),
            current_track: None,
            current_index: 0,
            shuffle: false,
            shuffle_bag: Vec::new(),
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            repeat_mode: RepeatMode::Off,
            my_wave_active: false,
            wave_loading: false,
            last_handled_end_gen: 0,
            last_error_skip_gen: 0,
            lyrics_open: false,
            lyrics_tab: LyricsTab::Lyrics,
            lyrics_loading: false,
            lyrics_result: None,
            similar_loading: false,
            similar_tracks: Vec::new(),
            lyrics_for_id: None,
            lyrics_scroll: gpui::ScrollHandle::new(),
            lyrics_panel_scroll: gpui::ScrollHandle::new(),
            lyrics_user_scroll_until: Rc::new(Cell::new(None)),
            system_media,
            transfer_modal: None,
            analog_modal_open: false,
            analog_loading: false,
            analog_source_track: None,
            analog_candidates: Vec::new(),
            analog_active_mirror_id: None,
            import_menu_seen,
            import_platform: ImportPlatform::None,
            import_dest: ImportDest::NewPlaylist,
            import_focus: None,
            import_new_pl_name: String::new(),
            import_sc_user: String::new(),
            import_sc_pl_url: String::new(),
            import_ym_pl_url: String::new(),
            import_ym_token: String::new(),
            import_sp_pl_url: String::new(),
            import_status: ImportStatus::Idle,
            import_cancel: None,
            cloned_album_ids: HashSet::new(),
            list_arc_cache: std::cell::RefCell::new(HashMap::new()),
            list_rev: 1,
        };

        cx.spawn(async move |this, cx| {
            while let Ok(act) = media_rx.recv().await {
                let _ = this.update(cx, |app, cx| match act {
                    MediaAction::Play => {
                        if app.current_track.is_some() {
                            app.audio.resume();
                            cx.notify();
                        }
                    }
                    MediaAction::Pause => {
                        app.audio.pause();
                        cx.notify();
                    }
                    MediaAction::Toggle => app.toggle_play_pause(cx),
                    MediaAction::Next => app.next_track(false, cx),
                    MediaAction::Prev => app.prev_track(cx),
                    MediaAction::Stop => {
                        app.audio.pause();
                        cx.notify();
                    }
                    MediaAction::SeekTo(s) => {
                        app.audio.seek(s);
                        cx.notify();
                    }
                    MediaAction::SeekBy(d) => {
                        let p = (app.audio.snapshot().position_sec + d).max(0.0);
                        app.audio.seek(p);
                        cx.notify();
                    }
                });
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            while let Ok(ev) = discord_ev_rx.recv().await {
                let _ = this.update(cx, |app, cx| match ev {
                    DiscordEvent::Join { track_id, seek_sec } => {
                        app.handle_discord_join(track_id, seek_sec, cx);
                    }
                });
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            while let Ok(ev) = tray_rx.recv().await {
                let _ = this.update(cx, |app, cx| match ev {
                    TrayEvent::ToggleDock => app.toggle_dock_window(cx),
                });
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            while let Ok(cmd) = dock_cmd_rx.recv().await {
                let _ = this.update(cx, |app, cx| match cmd {
                    DockCmd::TogglePlay => app.toggle_play_pause(cx),
                    DockCmd::Next => app.next_track(false, cx),
                    DockCmd::Prev => app.prev_track(cx),
                    DockCmd::ToggleLike => {
                        if let Some(t) = app.current_track.clone() {
                            app.toggle_like(t, cx);
                        }
                    }
                    DockCmd::Seek(sec) => {
                        app.audio.seek(sec);
                        cx.notify();
                    }
                    DockCmd::ExpandMain => {
                        app.close_dock_window(cx);
                        cx.activate(true);
                    }
                    DockCmd::CloseDock => app.close_dock_window(cx),
                    DockCmd::Quit => cx.quit(),
                });
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            while let Ok(ev) = download_rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    if ev.done {
                        app.download_progress.remove(&ev.track_id);
                        if ev.error.is_none() {
                            app.reload_local_db();
                        }
                    } else {
                        app.download_progress.insert(ev.track_id, ev.progress);
                    }
                    cx.notify();
                });
            }
        })
        .detach();

        let mut boot_covers = app.likes.clone();
        boot_covers.extend(app.history.iter().take(60).cloned());
        app.prefetch_covers_for_tracks(boot_covers, cx);
        window.focus(&app.focus_handle, cx);
        app.load_home_feed(cx);
        app.start_playback_loop(cx);
        app.start_ambient_tick_loop(cx);
        app
    }

    fn save_current_settings(&self) {
        if let Ok(mut s) = self.state.db.get_settings() {
            s.vibe_style = self.vibe_style.as_str().to_string();
            s.eq_enabled = self.eq_enabled;
            s.eq_preset = self.eq_preset.clone();
            s.eq_bands = self.eq_bands;
            s.quality = self.mp3_quality.clone();
            s.smart_fade = self.smart_fade;
            s.automix_enabled = self.automix_enabled;
            s.automix_seconds = self.automix_seconds;
            s.automix_eq_swap = self.automix_eq_swap;
            s.automix_key_match = self.automix_key_match;
            s.discord_rpc_enabled = self.discord_rpc_enabled;
            s.discord_app_id = self.discord_app_id.clone();
            s.discord_display_mode = self.discord_display_mode;
            s.discord_invite_mode = self.discord_invite_mode;
            s.musicbrainz_enabled = self.musicbrainz_enabled;
            s.github_repo = self.github_repo.clone();
            s.download_dir = self.state.current_downloads_dir().to_string_lossy().to_string();
            s.cover_cache_dir = self.images.cache_dir().to_string_lossy().to_string();
            let _ = self.state.db.save_settings(&s);
        }
    }

    #[cfg(target_os = "windows")]
    fn pick_folder_windows(title: &str, initial: &std::path::Path) -> Option<PathBuf> {
        use std::os::windows::process::CommandExt;
        let esc = |s: &str| s.replace('\'', "''");
        let init_str = initial.to_string_lossy().to_string();
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms;\n\
             $d = New-Object System.Windows.Forms.FolderBrowserDialog;\n\
             $d.Description = '{title}';\n\
             $d.ShowNewFolderButton = $true;\n\
             if (Test-Path -LiteralPath '{init}') {{ $d.SelectedPath = '{init}' }};\n\
             if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; Write-Output $d.SelectedPath }}",
            title = esc(title),
            init = esc(&init_str),
        );
        let out = std::process::Command::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
            .args(["-NoProfile", "-STA", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(0x08000000)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if chosen.is_empty() {
            None
        } else {
            Some(PathBuf::from(chosen))
        }
    }

    pub fn choose_downloads_dir(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "windows")]
        {
            let initial = self.state.current_downloads_dir();
            let (tx, rx) = async_channel::bounded(1);
            self.rt.spawn(async move {
                let res = tokio::task::spawn_blocking(move || {
                    Self::pick_folder_windows("Выбери папку для музыки (MP3)", &initial)
                })
                .await
                .ok()
                .flatten();
                let _ = tx.send(res).await;
            });
            cx.spawn(async move |this, cx| {
                if let Ok(Some(path)) = rx.recv().await {
                    let _ = this.update(cx, |app, cx| {
                        match app.state.set_downloads_dir(path.clone()) {
                            Ok(()) => {
                                app.save_current_settings();
                                app.storage_status = Some((
                                    true,
                                    format!("Папка музыки обновлена: {}", path.display()),
                                ));
                            }
                            Err(e) => app.storage_status = Some((false, e)),
                        }
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }

    pub fn choose_cover_cache_dir(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "windows")]
        {
            let initial = self.images.cache_dir();
            let (tx, rx) = async_channel::bounded(1);
            self.rt.spawn(async move {
                let res = tokio::task::spawn_blocking(move || {
                    Self::pick_folder_windows("Выбери папку для кэша обложек", &initial)
                })
                .await
                .ok()
                .flatten();
                let _ = tx.send(res).await;
            });
            cx.spawn(async move |this, cx| {
                if let Ok(Some(path)) = rx.recv().await {
                    let _ = this.update(cx, |app, cx| {
                        match app.images.set_cache_dir(path.clone()) {
                            Ok(()) => {
                                app.save_current_settings();
                                app.storage_status = Some((
                                    true,
                                    format!("Кэш обложек перенесён: {}", path.display()),
                                ));
                            }
                            Err(e) => app.storage_status = Some((false, e)),
                        }
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }

    pub fn choose_db_dir(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "windows")]
        {
            let initial = self
                .state
                .db_path
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."));
            let cur_db = self.state.db_path.clone();
            let (tx, rx) = async_channel::bounded(1);
            self.rt.spawn(async move {
                let res = tokio::task::spawn_blocking(move || {
                    Self::pick_folder_windows("Выбери папку для базы данных (cosmos.db)", &initial)
                })
                .await
                .ok()
                .flatten();
                let _ = tx.send(res).await;
            });
            cx.spawn(async move |this, cx| {
                if let Ok(Some(dir)) = rx.recv().await {
                    let _ = this.update(cx, |app, cx| {
                        match crate::backend::save_db_location_override(&dir) {
                            Ok(target_db) => {
                                // Copy current DB safely only if target doesn't already have one
                                if !target_db.exists() && cur_db.exists() {
                                    let _ = std::fs::copy(&cur_db, &target_db);
                                }
                                app.pending_db_path = Some(target_db.clone());
                                app.storage_status = Some((
                                    true,
                                    format!(
                                        "База переключена на {} — перезапусти Cosmos",
                                        target_db.display()
                                    ),
                                ));
                            }
                            Err(e) => app.storage_status = Some((false, e)),
                        }
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }

    pub fn toggle_smart_fade(&mut self, cx: &mut Context<Self>) {
        self.smart_fade = !self.smart_fade;
        self.save_current_settings();
        cx.notify();
    }

    pub fn toggle_automix(&mut self, cx: &mut Context<Self>) {
        self.automix_enabled = !self.automix_enabled;
        self.save_current_settings();
        cx.notify();
    }

    pub fn set_automix_seconds(&mut self, secs: f32, cx: &mut Context<Self>) {
        self.automix_seconds = secs.clamp(2.0, 14.0);
        self.save_current_settings();
        cx.notify();
    }

    pub fn toggle_automix_eq_swap(&mut self, cx: &mut Context<Self>) {
        self.automix_eq_swap = !self.automix_eq_swap;
        self.save_current_settings();
        cx.notify();
    }

    pub fn toggle_automix_key_match(&mut self, cx: &mut Context<Self>) {
        self.automix_key_match = !self.automix_key_match;
        self.save_current_settings();
        cx.notify();
    }

    pub fn toggle_discord_rpc(&mut self, cx: &mut Context<Self>) {
        self.discord_rpc_enabled = !self.discord_rpc_enabled;
        self.save_current_settings();
        self.sync_discord_presence();
        cx.notify();
    }

    pub fn set_discord_display_mode(&mut self, mode: u8, cx: &mut Context<Self>) {
        self.discord_display_mode = mode.min(2);
        self.save_current_settings();
        self.sync_discord_presence();
        cx.notify();
    }

    pub fn toggle_discord_invite_mode(&mut self, cx: &mut Context<Self>) {
        self.discord_invite_mode = !self.discord_invite_mode;
        self.save_current_settings();
        self.sync_discord_presence();
        cx.notify();
    }

    pub fn handle_discord_join(
        &mut self,
        track_id: String,
        seek_sec: f64,
        cx: &mut Context<Self>,
    ) {
        // Fast path: check already-loaded local collections first
        let cached = self
            .current_track
            .iter()
            .chain(self.likes.iter())
            .chain(self.history.iter())
            .chain(self.playlists.iter().flat_map(|p| p.tracks.iter()))
            .find(|t| t.id == track_id)
            .cloned();

        if let Some(track) = cached {
            self.start_track_audio(track.clone(), cx);
            self.pending_seek_after_load = Some((track.id, seek_sec));
            cx.activate(true);
            cx.notify();
            return;
        }

        let http = self.state.http.clone();
        let rt = self.rt.clone();
        let tid = track_id.clone();
        cx.spawn(async move |this, cx| {
            let fetched = rt
                .spawn(async move {
                    let mut v = soundcloud::fetch_tracks_by_ids(&http, &[tid]).await;
                    v.pop()
                })
                .await
                .ok()
                .flatten();
            if let Some(track) = fetched {
                let _ = this.update(cx, |app, cx| {
                    app.queue = vec![track.clone()];
                    app.current_index = 0;
                    app.start_track_audio(track.clone(), cx);
                    app.pending_seek_after_load = Some((track.id, seek_sec));
                    cx.activate(true);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn toggle_musicbrainz(&mut self, cx: &mut Context<Self>) {
        self.musicbrainz_enabled = !self.musicbrainz_enabled;
        self.save_current_settings();
        if self.musicbrainz_enabled {
            if let Some(t) = self.current_track.clone() {
                self.enrich_track_musicbrainz(t, cx);
            }
        }
        cx.notify();
    }

    pub fn sync_discord_presence(&self) {
        let snap = self.audio.snapshot();
        // Skip transient `is_loading` state so track switches don't double-send `play=false` -> `play=true`!
        if self.current_track.is_some() && snap.is_loading && self.discord_rpc_enabled {
            return;
        }
        let album_line = self
            .mb_current
            .as_ref()
            .filter(|m| {
                self.current_track
                    .as_ref()
                    .map(|t| t.id == m.track_id)
                    .unwrap_or(false)
            })
            .and_then(|m| match (m.release_title.as_deref(), m.release_year.as_deref()) {
                (Some(r), Some(y)) => Some(format!("{} · {}", r, y)),
                (Some(r), None) => Some(r.to_string()),
                (None, Some(y)) => Some(format!("Релиз {}", y)),
                _ => None,
            })
            .or_else(|| {
                self.current_track
                    .as_ref()
                    .and_then(|t| t.album.clone())
            });
        let bpm = self
            .current_track
            .as_ref()
            .and_then(|t| self.audio_profiles.get(&t.id))
            .map(|p| p.bpm)
            .filter(|b| *b >= 55.0);
        let dur = if snap.duration_sec > 0.0 {
            snap.duration_sec
        } else {
            self.current_track
                .as_ref()
                .map(|t| t.duration_sec as f64)
                .unwrap_or(0.0)
        };
        let cover_url = self
            .current_track
            .as_ref()
            .and_then(|t| t.cover_url.as_deref())
            .map(hero_url);
        let track_url = self
            .current_track
            .as_ref()
            .map(|t| t.active_source.url.clone())
            .filter(|u| u.starts_with("https://"));

        self.discord_rpc.update(DiscordPresenceData {
            enabled: self.discord_rpc_enabled,
            app_id: self.discord_app_id.clone(),
            display_mode: self.discord_display_mode,
            invite_mode: self.discord_invite_mode,
            track_id: self.current_track.as_ref().map(|t| t.id.clone()),
            title: self.current_track.as_ref().map(|t| t.title.clone()),
            artist: self.current_track.as_ref().map(|t| t.artist.clone()),
            album_line,
            cover_url,
            track_url,
            position_sec: snap.position_sec,
            duration_sec: dur,
            is_playing: snap.is_playing,
            bpm,
            is_automix: snap.is_automixing,
        });
    }

    pub fn enrich_track_musicbrainz(&mut self, track: Track, cx: &mut Context<Self>) {
        if !self.musicbrainz_enabled || track.is_local {
            return;
        }
        if let Some(cached) = self.state.db.get_musicbrainz_cache(&track.id) {
            if self
                .current_track
                .as_ref()
                .map(|t| t.id == cached.track_id)
                .unwrap_or(false)
            {
                self.mb_current = Some(cached);
                self.sync_discord_presence();
                cx.notify();
            }
            return;
        }
        let tid = track.id.clone();
        let art = track.artist.clone();
        let ttl = track.title.clone();
        let st = self.state.clone();
        let (tx, rx) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let meta = metadata::fetch_musicbrainz_meta(&st.http, &tid, &art, &ttl).await;
            if let Some(ref m) = meta {
                let _ = st.db.save_musicbrainz_cache(m);
            }
            let _ = tx.send(meta).await;
        });
        let tid_check = track.id;
        cx.spawn(async move |this, cx| {
            if let Ok(Some(meta)) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    if app
                        .current_track
                        .as_ref()
                        .map(|t| t.id == tid_check)
                        .unwrap_or(false)
                    {
                        app.mb_current = Some(meta);
                        app.sync_discord_presence();
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn check_github_update(&mut self, cx: &mut Context<Self>) {
        let repo = self.github_repo.trim().to_string();
        if repo.is_empty() {
            self.update_state = UpdateState::Error("Сначала введи репозиторий owner/repo".to_string());
            cx.notify();
            return;
        }
        self.save_current_settings();
        self.update_state = UpdateState::Checking;
        let http = self.state.http.clone();
        let (tx, rx) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let res = updater::check_latest_release(&http, &repo).await;
            let _ = tx.send(res).await;
        });
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.update_state = match res {
                        Ok(rel) if rel.is_newer => UpdateState::Available(rel),
                        Ok(rel) => UpdateState::UpToDate(rel.version),
                        Err(e) => UpdateState::Error(e),
                    };
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub fn install_github_update(&mut self, rel: updater::ReleaseInfo, cx: &mut Context<Self>) {
        let version = rel.version.clone();
        self.update_state = UpdateState::Downloading {
            version: version.clone(),
            progress: 0.02,
        };
        let http = self.state.http.clone();
        let (prog_tx, prog_rx) = async_channel::bounded::<f32>(32);
        let (done_tx, done_rx) = async_channel::bounded::<Result<(), String>>(1);
        self.rt.spawn(async move {
            let res = updater::download_and_install_exe(&http, &rel, prog_tx).await;
            let _ = done_tx.send(res).await;
        });
        let ver_p = version.clone();
        cx.spawn(async move |this, cx| {
            while let Ok(p) = prog_rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.update_state = UpdateState::Downloading {
                        version: ver_p.clone(),
                        progress: p,
                    };
                    cx.notify();
                });
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            if let Ok(res) = done_rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    match res {
                        Ok(()) => {
                            app.update_state = UpdateState::Installing(version.clone());
                            cx.notify();
                            cx.quit();
                        }
                        Err(e) => {
                            app.update_state = UpdateState::Error(e);
                            cx.notify();
                        }
                    }
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub fn find_and_play_by_query(&mut self, query: String, cx: &mut Context<Self>) {
        let state = self.state.clone();
        let (tx, rx) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let res = aggregator::search_rich(&state, &query).await;
            let _ = tx.send(res).await;
        });
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    if let Some(first) = res.tracks.first().cloned() {
                        app.play_from_queue(first, res.tracks, false, cx);
                    }
                });
            }
        })
        .detach();
    }

    fn flush_dsp_profile(&mut self, force: bool) {
        let Some(acc) = self.dsp_acc.as_mut() else {
            return;
        };
        if acc.saved && !force {
            return;
        }
        if !force && acc.samples < 40 {
            return;
        }
        let Some(prof) = acc.build() else {
            return;
        };
        acc.saved = true;
        self.audio_profiles.insert(prof.track_id.clone(), prof.clone());
        let st = self.state.clone();
        self.rt.spawn(async move {
            let _ = tokio::task::spawn_blocking(move || {
                let _ = st.db.upsert_audio_profile(&prof);
            })
            .await;
        });
    }

    pub fn toggle_eq_enabled(&mut self, cx: &mut Context<Self>) {
        self.eq_enabled = !self.eq_enabled;
        self.audio.set_eq(self.eq_enabled, self.eq_bands);
        self.save_current_settings();
        cx.notify();
    }

    pub fn select_eq_preset(&mut self, name: &str, bands: [f32; 10], cx: &mut Context<Self>) {
        self.eq_preset = name.to_string();
        self.eq_bands = bands;
        self.audio.set_eq(self.eq_enabled, self.eq_bands);
        self.save_current_settings();
        cx.notify();
    }

    pub fn set_eq_band(&mut self, idx: usize, val: f32, cx: &mut Context<Self>) {
        if idx < 10 {
            let snapped = (val.clamp(-24.0, 12.0) * 2.0).round() * 0.5;
            self.eq_bands[idx] = snapped;
            self.eq_preset = "Custom".to_string();
            self.audio.set_eq(self.eq_enabled, self.eq_bands);
            self.save_current_settings();
            cx.notify();
        }
    }

    pub fn set_eq_band_live(&mut self, idx: usize, val: f32, cx: &mut Context<Self>) {
        if idx < 10 {
            let snapped = (val.clamp(-24.0, 12.0) * 2.0).round() * 0.5;
            if (self.eq_bands[idx] - snapped).abs() < 0.01 {
                return;
            }
            self.eq_bands[idx] = snapped;
            self.eq_preset = "Custom".to_string();
            self.audio.set_eq(self.eq_enabled, self.eq_bands);
            cx.notify();
        }
    }

    pub fn commit_eq_settings(&mut self) {
        self.save_current_settings();
    }

    pub fn set_mp3_quality(&mut self, q: &str, cx: &mut Context<Self>) {
        self.mp3_quality = q.to_string();
        self.save_current_settings();
        cx.notify();
    }

    pub fn toggle_dock_window(&mut self, cx: &mut Context<Self>) {
        if self.dock_window.is_some() {
            self.close_dock_window(cx);
            return;
        }
        if let Some(t) = self.current_track.clone() {
            if self.lyrics_for_id.as_deref() != Some(t.id.as_str()) {
                self.load_lyrics_and_similar(t, cx);
            }
        }
        self.sync_dock_snapshot();
        let shared = self.dock_shared.clone();
        let audio = self.audio.clone();
        let tx = self.dock_cmd_tx.clone();
        let display_size = cx
            .primary_display()
            .map(|d| d.bounds().size)
            .unwrap_or(size(px(1920.), px(1080.)));
        let w = px(272.);
        let h = px(272.);
        let bounds = Bounds::new(
            point(display_size.width - w - px(12.), display_size.height - h - px(58.)),
            size(w, h),
        );
        cx.spawn(async move |this, cx| {
            if let Ok(handle) = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    kind: WindowKind::PopUp,
                    window_background: WindowBackgroundAppearance::Transparent,
                    is_resizable: false,
                    is_minimizable: false,
                    titlebar: None,
                    ..Default::default()
                },
                move |window, cx| {
                    tray::configure_clean_window(window);
                    cx.new(|cx| DockWindowView::new(shared, audio, tx, cx))
                },
            )
            .await
            {
                let _ = this.update(cx, |app, cx| {
                    app.dock_window = Some(handle);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn close_dock_window(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.dock_window.take() {
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
            cx.notify();
        }
    }

    fn sync_dock_snapshot(&self) {
        if self.dock_window.is_none() {
            return;
        }
        let mut s = self.dock_shared.lock();
        if let Some(t) = &self.current_track {
            let track_changed = s.title.as_deref() != Some(t.title.as_str())
                || s.artist.as_deref() != Some(t.artist.as_str());
            if track_changed {
                s.title = Some(t.title.clone());
                s.artist = Some(t.artist.clone());
                s.cover_path = t
                    .cover_url
                    .as_deref()
                    .map(thumb_url)
                    .and_then(|u| self.images.path_if_cached(&u));
                s.synced_lyrics = self
                    .lyrics_result
                    .as_ref()
                    .and_then(|l| l.synced_lyrics.clone());
            } else if s.synced_lyrics.is_none() {
                if let Some(lrc) = self
                    .lyrics_result
                    .as_ref()
                    .and_then(|l| l.synced_lyrics.clone())
                {
                    s.synced_lyrics = Some(lrc);
                }
            }
            s.liked = self.is_liked(&t.id);
        } else if s.title.is_some() {
            s.title = None;
            s.artist = None;
            s.cover_path = None;
            s.liked = false;
            s.synced_lyrics = None;
        }
        s.accent_rgb = self.vibe_palette.track;
    }

    pub fn set_vibe_style(
        &mut self,
        style: VibeStyle,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.vibe_style = style;
        self.save_current_settings();
        cx.notify();
    }

    fn update_palette_from_cover(&mut self, cover_url: Option<&str>, cx: &mut Context<Self>) {
        let Some(u) = cover_url.map(thumb_url) else {
            return;
        };
        let Some(path) = self.images.path_if_cached(&u) else {
            return;
        };
        let (tx, rx) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let pal = tokio::task::spawn_blocking(move || extract_palette_from_file(&path))
                .await
                .ok()
                .flatten();
            let _ = tx.send(pal).await;
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Some(pal)) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.vibe_palette = pal;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn download_track(&mut self, track: Track, cx: &mut Context<Self>) {
        if track.is_local
            || self.local_path_for_track(&track.id).is_some()
            || self.download_progress.contains_key(&track.id)
        {
            return;
        }
        let tid = track.id.clone();
        self.download_progress.insert(tid.clone(), 0.05);
        let state = self.state.clone();
        let quality = self.mp3_quality.clone();
        let tx = self.download_tx.clone();
        self.rt.spawn(async move {
            let res = downloader::download_track_to_mp3(state, track, quality, tx.clone()).await;
            let _ = tx
                .send(DownloadEvent {
                    track_id: tid,
                    progress: 1.0,
                    done: true,
                    error: res.err(),
                })
                .await;
        });
        cx.notify();
    }

    pub fn download_all_tracks(&mut self, tracks: Vec<Track>, cx: &mut Context<Self>) {
        let pending: Vec<Track> = tracks
            .into_iter()
            .filter(|t| {
                !t.is_local
                    && self.local_path_for_track(&t.id).is_none()
                    && !self.download_progress.contains_key(&t.id)
            })
            .collect();
        if pending.is_empty() {
            return;
        }
        for t in &pending {
            self.download_progress.insert(t.id.clone(), 0.04);
        }
        let state = self.state.clone();
        let quality = self.mp3_quality.clone();
        let tx = self.download_tx.clone();
        let sem = Arc::new(tokio::sync::Semaphore::new(2));
        self.rt.spawn(async move {
            let mut tasks = Vec::new();
            for track in pending {
                let s = state.clone();
                let q = quality.clone();
                let txc = tx.clone();
                let permit_sem = sem.clone();
                tasks.push(tokio::spawn(async move {
                    let _permit = permit_sem.acquire_owned().await;
                    let tid = track.id.clone();
                    let res = downloader::download_track_to_mp3(s, track, q, txc.clone()).await;
                    let _ = txc
                        .send(DownloadEvent {
                            track_id: tid,
                            progress: 1.0,
                            done: true,
                            error: res.err(),
                        })
                        .await;
                }));
            }
            for task in tasks {
                let _ = task.await;
            }
        });
        cx.notify();
    }

    pub fn is_liked(&self, track_id: &str) -> bool {
        self.liked_ids.contains(track_id)
    }

    pub fn local_path_for_track(&self, track_id: &str) -> Option<PathBuf> {
        self.download_map.get(track_id).cloned()
    }

    pub fn cover_path_for_track(&self, track: &Track) -> Option<PathBuf> {
        if let Some(u) = track.cover_url.as_deref() {
            if let Some(p) = self.images.path_if_cached(&thumb_url(u)) {
                return Some(p);
            }
        }
        self.cover_map.get(&track.id).cloned()
    }

    /// Returns a cached `Arc<Vec<Track>>` so `render()` at 180 Hz never clones 1,500+ Track structs.
    pub fn tracks_arc(&self, key: &str, tracks: &[Track]) -> Arc<Vec<Track>> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.list_rev.hash(&mut h);
        tracks.len().hash(&mut h);
        if let Some(first) = tracks.first() {
            first.id.hash(&mut h);
        }
        if let Some(mid) = tracks.get(tracks.len() / 2) {
            mid.id.hash(&mut h);
        }
        if let Some(last) = tracks.last() {
            last.id.hash(&mut h);
        }
        let fp = h.finish();
        if let Some((cached_fp, arc)) = self.list_arc_cache.borrow().get(key) {
            if *cached_fp == fp {
                return Arc::clone(arc);
            }
        }
        let arc = Arc::new(tracks.to_vec());
        let mut cache = self.list_arc_cache.borrow_mut();
        if cache.len() > 48 {
            cache.clear();
        }
        cache.insert(key.to_string(), (fp, Arc::clone(&arc)));
        arc
    }

    fn reload_local_db(&mut self) {
        self.list_rev = self.list_rev.wrapping_add(1);
        self.likes = self.state.db.get_likes().unwrap_or_default();
        self.liked_ids = self.likes.iter().map(|t| t.id.clone()).collect();
        self.playlists = self.state.db.get_playlists().unwrap_or_default();
        self.history = self.state.db.get_history(120).unwrap_or_default();
        self.downloads = self.state.db.get_downloads().unwrap_or_default();
        self.download_map = self
            .downloads
            .iter()
            .filter_map(|d| {
                let p = PathBuf::from(&d.file_path);
                if p.exists() {
                    Some((d.track_id.clone(), p))
                } else {
                    None
                }
            })
            .collect();
        self.cover_map = self
            .downloads
            .iter()
            .filter_map(|d| {
                let cp = d.cover_path.as_ref()?;
                let p = PathBuf::from(cp);
                if p.exists() {
                    Some((d.track_id.clone(), p))
                } else {
                    None
                }
            })
            .collect();
        self.blocked_artists = self.state.db.get_blocked_artists();
        self.insights = self.state.db.get_likes_insights();
    }

    pub fn confirm_create_playlist(&mut self, cx: &mut Context<Self>) {
        let name = self.new_playlist_name.trim().to_string();
        if !name.is_empty() {
            let _ = self.state.db.create_playlist(&name, None);
            self.playlists = self.state.db.get_playlists().unwrap_or_default();
            self.list_rev = self.list_rev.wrapping_add(1);
        }
        self.new_playlist_name.clear();
        self.creating_playlist = false;
        cx.notify();
    }

    pub fn open_playlist_picker(&mut self, track: Track, cx: &mut Context<Self>) {
        self.playlists = self.state.db.get_playlists().unwrap_or_default();
        self.playlist_picker_track = Some(track);
        self.picker_new_pl_name.clear();
        cx.notify();
    }

    pub fn close_playlist_picker(&mut self, cx: &mut Context<Self>) {
        self.playlist_picker_track = None;
        self.picker_new_pl_name.clear();
        cx.notify();
    }

    pub fn toggle_track_in_playlist(
        &mut self,
        playlist_id: String,
        track: Track,
        cx: &mut Context<Self>,
    ) {
        let already_in = self
            .playlists
            .iter()
            .find(|p| p.id == playlist_id)
            .map(|p| p.tracks.iter().any(|t| t.id == track.id))
            .unwrap_or(false);
        if already_in {
            let _ = self
                .state
                .db
                .remove_from_playlist(&playlist_id, &track.id);
        } else {
            let _ = self.state.db.add_to_playlist(&playlist_id, &track);
        }
        self.playlists = self.state.db.get_playlists().unwrap_or_default();
        self.list_rev = self.list_rev.wrapping_add(1);
        cx.notify();
    }

    pub fn create_playlist_and_add_picker_track(&mut self, cx: &mut Context<Self>) {
        let name = self.picker_new_pl_name.trim().to_string();
        if name.is_empty() {
            return;
        }
        if let Ok(pl) = self.state.db.create_playlist(&name, None) {
            if let Some(track) = self.playlist_picker_track.clone() {
                let _ = self.state.db.add_to_playlist(&pl.id, &track);
            }
            self.playlists = self.state.db.get_playlists().unwrap_or_default();
        }
        self.picker_new_pl_name.clear();
        cx.notify();
    }

    pub fn remove_track_from_playlist(
        &mut self,
        playlist_id: String,
        track_id: String,
        cx: &mut Context<Self>,
    ) {
        let _ = self
            .state
            .db
            .remove_from_playlist(&playlist_id, &track_id);
        self.playlists = self.state.db.get_playlists().unwrap_or_default();
        self.list_rev = self.list_rev.wrapping_add(1);
        cx.notify();
    }

    pub fn clone_album_to_playlist(&mut self, alb: AlbumDetail, cx: &mut Context<Self>) {
        if alb.tracks.is_empty() || self.cloned_album_ids.contains(&alb.album.id) {
            return;
        }
        let name = if alb.album.title.trim().is_empty() {
            "Сохранённый плейлист".to_string()
        } else {
            alb.album.title.clone()
        };
        if let Ok(pl) = self.state.db.create_playlist(&name, Some(&alb.album.artist)) {
            for t in &alb.tracks {
                let _ = self.state.db.add_to_playlist(&pl.id, t);
            }
            self.cloned_album_ids.insert(alb.album.id.clone());
            self.playlists = self.state.db.get_playlists().unwrap_or_default();
            self.list_rev = self.list_rev.wrapping_add(1);
        }
        cx.notify();
    }

    pub fn focus_import_field(
        &mut self,
        field: ImportFieldFocus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_none = self.import_focus.is_none();
        self.import_focus = Some(field);
        self.caret_started_at = Instant::now();
        window.focus(&self.focus_handle, cx);
        if was_none {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(530))
                        .await;
                    let keep = this.update(cx, |app, cx| {
                        if app.route != Route::Import || app.import_focus.is_none() {
                            return false;
                        }
                        cx.notify();
                        true
                    });
                    match keep {
                        Ok(true) => {}
                        _ => break,
                    }
                }
            })
            .detach();
        }
        cx.notify();
    }

    pub fn set_import_field_text(
        &mut self,
        field: ImportFieldFocus,
        text: String,
        cx: &mut Context<Self>,
    ) {
        let cleaned = match field {
            ImportFieldFocus::YmToken => importer::extract_yandex_oauth_token(&text),
            _ => text.trim().to_string(),
        };
        match field {
            ImportFieldFocus::NewPlaylistName => self.import_new_pl_name = cleaned,
            ImportFieldFocus::ScUser => self.import_sc_user = cleaned,
            ImportFieldFocus::ScPlaylist => self.import_sc_pl_url = cleaned,
            ImportFieldFocus::YmPlaylist => self.import_ym_pl_url = cleaned,
            ImportFieldFocus::YmToken => self.import_ym_token = cleaned,
            ImportFieldFocus::SpPlaylist => self.import_sp_pl_url = cleaned,
        }
        self.import_focus = Some(field);
        cx.notify();
    }

    pub fn cancel_external_import(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = &self.import_cancel {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.import_status = ImportStatus::Busy("Останавливаем и сохраняем найденное...".to_string());
        cx.notify();
    }

    pub fn start_external_import(&mut self, kind: ImportKind, cx: &mut Context<Self>) {
        if matches!(self.import_status, ImportStatus::Busy(_)) {
            return;
        }
        let input = match kind {
            ImportKind::ScLikes => self.import_sc_user.trim().to_string(),
            ImportKind::ScPlaylist => self.import_sc_pl_url.trim().to_string(),
            ImportKind::YmPlaylist => self.import_ym_pl_url.trim().to_string(),
            ImportKind::YmLikes => importer::extract_yandex_oauth_token(&self.import_ym_token),
            ImportKind::SpPlaylist => self.import_sp_pl_url.trim().to_string(),
        };
        if input.is_empty() {
            self.import_status = ImportStatus::Error("Сначала заполни поле выше".to_string());
            cx.notify();
            return;
        }
        if matches!(kind, ImportKind::YmLikes) {
            self.import_ym_token.clear();
        }

        let dest = self.import_dest.clone();
        let custom_pl_name = self.import_new_pl_name.trim().to_string();
        let busy_msg = match kind {
            ImportKind::ScLikes => "Загружаем лайки SoundCloud...".to_string(),
            ImportKind::ScPlaylist => "Загружаем плейлист SoundCloud...".to_string(),
            ImportKind::YmPlaylist => "Загружаем плейлист Яндекс Музыки...".to_string(),
            ImportKind::YmLikes => "Загружаем список «Мне нравится» Яндекс Музыки...".to_string(),
            ImportKind::SpPlaylist => "Загружаем плейлист Spotify...".to_string(),
        };
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.import_cancel = Some(Arc::clone(&cancel));
        self.import_status = ImportStatus::Busy(busy_msg);
        cx.notify();

        let state = self.state.clone();
        let (prog_tx, prog_rx) = async_channel::bounded::<String>(64);
        let (tx, rx) = async_channel::bounded::<Result<(String, Option<Route>), String>>(1);

        let prog_tx_p = prog_tx.clone();
        let on_progress = Arc::new(move |done: usize, total: usize, found: usize| {
            let _ = prog_tx_p.try_send(format!(
                "Поиск в SoundCloud: {} / {} (найдено {})...",
                done, total, found
            ));
        });
        let prog_tx_s = prog_tx.clone();
        let on_stage = Arc::new(move |msg: String| {
            let _ = prog_tx_s.try_send(msg);
        });

        self.rt.spawn(async move {
            let res = match kind {
                ImportKind::ScLikes => importer::import_soundcloud_likes(&state.http, &input).await,
                ImportKind::ScPlaylist => {
                    importer::import_soundcloud_playlist(&state.http, &input).await
                }
                ImportKind::YmPlaylist => {
                    importer::import_yandex_playlist(&state.http, &input, cancel, on_progress).await
                }
                ImportKind::YmLikes => {
                    importer::import_yandex_likes(
                        &state.http,
                        &input,
                        cancel,
                        on_progress,
                        on_stage,
                    )
                    .await
                }
                ImportKind::SpPlaylist => {
                    importer::import_spotify_playlist(&state.http, &input, cancel, on_progress).await
                }
            };
            drop(prog_tx);
            let out = match res {
                Err(e) => Err(e),
                Ok(imp) => {
                    let matched = imp.tracks.len();
                    let total = imp.total_source;
                    let note = if imp.cancelled { " (остановлено)" } else { "" };
                    match dest {
                        ImportDest::Likes => {
                            for t in &imp.tracks {
                                let _ = state.db.add_like(t);
                            }
                            Ok((
                                format!(
                                    "Добавлено {} из {} треков в «Любимые»{}",
                                    matched, total, note
                                ),
                                Some(Route::Likes),
                            ))
                        }
                        ImportDest::NewPlaylist => {
                            let pl_name = if custom_pl_name.is_empty() {
                                imp.title.clone()
                            } else {
                                custom_pl_name.clone()
                            };
                            match state.db.create_playlist(&pl_name, None) {
                                Ok(pl) => {
                                    for t in &imp.tracks {
                                        let _ = state.db.add_to_playlist(&pl.id, t);
                                    }
                                    Ok((
                                        format!(
                                            "Сохранено {} из {} треков в «{}»{}",
                                            matched, total, pl_name, note
                                        ),
                                        Some(Route::Playlist(pl.id)),
                                    ))
                                }
                                Err(e) => Err(format!("Ошибка создания плейлиста: {}", e)),
                            }
                        }
                        ImportDest::ExistingPlaylist(pid) => {
                            for t in &imp.tracks {
                                let _ = state.db.add_to_playlist(&pid, t);
                            }
                            Ok((
                                format!(
                                    "Добавлено {} из {} треков в плейлист{}",
                                    matched, total, note
                                ),
                                Some(Route::Playlist(pid)),
                            ))
                        }
                    }
                }
            };
            let _ = tx.send(out).await;
        });

        cx.spawn(async move |this, cx| {
            while let Ok(msg) = prog_rx.recv().await {
                let keep = this.update(cx, |app, cx| {
                    if matches!(app.import_status, ImportStatus::Busy(_)) {
                        app.import_status = ImportStatus::Busy(msg);
                        cx.notify();
                    }
                });
                if keep.is_err() {
                    break;
                }
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            if let Ok(result) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.import_cancel = None;
                    match result {
                        Ok((message, open_route)) => {
                            app.reload_local_db();
                            app.import_status = ImportStatus::Done {
                                message,
                                open_route,
                            };
                        }
                        Err(err) => {
                            app.import_status = ImportStatus::Error(err);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn arm_or_confirm_delete_playlist(
        &mut self,
        playlist_id: String,
        cx: &mut Context<Self>,
    ) {
        if self.confirm_delete_playlist.as_deref() == Some(playlist_id.as_str()) {
            let _ = self.state.db.delete_playlist(&playlist_id);
            self.confirm_delete_playlist = None;
            self.playlists = self.state.db.get_playlists().unwrap_or_default();
            self.list_rev = self.list_rev.wrapping_add(1);
            self.navigate(Route::Library, cx);
        } else {
            self.confirm_delete_playlist = Some(playlist_id);
            cx.notify();
        }
    }

    /// Smart UI/shader tick: 30 Hz while playing (smooth timeline, timer & FFT shader),
    /// 20 Hz when paused & untouched. Interactions (scroll, hover, click, drag) still repaint
    /// immediately at full native 180 Hz via GPUI event handling.
    fn start_ambient_tick_loop(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                let playing = this
                    .read_with(cx, |app, _| app.audio.snapshot().is_playing)
                    .unwrap_or(false);
                let interval_ms = if playing { 33 } else { 50 };
                cx.background_executor()
                    .timer(Duration::from_millis(interval_ms))
                    .await;
                let ok = this.update(cx, |_app, cx| {
                    cx.notify();
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn start_playback_loop(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                // Lightweight 250ms poll ONLY triggers redraws while audio is actively playing/loading!
                // When idle: 0 cx.notify() calls -> instant 0ms clicks & 144Hz window dragging!
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;

                let keep_going = this.update(cx, |app, cx| {
                    let snap = app.audio.snapshot();
                    if let Some((target_id, seek_sec)) = app.pending_seek_after_load.clone() {
                        if app.current_track.as_ref().map(|t| t.id.as_str()) == Some(target_id.as_str()) {
                            if snap.error_msg.is_some() {
                                app.pending_seek_after_load = None;
                            } else if !snap.is_loading && snap.duration_sec > 1.0 {
                                let clamped = seek_sec.clamp(0.0, (snap.duration_sec - 1.5).max(0.0));
                                app.audio.seek(clamped);
                                app.pending_seek_after_load = None;
                            }
                        } else {
                            app.pending_seek_after_load = None;
                        }
                    }
                    app.sync_dock_snapshot();
                    app.sync_discord_presence();

                    if let (Some(sm), Some(t)) =
                        (app.system_media.as_mut(), app.current_track.as_ref())
                    {
                        let dur = if snap.duration_sec > 0.0 {
                            snap.duration_sec
                        } else {
                            t.duration_sec as f64
                        };
                        sm.update(
                            &t.title,
                            &t.artist,
                            t.album.as_deref(),
                            t.cover_url.as_deref(),
                            dur,
                            snap.position_sec,
                            snap.is_playing,
                        );
                    }

                    if snap.is_playing {
                        let live_m = app.audio.metrics();
                        if let Some((tid, t_dur)) =
                            app.current_track.as_ref().map(|t| (t.id.clone(), t.duration_sec))
                        {
                            if app
                                .dsp_acc
                                .as_ref()
                                .map(|a| a.track_id != tid)
                                .unwrap_or(true)
                            {
                                app.flush_dsp_profile(true);
                                app.dsp_acc = Some(DspAccumulator::new(tid));
                            }
                            let now = Instant::now();
                            let dur = if snap.duration_sec > 0.0 {
                                snap.duration_sec
                            } else {
                                t_dur as f64
                            };
                            let remaining = (dur - snap.position_sec).max(0.0);
                            if let Some(acc) = app.dsp_acc.as_mut() {
                                if dur >= 30.0 && remaining <= 12.0 && live_m.energy < 0.045 {
                                    acc.quiet_outro_sec += 0.25;
                                } else if remaining > 12.0 {
                                    acc.quiet_outro_sec = 0.0;
                                }
                            }
                            let _ = now;
                            let should_save = app
                                .dsp_acc
                                .as_ref()
                                .map(|a| !a.saved && a.samples >= 240)
                                .unwrap_or(false);
                            if should_save {
                                app.flush_dsp_profile(false);
                                app.taste_audio = app.state.db.get_taste_audio_summary();
                            }
                            // Clear AutoMix cooldown once the new track is genuinely playing from the start
                            if snap.position_sec < 4.0 && app.automix_pending_until.is_some() {
                                app.automix_pending_until = None;
                                app.automix_fired_for_gen = 0;
                            }
                            let mix_cooldown = app
                                .automix_pending_until
                                .map(|t| Instant::now() < t)
                                .unwrap_or(false);

                            // Background pre-analysis of the NEXT track (~35s before end) so Key Match,
                            // BPM & radio stutter work even on brand-new tracks played for the FIRST time!
                            if app.automix_enabled && remaining <= 35.0 && remaining > app.automix_seconds as f64 + 1.5 {
                                let upcoming_opt = app.forward_stack.last().cloned().or_else(|| {
                                    if app.shuffle && !app.shuffle_bag.is_empty() {
                                        app.shuffle_bag.last().and_then(|&i| app.queue.get(i).cloned())
                                    } else {
                                        app.queue.get(app.current_index + 1).cloned().or_else(|| {
                                            if app.repeat_mode == RepeatMode::All || app.my_wave_active {
                                                app.queue.first().cloned()
                                            } else {
                                                None
                                            }
                                        })
                                    }
                                });
                                if let Some(next_t) = upcoming_opt {
                                    let needs_key = app
                                        .audio_profiles
                                        .get(&next_t.id)
                                        .map(|p| p.key_pc > 11)
                                        .unwrap_or(true);
                                    if needs_key
                                        && app.preanalyzed_track_id.as_deref() != Some(next_t.id.as_str())
                                    {
                                        app.preanalyzed_track_id = Some(next_t.id.clone());
                                        app.trigger_preanalyze_track(next_t, cx);
                                    }
                                }
                            }

                            // True Dual-Deck DJ AutoMix trigger: fires STRICTLY ONCE per track!
                            let fire_automix = app.automix_enabled
                                && app.repeat_mode != RepeatMode::One
                                && app.queue.len() > 1
                                && dur >= 28.0
                                && snap.position_sec >= 8.0
                                && remaining <= app.automix_seconds as f64
                                && remaining >= 0.8
                                && app.automix_fired_for_gen != snap.generation
                                && !snap.is_automixing
                                && !mix_cooldown;
                            if fire_automix {
                                app.flush_dsp_profile(true);
                                app.taste_audio = app.state.db.get_taste_audio_summary();
                                if let Some(cur_t) = app.current_track.clone() {
                                    let st = app.state.clone();
                                    let dur_f = dur;
                                    app.rt.spawn(async move {
                                        let _ = tokio::task::spawn_blocking(move || {
                                            let _ = st.db.record_track_listen(&cur_t, dur_f, dur_f, true, false);
                                        })
                                        .await;
                                    });
                                }
                                let old_gen = snap.generation;
                                app.automix_pending_until =
                                    Some(Instant::now() + Duration::from_secs(4));
                                app.next_track_with_mix(true, app.automix_seconds, app.automix_eq_swap, cx);
                                // Guard BOTH old_gen AND the newly spawned incoming generation
                                // so slow network resolution can NEVER cascade-skip Track 2 -> 3 -> ... -> 12!
                                let new_gen = app.audio.current_generation();
                                app.automix_fired_for_gen = new_gen.max(old_gen);
                                cx.notify();
                                return;
                            }
                            // Smart Outro Fade: only fires when AutoMix is OFF (never interrupts a DJ transition!)
                            let fire_fade = app.smart_fade
                                && !app.automix_enabled
                                && app.repeat_mode != RepeatMode::One
                                && app.queue.len() > 1
                                && dur >= 30.0
                                && snap.position_sec >= 8.0
                                && remaining <= 10.0
                                && remaining >= 1.5
                                && !snap.is_automixing
                                && !mix_cooldown
                                && app
                                    .dsp_acc
                                    .as_ref()
                                    .map(|a| !a.smart_fade_fired && a.quiet_outro_sec >= 1.75)
                                    .unwrap_or(false);
                            if fire_fade {
                                if let Some(acc) = app.dsp_acc.as_mut() {
                                    acc.smart_fade_fired = true;
                                }
                                app.flush_dsp_profile(true);
                                app.taste_audio = app.state.db.get_taste_audio_summary();
                                if let Some(cur_t) = app.current_track.clone() {
                                    let st = app.state.clone();
                                    let dur_f = dur;
                                    app.rt.spawn(async move {
                                        let _ = tokio::task::spawn_blocking(move || {
                                            let _ = st.db.record_track_listen(&cur_t, dur_f, dur_f, true, false);
                                        })
                                        .await;
                                    });
                                }
                                app.next_track(true, cx);
                                cx.notify();
                                return;
                            }
                        }
                    }

                    // Always recover if a track finished playing naturally — even if an incoming AutoMix
                    // generation incremented `snap.generation` before failing or timing out!
                    let end_ready = snap.ended_generation > app.last_handled_end_gen
                        && !snap.is_automixing
                        && !snap.is_playing
                        && !snap.is_loading
                        && app
                            .automix_pending_until
                            .map(|t| Instant::now() >= t)
                            .unwrap_or(true);
                    if end_ready {
                        app.last_handled_end_gen = snap.ended_generation;
                        app.automix_pending_until = None;
                        app.automix_fired_for_gen = 0;
                        app.flush_dsp_profile(true);
                        app.taste_audio = app.state.db.get_taste_audio_summary();
                        if let Some(t) = app.current_track.clone() {
                            let _ = app.state.db.record_track_listen(
                                &t,
                                snap.duration_sec,
                                snap.duration_sec,
                                true,
                                false,
                            );
                        }
                        if app.repeat_mode == RepeatMode::One {
                            if let Some(t) = app.current_track.clone() {
                                app.start_track_audio(t, cx);
                            }
                        } else {
                            app.next_track(true, cx);
                        }
                        cx.notify();
                    } else if snap.error_msg.is_some()
                        && app.last_error_skip_gen < snap.generation
                        && app.queue.len() > 1
                    {
                        app.last_error_skip_gen = snap.generation;
                        app.automix_pending_until = None;
                        app.automix_fired_for_gen = 0;
                        app.next_track(true, cx);
                        cx.notify();
                    } else if snap.is_playing || snap.is_loading {
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn prefetch_covers_for_tracks(&self, tracks: Vec<Track>, cx: &mut Context<Self>) {
        let mut urls = Vec::new();
        for t in tracks {
            if let Some(u) = t.cover_url {
                urls.push(thumb_url(&u));
            }
        }
        self.prefetch_urls(urls, cx);
    }

    fn prefetch_urls(&self, urls: Vec<String>, cx: &mut Context<Self>) {
        let (tx, rx) = async_channel::bounded::<()>(256);
        let mut any = false;
        for u in urls {
            if self.images.path_if_cached(&u).is_some() {
                continue;
            }
            any = true;
            let tx_c = tx.clone();
            self.images.request_fetch(&self.rt, u, move |_, _| {
                let _ = tx_c.try_send(());
            });
        }
        drop(tx);
        if any {
            cx.spawn(async move |this, cx| {
                while rx.recv().await.is_ok() {
                    let _ = this.update(cx, |_, cx| cx.notify());
                }
            })
            .detach();
        }
    }

    pub fn refresh_home_feed(&mut self, cx: &mut Context<Self>) {
        if self.home_loading {
            return;
        }
        self.load_home_feed_inner(false, cx);
        cx.notify();
    }

    fn load_home_feed(&mut self, cx: &mut Context<Self>) {
        self.load_home_feed_inner(true, cx);
    }

    fn load_home_feed_inner(&mut self, allow_retry: bool, cx: &mut Context<Self>) {
        self.home_loading = true;
        let state = self.state.clone();
        let (tx, rx) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let mut feed = aggregator::get_home_feed(&state).await;
            if feed.collections.is_empty() && allow_retry {
                tokio::time::sleep(Duration::from_millis(2200)).await;
                feed = aggregator::get_home_feed(&state).await;
            }
            let _ = tx.send(feed).await;
        });
        cx.spawn(async move |this, cx| {
            if let Ok(feed) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    let mut urls = Vec::new();
                    for col in &feed.collections {
                        if let Some(u) = col
                            .cover_url
                            .as_deref()
                            .or_else(|| col.tracks.first().and_then(|t| t.cover_url.as_deref()))
                        {
                            urls.push(hero_url(u));
                        }
                    }
                    for t in feed.recent_and_liked.iter().take(24) {
                        if let Some(u) = &t.cover_url {
                            urls.push(thumb_url(u));
                        }
                    }
                    app.home_feed = Some(feed);
                    app.home_loading = false;
                    app.prefetch_urls(urls, cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.route != route {
            self.nav_history.push(self.route.clone());
            if self.nav_history.len() > 40 {
                self.nav_history.remove(0);
            }
        }
        self.route = route.clone();
        self.search_focused = matches!(route, Route::Search);
        self.creating_playlist = false;
        self.confirm_delete_playlist = None;
        match route {
            Route::Likes => {
                self.reload_local_db();
                self.likes_view_snapshot = self.likes.clone();
                self.prefetch_covers_for_tracks(self.likes.clone(), cx);
            }
            Route::History => {
                self.reload_local_db();
                self.prefetch_covers_for_tracks(self.history.clone(), cx);
            }
            Route::Playlist(ref pid) => {
                if let Some(pl) = self.playlists.iter().find(|p| &p.id == pid) {
                    self.prefetch_covers_for_tracks(pl.tracks.clone(), cx);
                }
            }
            Route::Library
            | Route::Downloads
            | Route::Insights
            | Route::Settings => {
                self.reload_local_db();
            }
            Route::Collection(idx) => {
                if let Some(col) = self.home_feed.as_ref().and_then(|f| f.collections.get(idx)) {
                    self.prefetch_covers_for_tracks(
                        col.tracks.iter().take(30).cloned().collect(),
                        cx,
                    );
                }
            }
            Route::Artist(aid) => self.load_artist(aid, cx),
            Route::Album(aid) => self.load_album(aid, cx),
            Route::Import => {
                if !self.import_menu_seen {
                    self.import_menu_seen = true;
                    self.state.db.set_kv("import_menu_seen", "1");
                }
                self.import_focus = None;
            }
            _ => {}
        }
        cx.notify();
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some(prev) = self.nav_history.pop() {
            if matches!(prev, Route::Likes) {
                self.reload_local_db();
                self.likes_view_snapshot = self.likes.clone();
            }
            self.route = prev;
            cx.notify();
        }
    }

    fn load_artist(&mut self, user_id: String, cx: &mut Context<Self>) {
        self.artist_loading = true;
        self.artist_profile = None;
        self.artist_tracks_more_loading = false;
        self.artist_albums_more_loading = false;
        self.artist_playlists_more_loading = false;
        let http = self.state.http.clone();
        let (tx, rx) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let res = soundcloud::get_artist_profile(&http, &user_id).await.ok();
            let _ = tx.send(res).await;
        });
        cx.spawn(async move |this, cx| {
            if let Ok(prof) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    if let Some(p) = &prof {
                        let mut urls = Vec::new();
                        if let Some(a) = &p.artist.avatar_url {
                            urls.push(hero_url(a));
                        }
                        for t in p.top_tracks.iter().chain(p.tracks.iter()) {
                            if let Some(u) = &t.cover_url {
                                urls.push(thumb_url(u));
                            }
                        }
                        for al in p.albums.iter().chain(p.playlists.iter()) {
                            if let Some(u) = &al.cover_url {
                                urls.push(hero_url(u));
                            }
                        }
                        app.prefetch_urls(urls, cx);
                    }
                    app.artist_profile = prof;
                    app.artist_loading = false;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn load_more_artist_tracks(&mut self, cx: &mut Context<Self>) {
        if self.artist_tracks_more_loading {
            return;
        }
        let Some(href) = self
            .artist_profile
            .as_ref()
            .and_then(|p| p.tracks_next_href.clone())
        else {
            return;
        };
        self.artist_tracks_more_loading = true;
        cx.notify();
        let http = self.state.http.clone();
        let (tx, rx) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let res = soundcloud::fetch_artist_tracks_page(&http, &href).await;
            let _ = tx.send(res).await;
        });
        cx.spawn(async move |this, cx| {
            if let Ok((more, next)) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.artist_tracks_more_loading = false;
                    let mut urls = Vec::new();
                    if let Some(prof) = &mut app.artist_profile {
                        let existing: HashSet<String> =
                            prof.tracks.iter().map(|t| t.id.clone()).collect();
                        for t in more {
                            if !existing.contains(&t.id) {
                                if let Some(u) = &t.cover_url {
                                    urls.push(thumb_url(u));
                                }
                                prof.tracks.push(t);
                            }
                        }
                        prof.tracks_next_href = next;
                    }
                    if !urls.is_empty() {
                        app.prefetch_urls(urls, cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn load_more_artist_albums(&mut self, cx: &mut Context<Self>) {
        if self.artist_albums_more_loading {
            return;
        }
        let Some(href) = self
            .artist_profile
            .as_ref()
            .and_then(|p| p.albums_next_href.clone())
        else {
            return;
        };
        self.artist_albums_more_loading = true;
        cx.notify();
        let http = self.state.http.clone();
        let (tx, rx) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let res = soundcloud::fetch_artist_collections_page(&http, &href, true).await;
            let _ = tx.send(res).await;
        });
        cx.spawn(async move |this, cx| {
            if let Ok((more, next)) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.artist_albums_more_loading = false;
                    let mut urls = Vec::new();
                    if let Some(prof) = &mut app.artist_profile {
                        let existing: HashSet<String> =
                            prof.albums.iter().map(|a| a.id.clone()).collect();
                        for al in more {
                            if !existing.contains(&al.id) {
                                if let Some(u) = &al.cover_url {
                                    urls.push(hero_url(u));
                                }
                                prof.albums.push(al);
                            }
                        }
                        prof.albums_next_href = next;
                    }
                    if !urls.is_empty() {
                        app.prefetch_urls(urls, cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn load_more_artist_playlists(&mut self, cx: &mut Context<Self>) {
        if self.artist_playlists_more_loading {
            return;
        }
        let Some(href) = self
            .artist_profile
            .as_ref()
            .and_then(|p| p.playlists_next_href.clone())
        else {
            return;
        };
        self.artist_playlists_more_loading = true;
        cx.notify();
        let http = self.state.http.clone();
        let (tx, rx) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let res = soundcloud::fetch_artist_collections_page(&http, &href, false).await;
            let _ = tx.send(res).await;
        });
        cx.spawn(async move |this, cx| {
            if let Ok((more, next)) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.artist_playlists_more_loading = false;
                    let mut urls = Vec::new();
                    if let Some(prof) = &mut app.artist_profile {
                        let existing: HashSet<String> =
                            prof.playlists.iter().map(|a| a.id.clone()).collect();
                        for pl in more {
                            if !existing.contains(&pl.id) {
                                if let Some(u) = &pl.cover_url {
                                    urls.push(hero_url(u));
                                }
                                prof.playlists.push(pl);
                            }
                        }
                        prof.playlists_next_href = next;
                    }
                    if !urls.is_empty() {
                        app.prefetch_urls(urls, cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn load_album(&mut self, playlist_id: String, cx: &mut Context<Self>) {
        self.album_loading = true;
        self.album_detail = None;
        let http = self.state.http.clone();
        let (tx, rx) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let res = soundcloud::get_album_detail(&http, &playlist_id).await.ok();
            let _ = tx.send(res).await;
        });
        cx.spawn(async move |this, cx| {
            if let Ok(alb) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    if let Some(a) = &alb {
                        let mut urls = Vec::new();
                        if let Some(u) = &a.album.cover_url {
                            urls.push(hero_url(u));
                        }
                        for t in &a.tracks {
                            if let Some(u) = &t.cover_url {
                                urls.push(thumb_url(u));
                            }
                        }
                        app.prefetch_urls(urls, cx);
                    }
                    app.album_detail = alb;
                    app.album_loading = false;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn run_search(&mut self, cx: &mut Context<Self>) {
        let q = self.search_query.trim().to_string();
        if q.is_empty() {
            return;
        }
        // Always run Genius Lyric Search in parallel (free, keyless, works on RU & EN!)
        self.lyric_search_loading = true;
        self.lyric_search_hits.clear();
        let http_g = self.state.http.clone();
        let q_g = q.clone();
        let (tx_g, rx_g) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let hits = metadata::search_lyrics_genius(&http_g, &q_g).await;
            let _ = tx_g.send(hits).await;
        });
        cx.spawn(async move |this, cx| {
            if let Ok(hits) = rx_g.recv().await {
                let _ = this.update(cx, |app, cx| {
                    let urls: Vec<String> = hits
                        .iter()
                        .filter_map(|h| h.thumbnail_url.clone())
                        .collect();
                    app.prefetch_urls(urls, cx);
                    app.lyric_search_hits = hits;
                    app.lyric_search_loading = false;
                    cx.notify();
                });
            }
        })
        .detach();

        if self.search_tab == SearchTab::LyricLines {
            cx.notify();
            return;
        }

        self.search_loading = true;
        self.search_results = None;
        let state = self.state.clone();
        let (tx, rx) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let res = aggregator::search_rich(&state, &q).await;
            let _ = tx.send(res).await;
        });
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    let mut urls = Vec::new();
                    if let Some(a) = &res.top_artist {
                        if let Some(u) = &a.avatar_url {
                            urls.push(hero_url(u));
                        }
                    }
                    for a in &res.artists {
                        if let Some(u) = &a.avatar_url {
                            urls.push(hero_url(u));
                        }
                    }
                    for al in res.albums.iter().chain(res.playlists.iter()) {
                        if let Some(u) = &al.cover_url {
                            urls.push(hero_url(u));
                        }
                    }
                    for t in res.top_artist_tracks.iter().chain(res.tracks.iter()) {
                        if let Some(u) = &t.cover_url {
                            urls.push(thumb_url(u));
                        }
                    }
                    app.prefetch_urls(urls, cx);
                    app.search_results = Some(res);
                    app.search_loading = false;
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub fn open_export_likes(&mut self, cx: &mut Context<Self>) {
        let (link, track_count) = cosmos_link::encode_cosmos_link("likes", &self.likes, &[]);
        let qr = cosmos_link::build_qr_matrix(&link);
        self.transfer_modal = Some(TransferMode::Export {
            title: "Экспорт Любимых".to_string(),
            link,
            track_count,
            qr,
            copied: false,
        });
        cx.notify();
    }

    pub fn open_export_library(&mut self, cx: &mut Context<Self>) {
        let (link, track_count) =
            cosmos_link::encode_cosmos_link("all", &self.likes, &self.playlists);
        let qr = cosmos_link::build_qr_matrix(&link);
        self.transfer_modal = Some(TransferMode::Export {
            title: "Экспорт Медиатеки".to_string(),
            link,
            track_count,
            qr,
            copied: false,
        });
        cx.notify();
    }

    pub fn open_export_playlist(&mut self, playlist_id: &str, cx: &mut Context<Self>) {
        let Some(pl) = self.playlists.iter().find(|p| p.id == playlist_id).cloned() else {
            return;
        };
        let (link, track_count) =
            cosmos_link::encode_cosmos_link("playlist", &[], std::slice::from_ref(&pl));
        let qr = cosmos_link::build_qr_matrix(&link);
        self.transfer_modal = Some(TransferMode::Export {
            title: format!("Экспорт «{}»", pl.name),
            link,
            track_count,
            qr,
            copied: false,
        });
        cx.notify();
    }

    pub fn open_import_modal(&mut self, target_likes: bool, cx: &mut Context<Self>) {
        self.transfer_modal = Some(TransferMode::Import {
            target_likes,
            input: String::new(),
            busy: false,
            status: None,
        });
        cx.notify();
    }

    pub fn open_analog_modal(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self
            .analog_source_track
            .clone()
            .filter(|_| self.analog_active_mirror_id.as_deref() == self.current_track.as_ref().map(|t| t.id.as_str()))
            .or_else(|| self.current_track.clone())
        else {
            return;
        };
        self.analog_source_track = Some(target.clone());
        self.analog_modal_open = true;
        self.analog_loading = true;
        self.analog_candidates.clear();
        cx.notify();

        let http = self.state.http.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let list = rt
                .spawn(async move { soundcloud::search_mirror_candidates(&http, &target, 12).await })
                .await
                .unwrap_or_default();
            let _ = this.update(cx, |app, cx| {
                app.analog_candidates = list.clone();
                app.analog_loading = false;
                app.prefetch_covers_for_tracks(list, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn close_analog_modal(&mut self, cx: &mut Context<Self>) {
        self.analog_modal_open = false;
        cx.notify();
    }

    pub fn play_analog_candidate(&mut self, cand: Track, cx: &mut Context<Self>) {
        self.analog_active_mirror_id = Some(cand.id.clone());
        self.analog_modal_open = false;
        self.start_track_audio(cand, cx);
        cx.notify();
    }

    pub fn close_transfer_modal(&mut self, cx: &mut Context<Self>) {
        self.transfer_modal = None;
        cx.notify();
    }

    pub fn mark_transfer_copied(&mut self, cx: &mut Context<Self>) {
        if let Some(TransferMode::Export { copied, .. }) = &mut self.transfer_modal {
            *copied = true;
            cx.notify();
        }
    }

    pub fn set_transfer_import_input(&mut self, text: String, cx: &mut Context<Self>) {
        if let Some(TransferMode::Import { input, status, .. }) = &mut self.transfer_modal {
            *input = text.trim().to_string();
            *status = None;
            cx.notify();
        }
    }

    pub fn submit_transfer_import(&mut self, cx: &mut Context<Self>) {
        let (target_likes, raw) = match &mut self.transfer_modal {
            Some(TransferMode::Import {
                target_likes,
                input,
                busy,
                status,
            }) if !*busy => {
                let raw = input.trim().to_string();
                if raw.is_empty() {
                    *status = Some(Err("Сначала вставь ссылку cosmos://".to_string()));
                    cx.notify();
                    return;
                }
                *busy = true;
                *status = None;
                (*target_likes, raw)
            }
            _ => return,
        };
        cx.notify();

        let payload = match cosmos_link::decode_cosmos_link(&raw) {
            Ok(p) => p,
            Err(e) => {
                if let Some(TransferMode::Import { busy, status, .. }) = &mut self.transfer_modal {
                    *busy = false;
                    *status = Some(Err(e));
                }
                cx.notify();
                return;
            }
        };

        let ids = cosmos_link::collect_payload_ids(&payload);
        if ids.is_empty() {
            if let Some(TransferMode::Import { busy, status, .. }) = &mut self.transfer_modal {
                *busy = false;
                *status = Some(Err("В ссылке нет треков SoundCloud".to_string()));
            }
            cx.notify();
            return;
        }

        let state = self.state.clone();
        let (tx, rx) = async_channel::bounded::<Result<String, String>>(1);
        self.rt.spawn(async move {
            let fetched = soundcloud::fetch_tracks_by_ids(&state.http, &ids).await;
            let mut by_id: HashMap<String, Track> = HashMap::new();
            for t in fetched {
                let k = t.active_source.id.trim().trim_start_matches("sc_").to_string();
                by_id.insert(k, t);
            }
            let pick = |list: &[String]| -> Vec<Track> {
                list.iter().filter_map(|id| by_id.get(id).cloned()).collect()
            };

            let bundle = if target_likes {
                let all_tracks = pick(&ids);
                crate::backend::db::CosmosBundle {
                    format: "cosmos-library".to_string(),
                    version: 1,
                    exported_at: chrono::Utc::now().timestamp(),
                    likes: all_tracks,
                    history: vec![],
                    playlists: vec![],
                }
            } else {
                let likes = payload.l.as_deref().map(pick).unwrap_or_default();
                let playlists = payload
                    .p
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|pl| {
                        let ts = pick(&pl.t);
                        if ts.is_empty() {
                            None
                        } else {
                            Some(crate::backend::db::CosmosBundlePlaylist {
                                name: pl.n,
                                description: None,
                                cover_url: ts.first().and_then(|t| t.cover_url.clone()),
                                tracks: ts,
                            })
                        }
                    })
                    .collect();
                crate::backend::db::CosmosBundle {
                    format: "cosmos-library".to_string(),
                    version: 1,
                    exported_at: chrono::Utc::now().timestamp(),
                    likes,
                    history: vec![],
                    playlists,
                }
            };

            let res = state.db.import_bundle(&bundle).map(|st| {
                if target_likes {
                    format!("Добавлено в Любимые: {} треков ✓", st.likes_added)
                } else {
                    format!(
                        "Импортировано: {} лайков, {} плейлистов ({} треков) ✓",
                        st.likes_added, st.playlists_added, st.tracks_added
                    )
                }
            }).map_err(|e| format!("Ошибка БД: {}", e));
            let _ = tx.send(res).await;
        });

        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    if res.is_ok() {
                        app.reload_local_db();
                        app.prefetch_covers_for_tracks(app.likes.clone(), cx);
                    }
                    if let Some(TransferMode::Import { busy, status, .. }) =
                        &mut app.transfer_modal
                    {
                        *busy = false;
                        *status = Some(res);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn start_artist_wave(&mut self, artist_id: String, cx: &mut Context<Self>) {
        if self.wave_loading {
            return;
        }
        self.wave_loading = true;
        let state = self.state.clone();
        let (tx, rx) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let tracks = soundcloud::get_artist_wave(&state.http, &artist_id).await;
            let _ = tx.send(tracks).await;
        });
        cx.spawn(async move |this, cx| {
            if let Ok(tracks) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.wave_loading = false;
                    if let Some(first) = tracks.first().cloned() {
                        app.prefetch_covers_for_tracks(
                            tracks.iter().take(20).cloned().collect(),
                            cx,
                        );
                        app.play_from_queue(first, tracks, false, cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub fn toggle_my_wave(&mut self, cx: &mut Context<Self>) {
        if self.my_wave_active && self.current_track.is_some() {
            self.audio.toggle_pause();
            cx.notify();
            return;
        }
        self.wave_loading = true;
        self.my_wave_active = true;
        let state = self.state.clone();
        let (tx, rx) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let tracks = aggregator::get_my_wave(&state, None, None)
                .await
                .unwrap_or_default();
            let _ = tx.send(tracks).await;
        });
        cx.spawn(async move |this, cx| {
            if let Ok(tracks) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.wave_loading = false;
                    if let Some(first) = tracks.first().cloned() {
                        app.prefetch_covers_for_tracks(
                            tracks.iter().take(20).cloned().collect(),
                            cx,
                        );
                        app.play_from_queue(first, tracks, true, cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    fn refill_my_wave(&mut self, cx: &mut Context<Self>) {
        if self.wave_loading {
            return;
        }
        self.wave_loading = true;
        let state = self.state.clone();
        let seed_track = self.current_track.clone();
        let (tx, rx) = async_channel::bounded(1);
        self.rt.spawn(async move {
            let tracks = aggregator::get_my_wave(&state, seed_track, None)
                .await
                .unwrap_or_default();
            let _ = tx.send(tracks).await;
        });
        cx.spawn(async move |this, cx| {
            if let Ok(new_tracks) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.wave_loading = false;
                    let existing: HashSet<String> =
                        app.queue.iter().map(|t| t.id.clone()).collect();
                    let dedup: Vec<Track> = new_tracks
                        .into_iter()
                        .filter(|t| !existing.contains(&t.id))
                        .collect();
                    if !dedup.is_empty() {
                        app.prefetch_covers_for_tracks(
                            dedup.iter().take(12).cloned().collect(),
                            cx,
                        );
                        app.queue.extend(dedup);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn play_from_queue(
        &mut self,
        track: Track,
        queue: Vec<Track>,
        is_wave: bool,
        cx: &mut Context<Self>,
    ) {
        self.play_from_queue_at(track, queue, None, is_wave, cx);
    }

    pub fn play_from_queue_at(
        &mut self,
        track: Track,
        queue: Vec<Track>,
        start_index: Option<usize>,
        is_wave: bool,
        cx: &mut Context<Self>,
    ) {
        let new_queue = if queue.is_empty() {
            vec![track.clone()]
        } else {
            queue
        };
        let same_queue = self.queue.len() == new_queue.len()
            && self
                .queue
                .iter()
                .zip(new_queue.iter())
                .all(|(a, b)| a.id == b.id);

        if let Some(prev) = self.current_track.clone() {
            if prev.id != track.id {
                let snap = self.audio.snapshot();
                if snap.position_sec > 2.0 {
                    let is_skip = snap.position_sec >= 5.0
                        && snap.duration_sec > 0.0
                        && snap.position_sec < snap.duration_sec * 0.50;
                    let state_bg = self.state.clone();
                    let prev_bg = prev.clone();
                    let pos = snap.position_sec;
                    let dur = snap.duration_sec;
                    self.rt.spawn(async move {
                        let _ = tokio::task::spawn_blocking(move || {
                            let _ = state_bg
                                .db
                                .record_track_listen(&prev_bg, pos, dur, false, is_skip);
                        })
                        .await;
                    });
                }
                if same_queue && is_wave {
                    self.push_back_history(prev);
                }
            }
        }

        // Switching to a new queue (or picking a specific track in an ordered playlist/album):
        // clear cross-queue navigation stacks and stale shuffle so Prev/Next follow exact order!
        self.forward_stack.clear();
        if !same_queue {
            self.back_stack.clear();
            if !is_wave {
                self.shuffle = false;
            }
        } else if !is_wave && !self.shuffle {
            self.back_stack.clear();
        }
        self.my_wave_active = is_wave;
        self.queue = new_queue;
        self.current_index = start_index
            .filter(|&i| {
                self.queue
                    .get(i)
                    .map(|t| t.id == track.id)
                    .unwrap_or(false)
            })
            .unwrap_or_else(|| {
                self.queue
                    .iter()
                    .position(|t| t.id == track.id)
                    .unwrap_or(0)
            });
        self.rebuild_shuffle_bag();
        self.start_track_audio(track, cx);
    }

    fn rebuild_shuffle_bag(&mut self) {
        let mut idxs: Vec<usize> = (0..self.queue.len())
            .filter(|i| *i != self.current_index)
            .collect();
        let mut rng = rand::thread_rng();
        idxs.shuffle(&mut rng);
        self.shuffle_bag = idxs;
    }

    pub fn trigger_preanalyze_track(&self, track: Track, cx: &mut Context<Self>) {
        let local_path = track
            .local_path
            .as_ref()
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .or_else(|| self.local_path_for_track(&track.id));
        let rx = self.audio.preanalyze_track_profile_async(
            &self.rt,
            self.state.http.clone(),
            track,
            local_path,
            self.stream_url_cache.clone(),
        );
        let st = self.state.clone();
        cx.spawn(async move |this, cx| {
            if let Ok(Some(prof)) = rx.recv().await {
                let p_db = prof.clone();
                let st_bg = st.clone();
                std::thread::spawn(move || {
                    let _ = st_bg.db.upsert_audio_profile(&p_db);
                });
                let _ = this.update(cx, |app, cx| {
                    app.audio_profiles.insert(prof.track_id.clone(), prof);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn start_track_audio(&mut self, track: Track, cx: &mut Context<Self>) {
        self.start_track_audio_with_mix(track, 0.0, false, 0, 128.0, false, cx);
    }

    fn start_track_audio_with_mix(
        &mut self,
        track: Track,
        crossfade_sec: f32,
        eq_swap: bool,
        pitch_shift_st: i8,
        out_bpm: f32,
        is_hard: bool,
        cx: &mut Context<Self>,
    ) {
        let state_bg = self.state.clone();
        let t_hist = track.clone();
        self.rt.spawn(async move {
            let _ = tokio::task::spawn_blocking(move || {
                let _ = state_bg.db.record_history(&t_hist);
            })
            .await;
        });
        self.current_track = Some(track.clone());
        self.mb_current = None;
        self.pending_seek_after_load = None;
        self.lyrics_user_scroll_until.set(None);
        self.lyrics_scroll
            .set_offset(gpui::point(gpui::px(0.), gpui::px(0.)));
        let local_path = track
            .local_path
            .as_ref()
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .or_else(|| self.local_path_for_track(&track.id));
        let gen = self.audio.next_generation();
        if crossfade_sec <= 0.1 {
            // Manual track switch / play: reset any pending AutoMix guard immediately
            self.automix_pending_until = None;
            self.automix_fired_for_gen = 0;
        }
        self.audio.play_track_with_mix_async(
            &self.rt,
            self.state.http.clone(),
            track.clone(),
            local_path,
            gen,
            self.stream_url_cache.clone(),
            crossfade_sec,
            eq_swap,
            pitch_shift_st,
            out_bpm,
            is_hard,
        );
        // Prefetch the next track's stream URL in background so skipping & AutoMix start instantly!
        if let Some(next_t) = self.queue.get(self.current_index + 1).cloned() {
            self.audio.prefetch_track_async(
                &self.rt,
                self.state.http.clone(),
                next_t,
                self.stream_url_cache.clone(),
            );
        }
        if let Some(u) = &track.cover_url {
            self.prefetch_urls(vec![thumb_url(u), hero_url(u)], cx);
            self.update_palette_from_cover(Some(u), cx);
        }
        self.enrich_track_musicbrainz(track.clone(), cx);
        self.sync_discord_presence();
        if self.lyrics_open {
            self.load_lyrics_and_similar(track, cx);
        } else {
            self.lyrics_for_id = None;
        }
        cx.notify();
    }

    pub fn toggle_play_pause(&mut self, cx: &mut Context<Self>) {
        if self.current_track.is_some() {
            self.audio.toggle_pause();
            cx.notify();
        }
    }

    pub fn next_track(&mut self, natural: bool, cx: &mut Context<Self>) {
        self.next_track_with_mix(natural, 0.0, false, cx);
    }

    fn push_back_history(&mut self, track: Track) {
        if self.back_stack.last().map(|t| t.id != track.id).unwrap_or(true) {
            self.back_stack.push(track);
            if self.back_stack.len() > 80 {
                self.back_stack.remove(0);
            }
        }
    }

    fn push_forward_history(&mut self, track: Track) {
        if self
            .forward_stack
            .last()
            .map(|t| t.id != track.id)
            .unwrap_or(true)
        {
            self.forward_stack.push(track);
            if self.forward_stack.len() > 80 {
                self.forward_stack.remove(0);
            }
        }
    }

    fn sync_queue_index_for(&mut self, track_id: &str) {
        if let Some(pos) = self.queue.iter().position(|t| t.id == track_id) {
            self.current_index = pos;
            self.shuffle_bag.retain(|&idx| idx != pos);
        }
    }

    pub fn next_track_with_mix(
        &mut self,
        natural: bool,
        crossfade_sec: f32,
        eq_swap: bool,
        cx: &mut Context<Self>,
    ) {
        let out_meta = |app: &CosmosApp| -> (Option<AudioProfile>, f32, bool) {
            let op = app
                .current_track
                .as_ref()
                .and_then(|ct| app.audio_profiles.get(&ct.id).cloned())
                .or_else(|| app.dsp_acc.as_ref().and_then(|a| a.build()));
            let bpm = op.as_ref().map(|p| p.bpm).filter(|b| *b >= 60.0).unwrap_or(128.0);
            let hard = op
                .as_ref()
                .map(|p| p.energy > 0.44 || p.sub_bass > 0.42)
                .unwrap_or(false);
            (op, bpm, hard)
        };
        let (out_prof, out_bpm, is_hard) = out_meta(self);
        let compute_shift = |app: &CosmosApp, incoming_id: &str| -> i8 {
            if !app.automix_key_match || crossfade_sec <= 0.1 {
                return 0;
            }
            let in_prof = app.audio_profiles.get(incoming_id);
            match (out_prof.as_ref(), in_prof) {
                (Some(o), Some(i)) => AudioProfile::shortest_key_shift(o, i),
                _ => 0,
            }
        };

        if let Some(next) = self.forward_stack.pop() {
            let shift = compute_shift(self, &next.id);
            if let Some(cur) = self.current_track.clone() {
                if cur.id != next.id {
                    self.push_back_history(cur);
                }
            }
            self.sync_queue_index_for(&next.id);
            self.start_track_audio_with_mix(next, crossfade_sec, eq_swap, shift, out_bpm, is_hard, cx);
            return;
        }
        if self.queue.is_empty() {
            return;
        }
        if !natural {
            if let Some(prev) = self.current_track.clone() {
                let snap = self.audio.snapshot();
                let is_skip = snap.position_sec >= 5.0
                    && snap.duration_sec > 0.0
                    && snap.position_sec < snap.duration_sec * 0.50;
                let state_bg = self.state.clone();
                let pos = snap.position_sec;
                let dur = snap.duration_sec;
                self.rt.spawn(async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        let _ = state_bg
                            .db
                            .record_track_listen(&prev, pos, dur, false, is_skip);
                    })
                    .await;
                });
            }
        }
        if let Some(cur) = self.current_track.clone() {
            self.push_back_history(cur);
        }

        let next_idx = if self.shuffle && self.queue.len() > 1 {
            if self.shuffle_bag.is_empty() {
                self.rebuild_shuffle_bag();
            }
            self.shuffle_bag
                .pop()
                .unwrap_or((self.current_index + 1) % self.queue.len())
        } else if self.current_index + 1 < self.queue.len() {
            self.current_index + 1
        } else if self.repeat_mode == RepeatMode::All || self.my_wave_active {
            0
        } else {
            return;
        };

        self.current_index = next_idx;
        if let Some(track) = self.queue.get(next_idx).cloned() {
            let shift = compute_shift(self, &track.id);
            self.start_track_audio_with_mix(track, crossfade_sec, eq_swap, shift, out_bpm, is_hard, cx);
        }
        if self.my_wave_active && self.queue.len().saturating_sub(self.current_index) <= 4 {
            self.refill_my_wave(cx);
        }
    }

    pub fn prev_track(&mut self, cx: &mut Context<Self>) {
        if self.audio.snapshot().position_sec > 3.0 {
            self.audio.seek(0.0);
            cx.notify();
            return;
        }
        if let Some(prev) = self.back_stack.pop() {
            if let Some(cur) = self.current_track.clone() {
                if cur.id != prev.id {
                    self.push_forward_history(cur);
                }
            }
            self.sync_queue_index_for(&prev.id);
            self.start_track_audio(prev, cx);
        } else if self.current_index > 0 {
            if let Some(cur) = self.current_track.clone() {
                self.push_forward_history(cur);
            }
            self.current_index -= 1;
            if let Some(t) = self.queue.get(self.current_index).cloned() {
                self.start_track_audio(t, cx);
            }
        } else if self.queue.len() > 1 {
            if let Some(cur) = self.current_track.clone() {
                self.push_forward_history(cur);
            }
            self.current_index = self.queue.len() - 1;
            if let Some(t) = self.queue.get(self.current_index).cloned() {
                self.start_track_audio(t, cx);
            }
        } else if self.current_track.is_some() {
            self.audio.seek(0.0);
            cx.notify();
        }
    }

    pub fn toggle_shuffle(&mut self, cx: &mut Context<Self>) {
        self.shuffle = !self.shuffle;
        if self.shuffle {
            self.rebuild_shuffle_bag();
        }
        cx.notify();
    }

    pub fn cycle_repeat(&mut self, cx: &mut Context<Self>) {
        self.repeat_mode = match self.repeat_mode {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        };
        cx.notify();
    }

    #[allow(dead_code)]
    pub fn seek_relative_step(&mut self, cx: &mut Context<Self>) {
        let snap = self.audio.snapshot();
        if snap.duration_sec > 0.0 {
            let next = (snap.position_sec + 15.0) % snap.duration_sec;
            self.audio.seek(next);
            cx.notify();
        }
    }

    pub fn toggle_like(&mut self, track: Track, cx: &mut Context<Self>) {
        if let Ok(liked) = self.state.db.toggle_like(&track) {
            if liked {
                self.liked_ids.insert(track.id.clone());
            } else {
                self.liked_ids.remove(&track.id);
            }
            self.likes = self.state.db.get_likes().unwrap_or_default();
            self.insights = self.state.db.get_likes_insights();
            cx.notify();
        }
    }

    pub fn keep_liked_track(&mut self, track: Track, cx: &mut Context<Self>) {
        let _ = self.state.db.set_like_keep(&track, true);
        self.insights = self.state.db.get_likes_insights();
        cx.notify();
    }

    pub fn block_artist(&mut self, artist: String, cx: &mut Context<Self>) {
        if let Ok(_) = self.state.db.block_artist(&artist) {
            self.blocked_artists = self.state.db.get_blocked_artists();
            let target_lower = artist.trim().to_lowercase();
            let old_idx = self.current_index;
            let was_cur_blocked = self
                .current_track
                .as_ref()
                .map(|t| t.artist.trim().to_lowercase() == target_lower)
                .unwrap_or(false);
            let removed_before = self
                .queue
                .iter()
                .take(old_idx)
                .filter(|t| t.artist.trim().to_lowercase() == target_lower)
                .count();
            let next_surviving_idx = old_idx.saturating_sub(removed_before);

            self.queue
                .retain(|t| t.artist.trim().to_lowercase() != target_lower);
            self.back_stack
                .retain(|t| t.artist.trim().to_lowercase() != target_lower);
            self.forward_stack
                .retain(|t| t.artist.trim().to_lowercase() != target_lower);

            self.rebuild_shuffle_bag();

            if was_cur_blocked {
                if self.queue.is_empty() {
                    self.current_index = 0;
                    if self.my_wave_active {
                        self.refill_my_wave(cx);
                    }
                } else {
                    let target_idx = next_surviving_idx.min(self.queue.len() - 1);
                    self.current_index = target_idx;
                    if let Some(track) = self.queue.get(target_idx).cloned() {
                        self.start_track_audio(track, cx);
                    }
                    if self.my_wave_active
                        && self.queue.len().saturating_sub(self.current_index) <= 4
                    {
                        self.refill_my_wave(cx);
                    }
                }
            } else if let Some(cur_id) = self.current_track.as_ref().map(|t| t.id.clone()) {
                if let Some(pos) = self.queue.iter().position(|t| t.id == cur_id) {
                    self.current_index = pos;
                }
            }
            cx.notify();
        }
    }

    pub fn unblock_artist(&mut self, key: String, cx: &mut Context<Self>) {
        let _ = self.state.db.unblock_artist(&key);
        self.blocked_artists = self.state.db.get_blocked_artists();
        cx.notify();
    }

    pub fn create_windows_shortcut(&mut self, start_menu: bool, cx: &mut Context<Self>) {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            let exe = match std::env::current_exe() {
                Ok(p) => p,
                Err(e) => {
                    self.shortcut_status = Some((false, format!("Ошибка пути exe: {}", e)));
                    cx.notify();
                    return;
                }
            };
            let exe_dir = exe
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            let ico_candidates = [
                exe_dir.join("assets").join("icons").join("cosmos.ico"),
                exe_dir.join("cosmos.ico"),
                exe_dir.join("..").join("..").join("assets").join("icons").join("cosmos.ico"),
            ];
            let icon_loc = ico_candidates
                .iter()
                .find(|p| p.is_file())
                .and_then(|p| std::fs::canonicalize(p).ok())
                .map(|p| {
                    let s = p.to_string_lossy();
                    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
                })
                .unwrap_or_else(|| format!("{},0", exe.to_string_lossy()));

            let esc = |s: &str| s.replace('\'', "''");
            let target_dir_ps = if start_menu {
                "Join-Path ([Environment]::GetFolderPath('Programs')) 'Cosmos.lnk'"
            } else {
                "Join-Path ([Environment]::GetFolderPath('Desktop')) 'Cosmos.lnk'"
            };
            let script = format!(
                "$lnk = {lnk}; $w = New-Object -ComObject WScript.Shell; $s = $w.CreateShortcut($lnk); $s.TargetPath = '{exe}'; $s.WorkingDirectory = '{wd}'; $s.IconLocation = '{ico}'; $s.Description = 'Cosmos Music Player'; $s.Save()",
                lnk = target_dir_ps,
                exe = esc(&exe.to_string_lossy()),
                wd = esc(&exe_dir.to_string_lossy()),
                ico = esc(&icon_loc),
            );
            let res = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
                .creation_flags(0x08000000)
                .output();
            self.shortcut_status = match res {
                Ok(out) if out.status.success() => Some((
                    true,
                    if start_menu {
                        "Ярлык создан в меню Пуск".to_string()
                    } else {
                        "Ярлык создан на рабочем столе".to_string()
                    },
                )),
                Ok(out) => Some((
                    false,
                    format!(
                        "Не удалось создать ярлык: {}",
                        String::from_utf8_lossy(&out.stderr).trim()
                    ),
                )),
                Err(e) => Some((false, format!("Ошибка PowerShell: {}", e))),
            };
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = start_menu;
            self.shortcut_status = Some((false, "Доступно только на Windows".to_string()));
        }
        cx.notify();
    }

    pub fn toggle_lyrics(&mut self, cx: &mut Context<Self>) {
        self.lyrics_open = !self.lyrics_open;
        if self.lyrics_open {
            if let Some(t) = self.current_track.clone() {
                if self.lyrics_for_id.as_deref() != Some(t.id.as_str()) {
                    self.load_lyrics_and_similar(t, cx);
                }
            }
        }
        cx.notify();
    }

    fn load_lyrics_and_similar(&mut self, track: Track, cx: &mut Context<Self>) {
        let tid = track.id.clone();
        self.lyrics_for_id = Some(tid.clone());
        self.lyrics_loading = true;
        self.lyrics_result = None;
        self.similar_loading = true;
        self.similar_tracks.clear();

        let state = self.state.clone();
        let http = self.state.http.clone();
        let (tx_l, rx_l) = async_channel::bounded(1);
        let (tx_s, rx_s) = async_channel::bounded(1);

        let t_l = track.clone();
        self.rt.spawn(async move {
            let lyr = metadata::fetch_lyrics(&http, &t_l.artist, &t_l.title, t_l.duration_sec).await;
            let _ = tx_l.send(lyr).await;
        });
        let t_s = track;
        self.rt.spawn(async move {
            let sim = aggregator::get_similar_tracks(&state, &t_s).await;
            let _ = tx_s.send(sim).await;
        });

        let tid_l = tid.clone();
        cx.spawn(async move |this, cx| {
            if let Ok(lyr) = rx_l.recv().await {
                let _ = this.update(cx, |app, cx| {
                    if app.lyrics_for_id.as_deref() == Some(tid_l.as_str()) {
                        app.lyrics_result = Some(lyr);
                        app.lyrics_loading = false;
                        cx.notify();
                    }
                });
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            if let Ok(sim) = rx_s.recv().await {
                let _ = this.update(cx, |app, cx| {
                    if app.lyrics_for_id.as_deref() == Some(tid.as_str()) {
                        app.prefetch_covers_for_tracks(
                            sim.iter().take(15).cloned().collect(),
                            cx,
                        );
                        app.similar_tracks = sim;
                        app.similar_loading = false;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        if self.analog_modal_open {
            if key == "escape" {
                self.close_analog_modal(cx);
                return;
            }
            return;
        }
        if self.playlist_picker_track.is_some() {
            if key == "escape" {
                self.close_playlist_picker(cx);
                return;
            }
            if key == "enter" {
                self.create_playlist_and_add_picker_track(cx);
                return;
            }
            if key == "backspace" {
                self.picker_new_pl_name.pop();
                cx.notify();
                return;
            }
            if let Some(ch) = &event.keystroke.key_char {
                if !event.keystroke.modifiers.control && !event.keystroke.modifiers.alt {
                    self.picker_new_pl_name.push_str(ch);
                    cx.notify();
                    return;
                }
            } else if key == "space" {
                self.picker_new_pl_name.push(' ');
                cx.notify();
                return;
            }
            return;
        }
        if self.transfer_modal.is_some() {
            if key == "escape" {
                self.close_transfer_modal(cx);
                return;
            }
            if key == "v" && event.keystroke.modifiers.control {
                if let Some(item) = cx.read_from_clipboard() {
                    if let Some(text) = item.text() {
                        self.set_transfer_import_input(text, cx);
                    }
                }
                return;
            }
            if key == "backspace" {
                if let Some(TransferMode::Import { input, .. }) = &mut self.transfer_modal {
                    input.pop();
                    cx.notify();
                }
                return;
            }
            if key == "enter" {
                self.submit_transfer_import(cx);
                return;
            }
            return;
        }
        if self.creating_playlist {
            if key == "enter" {
                self.confirm_create_playlist(cx);
                return;
            }
            if key == "backspace" {
                self.new_playlist_name.pop();
                cx.notify();
                return;
            }
            if key == "escape" {
                self.creating_playlist = false;
                self.new_playlist_name.clear();
                cx.notify();
                return;
            }
            if let Some(ch) = &event.keystroke.key_char {
                if !event.keystroke.modifiers.control && !event.keystroke.modifiers.alt {
                    self.new_playlist_name.push_str(ch);
                    cx.notify();
                    return;
                }
            } else if key == "space" {
                self.new_playlist_name.push(' ');
                cx.notify();
                return;
            }
            return;
        }
        if self.route == Route::Import {
            if let Some(field) = self.import_focus {
                let target = match field {
                    ImportFieldFocus::NewPlaylistName => &mut self.import_new_pl_name,
                    ImportFieldFocus::ScUser => &mut self.import_sc_user,
                    ImportFieldFocus::ScPlaylist => &mut self.import_sc_pl_url,
                    ImportFieldFocus::YmPlaylist => &mut self.import_ym_pl_url,
                    ImportFieldFocus::YmToken => &mut self.import_ym_token,
                    ImportFieldFocus::SpPlaylist => &mut self.import_sp_pl_url,
                };
                if key == "escape" {
                    self.import_focus = None;
                    cx.notify();
                    return;
                }
                if key == "enter" {
                    let kind = match field {
                        ImportFieldFocus::ScUser => Some(ImportKind::ScLikes),
                        ImportFieldFocus::ScPlaylist => Some(ImportKind::ScPlaylist),
                        ImportFieldFocus::YmPlaylist => Some(ImportKind::YmPlaylist),
                        ImportFieldFocus::YmToken => Some(ImportKind::YmLikes),
                        ImportFieldFocus::SpPlaylist => Some(ImportKind::SpPlaylist),
                        ImportFieldFocus::NewPlaylistName => None,
                    };
                    if let Some(k) = kind {
                        self.start_external_import(k, cx);
                    } else {
                        self.import_focus = None;
                        cx.notify();
                    }
                    return;
                }
                if key == "v" && event.keystroke.modifiers.control {
                    if let Some(item) = cx.read_from_clipboard() {
                        if let Some(text) = item.text() {
                            *target = match field {
                                ImportFieldFocus::YmToken => {
                                    importer::extract_yandex_oauth_token(&text)
                                }
                                _ => text.trim().to_string(),
                            };
                            cx.notify();
                        }
                    }
                    return;
                }
                if key == "backspace" {
                    target.pop();
                    cx.notify();
                    return;
                }
                if let Some(ch) = &event.keystroke.key_char {
                    if !event.keystroke.modifiers.control && !event.keystroke.modifiers.alt {
                        target.push_str(ch);
                        cx.notify();
                        return;
                    }
                } else if key == "space" {
                    target.push(' ');
                    cx.notify();
                    return;
                }
                return;
            }
        }
        if self.route == Route::Settings {
            if let Some(field) = self.settings_focus {
                let target = match field {
                    SettingsFieldFocus::DiscordAppId => &mut self.discord_app_id,
                    SettingsFieldFocus::GithubRepo => &mut self.github_repo,
                };
                if key == "escape" || key == "enter" {
                    self.settings_focus = None;
                    self.save_current_settings();
                    self.sync_discord_presence();
                    cx.notify();
                    return;
                }
                if key == "v" && event.keystroke.modifiers.control {
                    if let Some(item) = cx.read_from_clipboard() {
                        if let Some(text) = item.text() {
                            *target = text.trim().to_string();
                            self.save_current_settings();
                            self.sync_discord_presence();
                            cx.notify();
                        }
                    }
                    return;
                }
                if key == "backspace" {
                    target.pop();
                    self.save_current_settings();
                    self.sync_discord_presence();
                    cx.notify();
                    return;
                }
                if let Some(ch) = &event.keystroke.key_char {
                    if !event.keystroke.modifiers.control && !event.keystroke.modifiers.alt {
                        target.push_str(ch);
                        self.save_current_settings();
                        self.sync_discord_presence();
                        cx.notify();
                        return;
                    }
                }
                return;
            }
        }
        if self.search_focused && self.route == Route::Search {
            self.caret_started_at = Instant::now();
            if key == "enter" {
                self.run_search(cx);
                return;
            }
            if key == "backspace" {
                self.search_query.pop();
                cx.notify();
                return;
            }
            if key == "escape" {
                self.search_focused = false;
                cx.notify();
                return;
            }
            if let Some(ch) = &event.keystroke.key_char {
                if !event.keystroke.modifiers.control && !event.keystroke.modifiers.alt {
                    self.search_query.push_str(ch);
                    cx.notify();
                    return;
                }
            } else if key.chars().count() == 1
                && !event.keystroke.modifiers.control
                && !event.keystroke.modifiers.alt
            {
                self.search_query.push_str(key);
                cx.notify();
                return;
            } else if key == "space" {
                self.search_query.push(' ');
                cx.notify();
                return;
            }
        } else if key == "escape" && self.lyrics_open {
            self.lyrics_open = false;
            cx.notify();
        } else if key == "space" && self.current_track.is_some() {
            self.toggle_play_pause(cx);
        }
    }
}

impl Render for CosmosApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Advance monotonic GPU shader phase calmly (exact VibeCanvas.tsx pace, zero reversals!)
        let now = Instant::now();
        let dt = now
            .duration_since(self.vibe_last_frame)
            .as_secs_f32()
            .clamp(0.0, 0.12);
        self.vibe_last_frame = now;
        let is_playing = self.audio.snapshot().is_playing;
        let play_target = if is_playing { 1.0 } else { 0.0 };
        let play_k = 1.0 - (-dt * 2.0).exp();
        self.vibe_cur_play += (play_target - self.vibe_cur_play) * play_k;
        self.vibe_phase += dt * (0.28 + self.vibe_cur_play * 0.16);

        // REAL 1024-pt FFT audio metrics computed once per frame!
        let metrics = self.audio.metrics();
        let mut norm_punch = 0.0f32;
        if is_playing {
            let floor = 0.34f32;
            let noise_penalty = ((metrics.mid + metrics.treble) * 0.5 - 0.32).max(0.0) * 0.28;
            let clean_sub = (metrics.sub_bass - noise_penalty).max(0.0);
            self.vibe_bass_ceil = if clean_sub > self.vibe_bass_ceil {
                self.vibe_bass_ceil * 0.85 + clean_sub * 0.15
            } else {
                (self.vibe_bass_ceil * 0.996 + clean_sub * 0.004).max(0.70)
            };
            norm_punch = ((clean_sub - floor) / (self.vibe_bass_ceil - floor).max(0.28)).clamp(0.0, 1.0);
        }
        let shaped_punch = norm_punch * norm_punch;
        let p_k = if shaped_punch > self.vibe_bass_punch { 0.48 } else { 0.11 };
        self.vibe_bass_punch += (shaped_punch - self.vibe_bass_punch) * p_k;
        self.vibe_cur_bass += (self.vibe_bass_punch - self.vibe_cur_bass) * 0.14;
        self.audio_metrics = metrics.clone();
        // Feed live 60Hz FFT metrics into the zero-overhead DSP profile accumulator for BPM & vibe analysis!
        if is_playing {
            if let Some(t) = self.current_track.as_ref() {
                if self.dsp_acc.as_ref().map(|a| a.track_id != t.id).unwrap_or(true) {
                    self.dsp_acc = Some(DspAccumulator::new(t.id.clone()));
                }
                static LAST_DSP_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                let prev = LAST_DSP_MS.load(std::sync::atomic::Ordering::Relaxed);
                if now_ms.saturating_sub(prev) >= 20 {
                    LAST_DSP_MS.store(now_ms, std::sync::atomic::Ordering::Relaxed);
                    if let Some(acc) = self.dsp_acc.as_mut() {
                        acc.push(&metrics, now);
                    }
                }
            }
        }

        // Keep emerald-teal & ocean-blue default palette whenever no track is loaded
        let target_pal = if self.current_track.is_some() {
            self.vibe_palette
        } else {
            VibePalette::default()
        };
        let col_k = 1.0 - (-dt * 2.8).exp();
        for i in 0..3 {
            self.vibe_cur_track[i] += (target_pal.track[i] - self.vibe_cur_track[i]) * col_k;
            self.vibe_cur_lumen[i] += (target_pal.lumen[i] - self.vibe_cur_lumen[i]) * col_k;
        }

        #[cfg(target_os = "windows")]
        {
            // Upload real-time uniforms straight to D3D11 cbuffer register(b2) with bass-reactive GIF dither!
            gpui_renderer_d3d11::set_vibe_params(gpui_renderer_d3d11::VibeShaderParams {
                time: self.vibe_phase,
                style: self.vibe_style.index(),
                intensity: 1.0,
                dither: 1.0,
                track_color: self.vibe_cur_track,
                bass: self.vibe_cur_bass,
                lumen_color: self.vibe_cur_lumen,
                bass_punch: self.vibe_bass_punch,
                mid: metrics.mid,
                energy: metrics.energy,
                is_playing: self.vibe_cur_play,
                _pad: 0.0,
            });
        }
        #[cfg(target_os = "linux")]
        {
            gpui_renderer_wgpu::set_vibe_params(gpui_renderer_wgpu::VibeShaderParams {
                time: self.vibe_phase,
                style: self.vibe_style.index(),
                intensity: 1.0,
                dither: 1.0,
                track_color: self.vibe_cur_track,
                bass: self.vibe_cur_bass,
                lumen_color: self.vibe_cur_lumen,
                bass_punch: self.vibe_bass_punch,
                mid: metrics.mid,
                energy: metrics.energy,
                is_playing: self.vibe_cur_play,
                _pad: 0.0,
            });
        }

        let body = match self.route.clone() {
            Route::Home => render_home(self, cx).into_any_element(),
            Route::Search => render_search(self, cx).into_any_element(),
            Route::Likes => render_likes(self, cx).into_any_element(),
            Route::Insights => render_insights(self, cx).into_any_element(),
            Route::Library => render_library(self, cx).into_any_element(),
            Route::Downloads => render_downloads(self, cx).into_any_element(),
            Route::History => render_history(self, cx).into_any_element(),
            Route::Equalizer => render_equalizer(self, cx).into_any_element(),
            Route::Playlist(pid) => render_playlist(self, &pid, cx).into_any_element(),
            Route::Collection(idx) => render_collection(self, idx, cx).into_any_element(),
            Route::Artist(_) => render_artist(self, cx).into_any_element(),
            Route::Album(_) => render_album(self, cx).into_any_element(),
            Route::Import => render_import(self, cx).into_any_element(),
            Route::Settings => render_settings(self, cx).into_any_element(),
        };

        let show_player = self.current_track.is_some();
        let show_back = !self.nav_history.is_empty()
            && matches!(
                self.route,
                Route::Album(_) | Route::Collection(_) | Route::Playlist(_)
            );

        // Smart frame pacing: idle ambient shader + timeline/timer run at 20–30 Hz via
        // `start_ambient_tick_loop`; scroll/hover/click/resize still paint natively at full 180 Hz.

        div()
            .id("cosmos-root")
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .size_full()
            .flex()
            .flex_col()
            .bg(c(BG_BASE))
            .font_family("Inter Cosmos")
            .overflow_hidden()
            // Native D3D11 HLSL atmospheric backdrop (full resolution, 0ms startup, true 180 Hz!)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .bg(vibe_backdrop_bg()),
            )
            // Continuous full-height sidebar background extending all the way down behind PlayerBar
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .bottom_0()
                    .w(px(216.))
                    .bg(c(BG_SIDEBAR))
                    .shadow(vec![gpui::BoxShadow::new(px(4.), px(0.), c(0x00000048))
                        .blur_radius(px(16.))]),
            )
            // Foreground workspace
            .child(
                div()
                    .relative()
                    .flex_1()
                    .w_full()
                    .flex()
                    .flex_row()
                    .overflow_hidden()
                    .child(render_sidebar(self, cx))
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            // Minimal topbar: back button is a SIBLING of drag region so Windows never swallows clicks!
                            .child(
                                div()
                                    .w_full()
                                    .h(if show_back { px(40.) } else { px(16.) })
                                    .flex_shrink_0()
                                    .px(px(24.))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .when(show_back, |el| {
                                        el.child(
                                            div()
                                                .id("btn-nav-back")
                                                .size(px(30.))
                                                .rounded_full()
                                                .bg(c(0xffffff16))
                                                .hover(|s| s.bg(c(0xffffff26)))
                                                .cursor_pointer()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.go_back(cx);
                                                }))
                                                .child(icons::icon(
                                                    icons::ARROW_LEFT,
                                                    14.0,
                                                    c(TEXT_SECONDARY),
                                                )),
                                        )
                                    })
                                    .child(
                                        div()
                                            .flex_1()
                                            .h_full()
                                            .window_control_area(WindowControlArea::Drag),
                                    ),
                            )
                            .child({
                                let uses_virtual_list = matches!(
                                    self.route,
                                    Route::Likes
                                        | Route::History
                                        | Route::Playlist(_)
                                        | Route::Album(_)
                                        | Route::Collection(_)
                                );
                                if uses_virtual_list {
                                    div()
                                        .id("main-virtual-area")
                                        .flex_1()
                                        .w_full()
                                        .min_h_0()
                                        .flex()
                                        .flex_col()
                                        .overflow_hidden()
                                        .px(px(24.))
                                        .child(body)
                                        .into_any_element()
                                } else {
                                    div()
                                        .id("main-scroll-area")
                                        .flex_1()
                                        .w_full()
                                        .overflow_y_scroll()
                                        .px(px(24.))
                                        .pb(px(24.))
                                        .child(body)
                                        .into_any_element()
                                }
                            }),
                    ),
            )
            .when(show_player, |el| {
                el.child(
                    div()
                        .relative()
                        .w_full()
                        .child(render_player_bar(self, cx)),
                )
            })
            .when(self.lyrics_open && show_player, |el| {
                el.child(render_lyrics_dock(self, cx))
            })
            .when_some(self.transfer_modal.as_ref(), |el, mode| {
                el.child(render_transfer_modal(self, mode, cx))
            })
            .when_some(self.playlist_picker_track.as_ref(), |el, t| {
                el.child(render_playlist_picker_modal(self, t, cx))
            })
            .when(self.analog_modal_open, |el| {
                el.child(render_analog_modal(self, cx))
            })
    }
}

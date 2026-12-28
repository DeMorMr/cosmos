use crate::models::LyricsResult;
use regex::Regex;
use reqwest::Client;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::OnceLock;

#[derive(Debug, Clone)]
pub struct ItunesMeta {
    pub album: Option<String>,
    pub cover_url: Option<String>,
}

pub async fn itunes_lookup_meta(client: &Client, artist: &str, title: &str) -> Option<ItunesMeta> {
    let clean_a = strip_noise(artist);
    let clean_t = strip_noise(title);
    if clean_t.len() < 2 {
        return None;
    }
    let q = if clean_a.len() >= 2 {
        format!("{} {}", clean_a, clean_t)
    } else {
        clean_t.clone()
    };
    let url = format!(
        "https://itunes.apple.com/search?term={}&media=music&entity=song&country=RU&limit=8",
        urlencoding::encode(&q)
    );
    let r = client.get(&url).send().await.ok()?;
    let json: Value = r.json().await.ok()?;
    let results = json.get("results")?.as_array()?;

    // Strictly validate artist & title so random unrelated albums (e.g. Japanese compilations)
    // never overwrite SoundCloud track folders or ID3 tags!
    for item in results {
        let c_artist = item.get("artistName").and_then(|v| v.as_str()).unwrap_or("");
        let c_title = item.get("trackName").and_then(|v| v.as_str()).unwrap_or("");
        let (art_ok, _) = artist_matches(&clean_a, c_artist);
        let (title_ok, _) = title_matches(&clean_t, c_title);
        if !art_ok || !title_ok {
            continue;
        }
        let album = item
            .get("collectionName")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let cover_url = item
            .get("artworkUrl100")
            .and_then(|v| v.as_str())
            .map(|s| s.replace("100x100bb", "600x600bb"));
        return Some(ItunesMeta { album, cover_url });
    }
    None
}

fn strip_noise(s: &str) -> String {
    static BRACKET_RE: OnceLock<Regex> = OnceLock::new();
    static HASH_RE: OnceLock<Regex> = OnceLock::new();
    static FEAT_RE: OnceLock<Regex> = OnceLock::new();
    static PIPE_RE: OnceLock<Regex> = OnceLock::new();
    static MULTI_WS: OnceLock<Regex> = OnceLock::new();

    let bracket_re = BRACKET_RE.get_or_init(|| Regex::new(r"[\(\[\{][^\)\]\}]*[\)\]\}]").unwrap());
    let hash_re = HASH_RE.get_or_init(|| Regex::new(r"#\S+").unwrap());
    let feat_re = FEAT_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(feat\.?|ft\.?|prod\.?\s*by|prod\.?|official\s+(audio|video|lyric)|lyric\s+video|music\s+video|audio|video|explicit|visualizer|snippet|leak|hq|remaster(?:ed)?|free)\b.*$").unwrap()
    });
    let pipe_re = PIPE_RE.get_or_init(|| Regex::new(r"\|.*$").unwrap());
    let multi_ws = MULTI_WS.get_or_init(|| Regex::new(r"\s+").unwrap());

    let mut out = pipe_re.replace_all(s, "").to_string();
    out = hash_re.replace_all(&out, " ").to_string();
    out = bracket_re.replace_all(&out, " ").to_string();
    out = feat_re.replace_all(&out, " ").to_string();
    out = multi_ws.replace_all(&out, " ").trim().to_string();
    out.trim_matches(|c: char| matches!(c, '-' | '—' | '–' | ':' | '"' | '\'' | ' ' | '!' | '*'))
        .to_string()
}

fn normalize_compact(s: &str) -> String {
    strip_noise(s)
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn version_tags(s: &str) -> HashSet<&'static str> {
    let sl = s.to_lowercase();
    let mut tags = HashSet::new();
    for (kw, tag) in [
        ("slowed", "slowed"),
        ("reverb", "reverb"),
        ("sped up", "spedup"),
        ("speed up", "spedup"),
        ("nightcore", "spedup"),
        ("remix", "remix"),
        ("flip", "remix"),
        ("mashup", "remix"),
        ("acoustic", "acoustic"),
        ("live", "live"),
        ("instrumental", "instrumental"),
        ("demo", "demo"),
        ("cover", "cover"),
        ("pitch", "pitch"),
        ("8d", "8d"),
    ] {
        if sl.contains(kw) {
            tags.insert(tag);
        }
    }
    tags
}

fn tokenize(s: &str) -> HashSet<String> {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .filter(|w| {
            w.len() >= 2
                && !matches!(
                    *w,
                    "the" | "feat" | "ft" | "prod" | "by" | "and" | "with" | "remix" | "mix" | "music" | "official"
                )
        })
        .map(|w| w.to_string())
        .collect()
}

fn jaccard_ratio(a: &HashSet<String>, b: &HashSet<String>) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f32;
    let union = a.union(b).count() as f32;
    inter / union
}

fn artist_matches(target: &str, candidate: &str) -> (bool, f32) {
    let nt = normalize_compact(target);
    let nc = normalize_compact(candidate);
    if nt.is_empty() || nc.is_empty() {
        return (false, 0.0);
    }
    if nt == nc {
        return (true, 1.0);
    }

    // Handle collaboration lists like "Artist A, Artist B" or "Artist A & Artist B"
    let t_parts: Vec<String> = target
        .split(&[',', '&', '×', ';', '/'][..])
        .map(normalize_compact)
        .filter(|s| s.len() >= 2)
        .collect();
    let c_parts: Vec<String> = candidate
        .split(&[',', '&', '×', ';', '/'][..])
        .map(normalize_compact)
        .filter(|s| s.len() >= 2)
        .collect();

    for tp in &t_parts {
        for cp in &c_parts {
            if tp == cp {
                return (true, 0.95);
            }
            if tp.len() >= 4 && cp.len() >= 4 && (tp.contains(cp) || cp.contains(tp)) {
                let ratio = tp.len().min(cp.len()) as f32 / tp.len().max(cp.len()) as f32;
                if ratio >= 0.6 {
                    return (true, 0.85 * ratio + 0.1);
                }
            }
        }
    }

    let tt = tokenize(target);
    let ct = tokenize(candidate);
    let inter = tt.intersection(&ct).count();
    if inter == 0 {
        return (false, 0.0);
    }
    let jac = jaccard_ratio(&tt, &ct);
    let contain = inter as f32 / tt.len().min(ct.len()) as f32;
    if jac >= 0.5 || (contain >= 0.9 && inter >= 1 && nt.len().min(nc.len()) >= 4) {
        (true, jac.max(contain * 0.85))
    } else {
        (false, 0.0)
    }
}

fn title_matches(target: &str, candidate: &str) -> (bool, f32) {
    let nt = normalize_compact(target);
    let nc = normalize_compact(candidate);
    if nt.len() < 2 || nc.len() < 2 {
        return (false, 0.0);
    }
    if nt == nc {
        return (true, 1.0);
    }
    let tt = tokenize(target);
    let ct = tokenize(candidate);
    if tt.is_empty() || ct.is_empty() {
        return (false, 0.0);
    }
    let jac = jaccard_ratio(&tt, &ct);
    if jac >= 0.72 {
        (true, jac)
    } else {
        (false, jac)
    }
}

/// Strictly separates embedded "Artist <sep> Track" inside a SoundCloud title
/// for lyrics lookup ONLY:
/// - Spaced dash/hyphen/colon (" - ", " — ", " – ", " -- ", " : ") => ALWAYS (artist, track)
/// - Em-dash ("—"), en-dash ("–"), or double hyphen ("--") even without spaces => ALWAYS (artist, track)
/// - Single unspaced hyphen ("СЛОВО-СЛОВО") => NEVER split (stays part of the title!)
fn split_artist_title_for_lyrics(title: &str) -> Option<(String, String)> {
    // 1. Always split on long dashes / double hyphen (with or without surrounding spaces)
    for sep in ["—", "–", "--"] {
        if let Some((left, right)) = title.split_once(sep) {
            let l = left.trim();
            let r = right.trim();
            if !l.is_empty() && !r.is_empty() && l.len() <= 56 {
                return Some((l.to_string(), r.to_string()));
            }
        }
    }

    // 2. Split on spaced ASCII hyphen (" - ") or spaced colon (" : ")
    //    Regex guarantees unspaced "СЛОВО-СЛОВО" is NEVER split.
    static SPACED_RE: OnceLock<Regex> = OnceLock::new();
    let spaced_re = SPACED_RE.get_or_init(|| Regex::new(r"\s+[-:]\s+").unwrap());
    if let Some(m) = spaced_re.find(title) {
        let l = title[..m.start()].trim();
        let r = title[m.end()..].trim();
        if !l.is_empty() && !r.is_empty() && l.len() <= 56 {
            return Some((l.to_string(), r.to_string()));
        }
    }

    None
}

fn build_candidates(artist: &str, title: &str) -> Vec<(String, String)> {
    let mut cands: Vec<(String, String)> = Vec::new();
    let mut seen = HashSet::new();

    let mut push_cand = |a: String, t: String| {
        let ca = strip_noise(&a);
        let ct = strip_noise(&t);
        if ca.len() < 2 || ct.len() < 2 {
            return;
        }
        let key = format!("{}::{}", ca.to_lowercase(), ct.to_lowercase());
        if seen.insert(key) {
            cands.push((ca, ct));
        }
    };

    // 1. On SoundCloud, real "Artist - Title" is often stuffed inside `title`
    if let Some((l, r)) = split_artist_title_for_lyrics(title) {
        push_cand(l.clone(), r.clone());
        if let Some(first_a) = l.split(&[',', '&', '×', ';'][..]).next() {
            push_cand(first_a.trim().to_string(), r.clone());
        }
        // Also try uploader artist + right-hand title (handles "Track - Subtitle" or "feat - Title")
        push_cand(artist.to_string(), r);
    }

    // 2. Original (artist, title) cleaned — NEVER allow artist-less fallback!
    push_cand(artist.to_string(), title.to_string());
    if let Some(first_a) = artist.split(&[',', '&', '×', ';'][..]).next() {
        push_cand(first_a.trim().to_string(), title.to_string());
    }

    cands.truncate(6);
    cands
}

#[cfg(test)]
mod tests {
    use super::split_artist_title_for_lyrics;

    #[test]
    fn lyrics_separator_rules() {
        assert_eq!(
            split_artist_title_for_lyrics("СЛОВО - СЛОВО"),
            Some(("СЛОВО".into(), "СЛОВО".into()))
        );
        assert_eq!(split_artist_title_for_lyrics("СЛОВО-СЛОВО"), None);
        assert_eq!(split_artist_title_for_lyrics("MAKE-ME-SAD"), None);
        assert_eq!(
            split_artist_title_for_lyrics("ИСПОЛНИТЕЛЬ—ТРЕК"),
            Some(("ИСПОЛНИТЕЛЬ".into(), "ТРЕК".into()))
        );
        assert_eq!(
            split_artist_title_for_lyrics("ИСПОЛНИТЕЛЬ–ТРЕК"),
            Some(("ИСПОЛНИТЕЛЬ".into(), "ТРЕК".into()))
        );
        assert_eq!(
            split_artist_title_for_lyrics("ИСПОЛНИТЕЛЬ--ТРЕК"),
            Some(("ИСПОЛНИТЕЛЬ".into(), "ТРЕК".into()))
        );
        assert_eq!(
            split_artist_title_for_lyrics("ИСПОЛНИТЕЛЬ — ТРЕК-НАЗВАНИЕ"),
            Some(("ИСПОЛНИТЕЛЬ".into(), "ТРЕК-НАЗВАНИЕ".into()))
        );
    }
}

/// Strictly validates and scores a single LRCLIB candidate.
/// Rejects ANY entry without a verified artist match, verified title match,
/// compatible version tags, or tight duration proximity for synced lyrics.
fn score_lrclib_entry(
    entry: &Value,
    target_artist: &str,
    target_title: &str,
    raw_target_title: &str,
    target_duration: u64,
) -> (f32, Option<String>, Option<String>) {
    let mut synced = entry
        .get("syncedLyrics")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string());
    let plain = entry
        .get("plainLyrics")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string());

    if synced.is_none() && plain.is_none() {
        return (-1000.0, None, None);
    }

    let c_title = entry.get("trackName").and_then(|v| v.as_str()).unwrap_or("");
    let c_artist = entry.get("artistName").and_then(|v| v.as_str()).unwrap_or("");
    let c_dur = entry.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);

    // 1. HARD ARTIST GATE (eliminates Painhub -> Rauf & Faik, dexey! -> White Punk, etc.)
    let (art_ok, art_sim) = artist_matches(target_artist, c_artist);
    if !art_ok {
        return (-1000.0, None, None);
    }

    // 2. HARD TITLE GATE (Jaccard similarity, no loose single-word substring matches)
    let (title_ok, title_sim) = title_matches(target_title, c_title);
    if !title_ok {
        return (-1000.0, None, None);
    }

    // 3. VERSION COMPATIBILITY (e.g., slowed / sped up / remix / live / acoustic)
    let t_tags = version_tags(raw_target_title);
    let c_tags = version_tags(c_title);
    let tags_mismatch = t_tags != c_tags;

    // 4. HARD DURATION GATE
    let mut dur_score = 0.0f32;
    if target_duration > 0 && c_dur > 0.0 {
        let diff = (c_dur - target_duration as f64).abs();
        if diff > 20.0 {
            return (-1000.0, None, None);
        }
        // Only trust synced timestamps when duration is genuinely close!
        if diff > 6.5 {
            if diff <= 8.5 && art_sim >= 0.95 && title_sim >= 0.95 && !tags_mismatch {
                // borderline exact match
            } else {
                synced = None;
            }
        }
        if tags_mismatch {
            synced = None;
        }

        if diff <= 1.5 {
            dur_score = 40.0;
        } else if diff <= 3.0 {
            dur_score = 32.0;
        } else if diff <= 5.0 {
            dur_score = 22.0;
        } else if diff <= 8.0 {
            dur_score = 10.0;
        } else {
            dur_score = -10.0;
        }
    } else if tags_mismatch {
        synced = None;
    }

    if synced.is_none() && plain.is_none() {
        return (-1000.0, None, None);
    }

    let mut score = art_sim * 45.0 + title_sim * 45.0 + dur_score;
    if synced.is_some() {
        score += 18.0;
    } else {
        score += 4.0;
    }
    if tags_mismatch {
        score -= 20.0;
    }

    (score, synced, plain)
}

pub async fn fetch_lyrics(
    client: &Client,
    artist: &str,
    title: &str,
    duration_sec: u64,
) -> LyricsResult {
    let candidates = build_candidates(artist, title);
    if candidates.is_empty() {
        return LyricsResult {
            synced_lyrics: None,
            plain_lyrics: None,
            source: "LRCLIB".to_string(),
        };
    }

    let mut best_score = 75.0f32; // high confidence threshold: never show wrong artist's lyrics
    let mut best_result: Option<(Option<String>, Option<String>)> = None;

    // 1. Fast path: exact /api/get — STILL strictly validated!
    let primary = &candidates[0];
    let get_url = if duration_sec > 0 {
        format!(
            "https://lrclib.net/api/get?artist_name={}&track_name={}&duration={}",
            urlencoding::encode(&primary.0),
            urlencoding::encode(&primary.1),
            duration_sec
        )
    } else {
        format!(
            "https://lrclib.net/api/get?artist_name={}&track_name={}",
            urlencoding::encode(&primary.0),
            urlencoding::encode(&primary.1)
        )
    };

    if let Ok(resp) = client.get(&get_url).send().await {
        if resp.status().is_success() {
            if let Ok(j) = resp.json::<Value>().await {
                let (sc, synced, plain) = score_lrclib_entry(
                    &j,
                    &primary.0,
                    &primary.1,
                    title,
                    duration_sec,
                );
                if sc >= best_score {
                    if synced.is_some() {
                        return LyricsResult {
                            synced_lyrics: synced,
                            plain_lyrics: plain,
                            source: "LRCLIB".to_string(),
                        };
                    }
                    best_score = sc;
                    best_result = Some((synced, plain));
                }
            }
        }
    }

    // 2. Multi-candidate strict metadata search (artist + title + duration)
    for (ca, ct) in &candidates {
        let search_url = format!(
            "https://lrclib.net/api/search?track_name={}&artist_name={}",
            urlencoding::encode(ct),
            urlencoding::encode(ca)
        );

        if let Ok(resp) = client.get(&search_url).send().await {
            if resp.status().is_success() {
                if let Ok(arr) = resp.json::<Vec<Value>>().await {
                    for entry in arr.iter().take(20) {
                        let (sc, synced, plain) = score_lrclib_entry(
                            entry,
                            ca,
                            ct,
                            title,
                            duration_sec,
                        );
                        if sc > best_score {
                            best_score = sc;
                            best_result = Some((synced, plain));
                        }
                    }
                }
            }
        }

        if best_score >= 125.0 {
            if let Some((Some(_), _)) = best_result {
                break;
            }
        }
    }

    if let Some((synced, plain)) = best_result {
        return LyricsResult {
            synced_lyrics: synced,
            plain_lyrics: plain,
            source: "LRCLIB".to_string(),
        };
    }

    LyricsResult {
        synced_lyrics: None,
        plain_lyrics: None,
        source: "LRCLIB".to_string(),
    }
}

/// Keyless Genius search by a lyric line (discovered in Timoha589/Platter/LyricSearch.kt!).
/// Works great on Russian and English lyrics with zero accounts or API tokens.
pub async fn search_lyrics_genius(
    client: &Client,
    lyric_query: &str,
) -> Vec<crate::models::LyricSearchHit> {
    let q = lyric_query.trim();
    if q.len() < 3 {
        return vec![];
    }
    let url = format!(
        "https://genius.com/api/search/lyric?q={}&per_page=10",
        urlencoding::encode(q)
    );
    let resp = match client
        .get(&url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 CosmosPlayer/0.2.0",
        )
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r,
        _ => return vec![],
    };
    let json: Value = match resp.json().await {
        Ok(v) => v,
        Err(_) => return vec![],
    };

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let Some(sections) = json
        .get("response")
        .and_then(|r| r.get("sections"))
        .and_then(|s| s.as_array())
    else {
        return out;
    };

    for sec in sections {
        let Some(hits) = sec.get("hits").and_then(|h| h.as_array()) else {
            continue;
        };
        for hit in hits {
            let Some(res) = hit.get("result") else {
                continue;
            };
            let title = res
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let artist = res
                .get("artist_names")
                .or_else(|| res.get("primary_artist").and_then(|a| a.get("name")))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if title.is_empty() || artist.is_empty() {
                continue;
            }
            let dedup_key = format!("{}::{}", artist.to_lowercase(), title.to_lowercase());
            if !seen.insert(dedup_key) {
                continue;
            }
            let thumbnail_url = res
                .get("song_art_image_thumbnail_url")
                .or_else(|| res.get("header_image_thumbnail_url"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let genius_url = res
                .get("url")
                .and_then(|v| v.as_str())
                .filter(|u| u.starts_with("https://"))
                .map(|s| s.to_string());
            let snippet = hit
                .get("highlights")
                .and_then(|h| h.as_array())
                .and_then(|arr| {
                    arr.iter()
                        .find(|x| x.get("property").and_then(|p| p.as_str()) == Some("lyrics"))
                        .or_else(|| arr.first())
                })
                .and_then(|x| x.get("value"))
                .and_then(|v| v.as_str())
                .map(|s| s.replace('\n', " / ").trim().to_string())
                .unwrap_or_default();

            out.push(crate::models::LyricSearchHit {
                title,
                artist,
                thumbnail_url,
                snippet,
                genius_url,
            });
        }
    }
    out
}

/// Global MusicBrainz WS/2 rate limiter (strictly >= 1.1s between requests, keyless API).
fn mb_rate_limit_slot() -> std::time::Duration {
    static NEXT_MB_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    loop {
        let cur = NEXT_MB_MS.load(std::sync::atomic::Ordering::Relaxed);
        let target = cur.max(now_ms) + 1150;
        if NEXT_MB_MS
            .compare_exchange(
                cur,
                target,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::Relaxed,
            )
            .is_ok()
        {
            return std::time::Duration::from_millis(cur.saturating_sub(now_ms));
        }
    }
}

/// Keyless MusicBrainz WS/2 recording metadata enrichment (release, year, label, ISRC, genres).
/// Strictly obeys the 1 req/sec rate limit and requires a descriptive `User-Agent`.
pub async fn fetch_musicbrainz_meta(
    client: &Client,
    track_id: &str,
    artist: &str,
    title: &str,
) -> Option<crate::models::MusicBrainzMeta> {
    let (ca, ct) = if let Some((l, r)) = split_artist_title_for_lyrics(title) {
        (strip_noise(&l), strip_noise(&r))
    } else {
        (strip_noise(artist), strip_noise(title))
    };
    if ca.len() < 2 || ct.len() < 2 {
        return None;
    }

    let wait = mb_rate_limit_slot();
    if !wait.is_zero() {
        tokio::time::sleep(wait).await;
    }

    let lucene = format!("recording:\"{}\" AND artist:\"{}\"", ct.replace('"', ""), ca.replace('"', ""));
    let url = format!(
        "https://musicbrainz.org/ws/2/recording/?query={}&fmt=json&limit=5",
        urlencoding::encode(&lucene)
    );
    let resp = client
        .get(&url)
        .header(
            "User-Agent",
            concat!("CosmosMusicPlayer/", env!("CARGO_PKG_VERSION"), " (https://github.com/cosmos-player)"),
        )
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: Value = resp.json().await.ok()?;
    let recs = json.get("recordings")?.as_array()?;

    for rec in recs {
        let score = rec.get("score").and_then(|v| v.as_u64()).unwrap_or(0);
        if score < 70 {
            continue;
        }
        let rec_title = rec.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let rec_artist = rec
            .get("artist-credit")
            .and_then(|a| a.as_array())
            .and_then(|arr| arr.first())
            .and_then(|x| x.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let (a_ok, _) = artist_matches(&ca, rec_artist);
        let (t_ok, _) = title_matches(&ct, rec_title);
        if !a_ok || !t_ok {
            continue;
        }

        let recording_id = rec.get("id").and_then(|v| v.as_str()).map(|s| s.to_string());
        let first_rel = rec
            .get("releases")
            .and_then(|r| r.as_array())
            .and_then(|arr| arr.first());
        let release_title = first_rel
            .and_then(|r| r.get("title"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let release_year = first_rel
            .and_then(|r| r.get("date"))
            .and_then(|v| v.as_str())
            .and_then(|d| d.get(0..4))
            .filter(|y| y.chars().all(|c| c.is_ascii_digit()))
            .map(|s| s.to_string())
            .or_else(|| {
                rec.get("first-release-date")
                    .and_then(|v| v.as_str())
                    .and_then(|d| d.get(0..4))
                    .filter(|y| y.chars().all(|c| c.is_ascii_digit()))
                    .map(|s| s.to_string())
            });
        let label = first_rel
            .and_then(|r| r.get("label-info"))
            .and_then(|l| l.as_array())
            .and_then(|arr| arr.first())
            .and_then(|x| x.get("label"))
            .and_then(|l| l.get("name"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let isrc = rec
            .get("isrcs")
            .and_then(|a| a.as_array())
            .and_then(|arr| arr.first())
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let genres: Vec<String> = rec
            .get("tags")
            .and_then(|t| t.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.get("name").and_then(|v| v.as_str()))
                    .take(4)
                    .map(|s| s.to_string())
                    .collect()
            })
            .unwrap_or_default();

        return Some(crate::models::MusicBrainzMeta {
            track_id: track_id.to_string(),
            recording_id,
            canonical_title: if rec_title.is_empty() {
                None
            } else {
                Some(rec_title.to_string())
            },
            canonical_artist: if rec_artist.is_empty() {
                None
            } else {
                Some(rec_artist.to_string())
            },
            release_title,
            release_year,
            label,
            isrc,
            genres,
            updated_at: chrono::Utc::now().timestamp(),
        });
    }
    None
}

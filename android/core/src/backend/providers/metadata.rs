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

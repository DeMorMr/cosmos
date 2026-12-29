package com.cosmos.kt.data

import org.json.JSONArray
import org.json.JSONObject

enum class VibeStyle(val key: String, val index: Float) {
    Silk("silk", 0f),
    Caustics("caustics", 1f),
    Aurora("aurora", 2f),
    Mercury("mercury", 3f),
    Nebula("nebula", 4f),
    Drift("drift", 5f);

    companion object {
        val ALL = entries.toList()
        fun fromKey(raw: String): VibeStyle = when (raw.trim().lowercase()) {
            "caustics" -> Caustics
            "aurora" -> Aurora
            "mercury" -> Mercury
            "nebula" -> Nebula
            "drift" -> Drift
            "silk" -> Silk
            else -> Mercury
        }
    }
}

enum class RepeatMode { Off, All, One }
enum class SheetTab { Player, Lyrics, Similar }

sealed interface AppRoute {
    data object Home : AppRoute
    data object Search : AppRoute
    data object Likes : AppRoute
    data object Downloads : AppRoute
    data object Library : AppRoute
    data object History : AppRoute
    data object Equalizer : AppRoute
    data object Settings : AppRoute
    data object Import : AppRoute
    data class Collection(val index: Int) : AppRoute
    data class Playlist(val id: String) : AppRoute
    data class Artist(val id: String) : AppRoute
    data class Album(val id: String) : AppRoute
}

data class Track(
    val id: String,
    val title: String,
    val artist: String,
    val artistId: String?,
    val album: String?,
    val coverUrl: String?,
    val durationSec: Long,
    val explicit: Boolean,
    val rawJson: String,
)

data class ArtistSummary(
    val id: String,
    val name: String,
    val avatarUrl: String?,
    val followersCount: Long,
    val trackCount: Long,
)

data class AlbumSummary(
    val id: String,
    val title: String,
    val artist: String,
    val artistId: String?,
    val coverUrl: String?,
    val trackCount: Long,
)

data class HomeCollection(
    val id: String,
    val title: String,
    val subtitle: String,
    val coverUrl: String?,
    val tracks: List<Track>,
) {
    fun bestCoverUrl(): String? {
        if (!coverUrl.isNullOrBlank()) return thumbUrl(coverUrl)
        return tracks.firstNotNullOfOrNull { it.coverUrl?.takeIf(String::isNotBlank)?.let(::thumbUrl) }
    }
}

data class HomeFeed(
    val collections: List<HomeCollection>,
    val recentAndLiked: List<Track>,
    val waveSeedTracks: List<Track>,
)

data class PlaylistModel(
    val id: String,
    val name: String,
    val trackCount: Int,
    val tracks: List<Track>,
)

data class DownloadRecord(
    val id: String,
    val trackId: String,
    val title: String,
    val artist: String,
    val durationSec: Long,
    val filePath: String,
)

data class AppSettingsModel(
    val quality: String = "128",
    val eqEnabled: Boolean = true,
    val eqPreset: String = "Flat",
    val eqBands: List<Float> = List(10) { 0f },
    val vibeStyle: VibeStyle = VibeStyle.Mercury,
    val vibeIntensity: Float = 0.85f,
    val vibeDither: Boolean = true,
    val rawJson: String = "",
)

data class RichSearchResponse(
    val topArtist: ArtistSummary?,
    val artists: List<ArtistSummary>,
    val albums: List<AlbumSummary>,
    val tracks: List<Track>,
)

data class ArtistProfile(
    val artist: ArtistSummary,
    val topTracks: List<Track>,
    val tracks: List<Track>,
    val albums: List<AlbumSummary>,
)

data class AlbumDetail(
    val album: AlbumSummary,
    val tracks: List<Track>,
)

data class LyricsResult(
    val syncedLyrics: String?,
    val plainLyrics: String?,
    val source: String,
)

data class QrMatrix(val side: Int, val bits: String)

sealed interface TransferModalState {
    data class Export(
        val title: String,
        val link: String,
        val trackCount: Int,
        val qr: QrMatrix?,
        val copied: Boolean = false,
    ) : TransferModalState

    data class Import(
        val targetLikes: Boolean,
        val input: String = "",
        val busy: Boolean = false,
        val statusOk: String? = null,
        val statusErr: String? = null,
    ) : TransferModalState
}

fun thumbUrl(url: String): String {
    val u = if (url.startsWith("http://")) "https://" + url.removePrefix("http://") else url
    return if (u.contains("sndcdn.com")) {
        u.replace("-t500x500.", "-t200x200.")
            .replace("-original.", "-t200x200.")
            .replace("-t300x300.", "-t200x200.")
    } else u
}

fun heroUrl(url: String): String {
    val u = if (url.startsWith("http://")) "https://" + url.removePrefix("http://") else url
    return if (u.contains("sndcdn.com")) {
        u.replace("-large.", "-t500x500.")
            .replace("-t200x200.", "-t500x500.")
    } else u
}

object JsonParsers {
    private fun JSONObject.optStr(key: String): String? =
        if (has(key) && !isNull(key)) optString(key).takeIf { it.isNotEmpty() } else null

    fun parseTrack(o: JSONObject): Track = Track(
        id = o.optString("id"),
        title = o.optString("title"),
        artist = o.optString("artist"),
        artistId = o.optStr("artistId"),
        album = o.optStr("album"),
        coverUrl = o.optStr("coverUrl"),
        durationSec = o.optLong("durationSec", 0L),
        explicit = o.optBoolean("explicit", false),
        rawJson = o.toString(),
    )

    fun parseTracks(arr: JSONArray?): List<Track> {
        if (arr == null) return emptyList()
        return List(arr.length()) { parseTrack(arr.getJSONObject(it)) }
    }

    fun parseArtist(o: JSONObject): ArtistSummary = ArtistSummary(
        id = o.optString("id"),
        name = o.optString("name"),
        avatarUrl = o.optStr("avatarUrl"),
        followersCount = o.optLong("followersCount", 0L),
        trackCount = o.optLong("trackCount", 0L),
    )

    fun parseAlbum(o: JSONObject): AlbumSummary = AlbumSummary(
        id = o.optString("id"),
        title = o.optString("title"),
        artist = o.optString("artist"),
        artistId = o.optStr("artistId"),
        coverUrl = o.optStr("coverUrl"),
        trackCount = o.optLong("trackCount", 0L),
    )

    fun parseHomeFeed(raw: String): HomeFeed? {
        if (raw.isBlank() || raw == "null") return null
        val o = JSONObject(raw)
        if (o.has("error")) return null
        val colsArr = o.optJSONArray("collections") ?: return null
        val cols = List(colsArr.length()) { i ->
            val c = colsArr.getJSONObject(i)
            HomeCollection(
                id = c.optString("id"),
                title = c.optString("title"),
                subtitle = c.optString("subtitle"),
                coverUrl = c.optStr("coverUrl"),
                tracks = parseTracks(c.optJSONArray("tracks")),
            )
        }
        return HomeFeed(
            collections = cols,
            recentAndLiked = parseTracks(o.optJSONArray("recentAndLiked") ?: o.optJSONArray("recent_and_liked")),
            waveSeedTracks = parseTracks(o.optJSONArray("waveSeedTracks") ?: o.optJSONArray("wave_seed_tracks")),
        )
    }

    fun parsePlaylists(arr: JSONArray?): List<PlaylistModel> {
        if (arr == null) return emptyList()
        return List(arr.length()) { i ->
            val p = arr.getJSONObject(i)
            val ts = parseTracks(p.optJSONArray("tracks"))
            PlaylistModel(
                id = p.optString("id"),
                name = p.optString("name"),
                trackCount = p.optInt("trackCount", ts.size),
                tracks = ts,
            )
        }
    }

    fun parseDownloads(arr: JSONArray?): List<DownloadRecord> {
        if (arr == null) return emptyList()
        return List(arr.length()) { i ->
            val d = arr.getJSONObject(i)
            DownloadRecord(
                id = d.optString("id"),
                trackId = d.optString("trackId"),
                title = d.optString("title"),
                artist = d.optString("artist"),
                durationSec = d.optLong("durationSec", 0L),
                filePath = d.optString("filePath"),
            )
        }
    }

    fun parseSettings(o: JSONObject?): AppSettingsModel {
        if (o == null) return AppSettingsModel()
        val bandsArr = o.optJSONArray("eqBands")
        val bands = if (bandsArr != null && bandsArr.length() == 10) {
            List(10) { bandsArr.optDouble(it, 0.0).toFloat() }
        } else List(10) { 0f }
        return AppSettingsModel(
            quality = o.optString("quality", "128"),
            eqEnabled = o.optBoolean("eqEnabled", true),
            eqPreset = o.optString("eqPreset", "Flat"),
            eqBands = bands,
            vibeStyle = VibeStyle.fromKey(o.optString("vibeStyle", "mercury")),
            vibeIntensity = o.optDouble("vibeIntensity", 0.85).toFloat(),
            vibeDither = o.optBoolean("vibeDither", true),
            rawJson = o.toString(),
        )
    }

    fun settingsToJson(s: AppSettingsModel): String {
        val base = try {
            if (s.rawJson.isNotBlank()) JSONObject(s.rawJson) else JSONObject()
        } catch (_: Throwable) {
            JSONObject()
        }
        base.put("downloadDir", base.optString("downloadDir", ""))
        base.put("quality", s.quality)
        base.put("defaultPlatform", base.optString("defaultPlatform", "sound_cloud"))
        base.put("eqEnabled", s.eqEnabled)
        base.put("eqPreset", s.eqPreset)
        base.put("eqBands", JSONArray().apply { s.eqBands.forEach { put(it.toDouble()) } })
        base.put("vibeEnabled", true)
        base.put("vibeIntensity", s.vibeIntensity.toDouble())
        base.put("vibeStyle", s.vibeStyle.key)
        base.put("vibeDither", s.vibeDither)
        return base.toString()
    }

    fun parseSearch(raw: String): RichSearchResponse? {
        val o = JSONObject(raw)
        if (o.has("error")) return null
        val artistsArr = o.optJSONArray("artists")
        val albumsArr = o.optJSONArray("albums")
        return RichSearchResponse(
            topArtist = o.optJSONObject("topArtist")?.let(::parseArtist),
            artists = if (artistsArr != null) List(artistsArr.length()) { parseArtist(artistsArr.getJSONObject(it)) } else emptyList(),
            albums = if (albumsArr != null) List(albumsArr.length()) { parseAlbum(albumsArr.getJSONObject(it)) } else emptyList(),
            tracks = parseTracks(o.optJSONArray("tracks")),
        )
    }

    fun parseArtistProfile(raw: String): ArtistProfile? {
        val o = JSONObject(raw)
        if (o.has("error")) return null
        val aObj = o.optJSONObject("artist") ?: return null
        val albsArr = o.optJSONArray("albums")
        return ArtistProfile(
            artist = parseArtist(aObj),
            topTracks = parseTracks(o.optJSONArray("topTracks")),
            tracks = parseTracks(o.optJSONArray("tracks")),
            albums = if (albsArr != null) List(albsArr.length()) { parseAlbum(albsArr.getJSONObject(it)) } else emptyList(),
        )
    }

    fun parseAlbumDetail(raw: String): AlbumDetail? {
        val o = JSONObject(raw)
        if (o.has("error")) return null
        val aObj = o.optJSONObject("album") ?: return null
        return AlbumDetail(
            album = parseAlbum(aObj),
            tracks = parseTracks(o.optJSONArray("tracks")),
        )
    }

    fun parseLyrics(raw: String): LyricsResult? {
        val o = JSONObject(raw)
        if (o.has("error")) return null
        return LyricsResult(
            syncedLyrics = o.optStr("syncedLyrics"),
            plainLyrics = o.optStr("plainLyrics"),
            source = o.optString("source"),
        )
    }
}

package com.cosmos.kt.data

object CosmosCore {
    init {
        System.loadLibrary("cosmos_core")
    }

    external fun nativeInit(filesDir: String): String
    external fun nativeGetCachedHome(): String
    external fun nativeFetchHome(): String
    external fun nativeGetMyWave(excludeJson: String, reset: Boolean): String
    external fun nativeSearchRich(query: String): String
    external fun nativeGetArtistProfile(artistId: String): String
    external fun nativeGetArtistWave(artistId: String): String
    external fun nativeGetAlbumDetail(albumId: String): String
    external fun nativeGetSimilarTracks(trackJson: String): String
    external fun nativeResolveStreamUrl(trackJson: String): String
    external fun nativeFetchLyrics(artist: String, title: String, durationSec: Long): String
    external fun nativeGetSnapshot(): String
    external fun nativeToggleLike(trackJson: String): String
    external fun nativeRecordHistory(trackJson: String): String
    external fun nativeSaveSettings(settingsJson: String): String
    external fun nativeExportLink(kind: String): String
    external fun nativeImportLink(link: String, targetLikes: Boolean): String
    external fun nativeRecordListen(
        trackJson: String,
        listenedSec: Double,
        durationSec: Double,
        completed: Boolean,
        skipped: Boolean,
    )
    external fun nativeCreatePlaylist(name: String): String
    external fun nativeDeletePlaylist(playlistId: String): String
    external fun nativeAddToPlaylist(playlistId: String, trackJson: String): String
    external fun nativeRemoveFromPlaylist(playlistId: String, trackId: String): String
    external fun nativeClonePlaylist(name: String, tracksJson: String): String
    external fun nativeImportExternal(kind: String, input: String, destMode: String, destValue: String): String
}

# Third-Party Notices

Cosmos's own source code is licensed under the [MIT License](LICENSE). All third-party components, fonts, and libraries remain under their respective licenses.

## Bundled & Modified Components

- **Inter Cosmos** (modified from **Inter v4.1**, © 2016 The Inter Project Authors, https://github.com/rsms/inter)
  - License: [SIL Open Font License 1.1](desktop/assets/fonts/OFL-Inter.txt) (also in [android/OFL-Inter.txt](android/OFL-Inter.txt))
  - Modifications: renamed family and WWS metadata to `Inter Cosmos`, applied `-0.018em` tracking, `0.945×` vertical scaling on uppercase/digits, and cleared stale hinting bytecode. No Reserved Font Name is used. The font software may not be sold by itself.

- **gpui_renderer_d3d11** (© 2022–2025 Zed Industries, Inc.)
  - License: [Apache License 2.0](desktop/vendor/gpui_renderer_d3d11/LICENSE-APACHE)
  - Modifications: added custom `VibeParams` constant buffer, procedural ambient HLSL shaders, and a `1/3`-resolution offscreen backdrop pre-render pass with bilinear upscale.

- **UI Icon Paths** (Lucide-derived vector geometry)
  - License: ISC License (https://github.com/lucide-icons/lucide/blob/main/LICENSE)
  - Stylized platform glyphs used in the Import hub are minimal original monochrome vector marks for identification only and do not imply endorsement or affiliation.

## Major Dependencies (Resolved via Cargo / Gradle)

- **Desktop (Rust):** `gpui`, `gpui_platform` (Apache-2.0), `rodio` (MIT / Apache-2.0), `symphonia` (MPL-2.0), `tokio`, `reqwest`, `serde`, `serde_json`, `regex`, `chrono`, `uuid`, `image`, `flate2`, `base64`, `qrcode`, `parking_lot` (MIT / Apache-2.0), `rusqlite` (MIT), `souvlaki` (MIT), `windows` (MIT / Apache-2.0).
- **Android (Kotlin / Rust JNI):** `androidx.*`, Jetpack Compose, Media3 / ExoPlayer (Apache-2.0), `kotlinx-coroutines` (Apache-2.0), Coil (Apache-2.0), plus the shared Rust core crates listed above.

## Trademarks & External Services

Cosmos is an independent, unofficial client. It is not affiliated with, endorsed by, sponsored by, or connected to **SoundCloud**, **Яндекс Музыка (Yandex Music)**, **Spotify**, **Genius**, **LRCLIB**, **MusicBrainz**, or **Discord**. All trademarks, service marks, trade names, logos, and media belong to their respective owners.

## Media, DRM & Token Policy

- Cosmos does **not** host, mirror, index on its own servers, or redistribute copyrighted audio files or album artwork.
- Cosmos does **not** bypass DRM protections or paywalls.
- Repository screenshots (`docs/media/preview-*.png`) contain monochrome interface placeholders only — no copyrighted album covers, track titles, artist names, or lyrics.
- Optional OAuth tokens entered by the user for library import (e.g., Яндекс Музыка) are processed locally in volatile memory only during the import request and are never written to disk, logged, or transmitted to any project-owned server.
- Users are solely responsible for complying with the Terms of Service of third-party services and applicable local laws.

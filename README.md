<div align="center">

<img src="docs/media/logo-star.gif" width="84" alt="Cosmos" />

<br />

<img src="docs/media/title-cosmos.png" height="44" alt="cosmos" />

<p>Аудиоплеер для Windows (x64) и Android (arm64-v8a). Работает без токенов и аккаунтов.</p>

<p>
  <img src="docs/media/badge-windows-x64.png" height="28" alt="Windows x64" />
  &nbsp;&nbsp;&nbsp;&nbsp;
  <img src="docs/media/badge-android-arm64.png" height="28" alt="Android arm64-v8a" />
  <br />
  <img src="docs/media/badge-desktop-gpui.png" height="28" alt="Desktop Rust + GPUI" />
  &nbsp;&nbsp;&nbsp;&nbsp;
  <img src="docs/media/badge-mobile-kotlin.png" height="28" alt="Mobile Kotlin + Compose" />
</p>

</div>

<p><img src="docs/media/divider.png" width="100%" alt="" /></p>

<p><img src="docs/media/section-features.png" height="30" alt="Возможности" /></p>

<p><img src="docs/media/sub-wave.png" height="22" alt="«Моя волна», подборки и поиск" /></p>

<p><img src="docs/media/preview-wave.png" width="680" alt="Превью: Моя волна" /></p>

- **«Моя волна»** — поток рекомендаций с защитой от повторов и чередованием артистов.
- **Поиск** по трекам, исполнителям, альбомам и плейлистам.
- **Поиск по строчке текста (Genius)** на русском и английском.
- **Подборки и чарты** на главном экране с кэшированием в SQLite.

<br />

<p><img src="docs/media/sub-automix.png" height="22" alt="AutoMix и эквалайзер" /></p>

<p><img src="docs/media/preview-automix.png" width="680" alt="Превью: Эквалайзер и AutoMix" /></p>

- **Две деки на ПК:** кроссфейд между треками (4–12 с).
- **EQ-сведение баса (160 Гц)** при переходе между треками.
- **Key Match:** подстройка питча уходящего трека под тональность следующего (±3 полутона).
- **Переход по тихому аутро** и опциональный микро-статтер.
- **10-полосный стерео-EQ** (32 Гц – 16 кГц) на biquad-фильтрах в ПК и Android-версии.

<br />

<p><img src="docs/media/sub-lyrics.png" height="22" alt="Тексты и Discord Rich Presence" /></p>

<p><img src="docs/media/preview-lyrics.png" width="680" alt="Превью: Тексты и Discord Rich Presence" /></p>

- **Синхронный текст (LRC):** подсветка строки, автоскролл и перемотка по клику.
- **Фильтрация совпадений** по артисту, названию, версии и длительности.
- **MusicBrainz:** релиз, год, лейбл и ISRC с локальным кэшем.
- **Discord Rich Presence:** статус с прогрессом трека, режимами отображения и приглашениями.

<br />

<p><img src="docs/media/sub-offline.png" height="22" alt="Оффлайн и перенос библиотеки" /></p>

<p><img src="docs/media/preview-offline.png" width="680" alt="Превью: Импорт и перенос библиотеки" /></p>
<p><img src="docs/media/preview-playlist.png" width="680" alt="Превью: Плейлист и оффлайн" /></p>

- **Загрузки MP3 (128 / 192 / 320k)** для прослушивания без сети и «Скачать все» в любимых и плейлистах.
- **Импорт из SoundCloud (`@username` / ссылка), Яндекс Музыки (публичные плейлисты и OAuth-лайки) и Spotify (публичные плейлисты и альбомы)** — выбор места сохранения (новый плейлист по умолчанию, любимые или существующий плейлист).
- **Клонирование чужих плейлистов и альбомов** в библиотеку одной кнопкой.
- **Перенос через `cosmos://` и QR-код:** экспорт/импорт любимых треков и плейлистов.
- **Виртуализация длинных списков** (`uniform_list` на ПК, `LazyColumn` на Android) для плавного скролла на 1600+ треках.
- **Обновления через GitHub Releases** и создание ярлыков в меню Пуск / на рабочем столе (в настройках ПК-версии).
- **Фоновый декодер на ПК** с кольцевым буфером для стабильного воспроизведения по Bluetooth.

<br />

<p><img src="docs/media/sub-android.png" height="22" alt="Android-клиент" /></p>

<p><img src="docs/media/preview-android.png" width="240" alt="Превью: Android-клиент" /></p>

Kotlin + Jetpack Compose + Media3/ExoPlayer поверх общего Rust-ядра (`cosmos-core`, JNI):

- Фоновый рендер на `GLSurfaceView` с `EvenOdd`-вырезами.
- Анимация логотипа в отдельном `SurfaceView`.
- Адаптивное разрешение буфера (`1/3` от ширины экрана).
- Импорт из SoundCloud, Яндекс Музыки и Spotify в разделе «Медиатека».
- Стабильное фоновое воспроизведение при выключенном экране (`WAKE_LOCK` + `WAKE_MODE_NETWORK`).
- Поддержка уведомлений и экрана блокировки (`MediaSession`).

<p><img src="docs/media/divider.png" width="100%" alt="" /></p>

<p><img src="docs/media/section-structure.png" height="30" alt="Структура" /></p>

```text
cosmos/
├── desktop/        # ПК-версия (Rust + GPUI 0.3.0 + D3D11 + Rodio/Symphonia)
├── android/        # Android-версия (Kotlin + Jetpack Compose + Media3 + Rust JNI)
│   └── core/       # Общее Rust-ядро (libcosmos_core.so)
└── docs/media/     # Логотип и медиафайлы
```

<p><img src="docs/media/divider.png" width="100%" alt="" /></p>

<p><img src="docs/media/section-build.png" height="30" alt="Сборка" /></p>

<p><img src="docs/media/sub-build-win.png" height="22" alt="Windows (x64)" /></p>

```powershell
cd desktop
cargo build --release
```

Бинарник: `desktop/target/release/cosmos-gpui.exe`.

<br />

<p><img src="docs/media/sub-build-android.png" height="22" alt="Android (arm64-v8a)" /></p>

```powershell
cd android/core
cargo build --target aarch64-linux-android --release
Copy-Item -Force target/aarch64-linux-android/release/libcosmos_core.so ../app/src/main/jniLibs/arm64-v8a/libcosmos_core.so

cd ..
.\gradlew.bat assembleRelease
```

> В `android/app/build.gradle.kts` для локальной сборки стоит `debug`-подпись. Для публичного релиза подключите свой release keystore.

<p><img src="docs/media/divider.png" width="100%" alt="" /></p>

<p><img src="docs/media/section-license.png" height="30" alt="Лицензия и отказ от ответственности" /></p>

Исходный код распространяется под лицензией [MIT](LICENSE). Сторонние компоненты сохраняют свои лицензии:

- **Inter Cosmos** (модификация Inter v4.1) — [SIL Open Font License 1.1](desktop/assets/fonts/OFL-Inter.txt)
- **gpui_renderer_d3d11** — [Apache-2.0](desktop/vendor/gpui_renderer_d3d11/LICENSE-APACHE)

**Отказ от ответственности.** Cosmos — независимый неофициальный клиент. Проект не связан с SoundCloud, Genius, MusicBrainz или Discord, не одобрен и не спонсируется ими. Все товарные знаки, логотипы и медиаматериалы принадлежат их правообладателям.

Приложение не хранит и не распространяет аудиофайлы на собственных серверах — воспроизведение идёт напрямую из публично доступных сторонних источников. Ответственность за соблюдение условий использования этих сервисов и местного законодательства лежит на пользователе.

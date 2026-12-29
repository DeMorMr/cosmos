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

- **«Моя волна»** — бесконечный поток под твой вкус без надоедливых повторов и залипания на одном артисте.
- **Умный поиск** — сразу находит треки, артистов, альбомы и чужие плейлисты, без лишних переходов.
- **Поиск по строчке из памяти** — вспомнил пару слов из песни (на русском или английском), и Cosmos найдёт сам трек.
- **Готовые подборки и чарты** — главное меню открывается мгновенно, чтобы музыка начиналась сразу, а не после загрузки.

<br />

<p><img src="docs/media/sub-automix.png" height="22" alt="AutoMix и эквалайзер" /></p>

<p><img src="docs/media/preview-automix.png" width="680" alt="Превью: Эквалайзер и AutoMix" /></p>

- **Плавные переходы как у диджея:** треки не обрываются резко, а мягко перетекают друг в друга (можно выбрать длительность от 4 до 12 секунд).
- **Без каши на стыках:** бас уходящего трека аккуратно уступает место новому, поэтому переходы звучат чисто.
- **Совпадение по тональности:** следующий трек подхватывает настроение предыдущего без фальши и резкого контраста.
- **Пропуск тишины в конце:** если у трека долгое пустое аутро, следующий стартует раньше.
- **Настоящий 10-полосный эквалайзер** на ПК и Android — от глубокого саб-баса до верхов, включая эффект «под водой», который реально работает, а не для галочки.

<br />

<p><img src="docs/media/sub-lyrics.png" height="22" alt="Тексты и Discord Rich Presence" /></p>

<p><img src="docs/media/preview-lyrics.png" width="680" alt="Превью: Тексты и Discord Rich Presence" /></p>

- **Текст идёт за музыкой:** активная строчка подсвечивается, прокрутка едет сама, а клик по любой фразе сразу перематывает туда трек.
- **Точные тексты без мусора:** никаких случайных каверов и несовпадающих версий — отбирается именно тот релиз, который сейчас играет.
- **Инфо о релизе:** год, альбом, лейбл и детали трека всегда под рукой.
- **Красивый статус в Discord:** друзья видят, что играет, с живым прогрессом и возможностью пригласить к прослушиванию.

<br />

<p><img src="docs/media/sub-offline.png" height="22" alt="Оффлайн и перенос библиотеки" /></p>

<p><img src="docs/media/preview-offline.png" width="680" alt="Превью: Импорт и перенос библиотеки" /></p>
<p><img src="docs/media/preview-playlist.png" width="680" alt="Превью: Плейлист и оффлайн" /></p>

- **Оффлайн без ограничений:** сохраняй любимые треки и целые плейлисты одной кнопкой «Скачать все» в выбранном качестве MP3 (128 / 192 / 320k).
- **Быстрый переезд с других площадок:** импортируй лайки и плейлисты из SoundCloud, Яндекс Музыки и Spotify — сразу в новый плейлист, существующий или «Любимые».
- **Чужие плейлисты — в один клик к себе:** нашёл годный микс в поиске — сохранил копию прямо в свою библиотеку.
- **Удобный обмен между устройствами:** переноси любимые треки и плейлисты короткой ссылкой `cosmos://` или QR-кодом — без аккаунтов и паролей.
- **Плавный скролл даже на 1600+ треках** — никаких фризов и подлагиваний при прокрутке больших плейлистов.
- **Стабильный звук по Bluetooth** без пропусков и щелчков, плюс автообновления и создание ярлыков прямо из настроек.

<br />

<p><img src="docs/media/sub-android.png" height="22" alt="Android-клиент" /></p>

<p><img src="docs/media/preview-android.png" width="240" alt="Превью: Android-клиент" /></p>

Полноценное мобильное приложение с тем же удобством, что и на ПК:

- **Бережёт батарею и не греет телефон** — плавные живые фоны и анимации работают легко даже на бюджетных смартфонах.
- **Музыка не обрывается при выключенном экране**, а при отключении наушников мгновенно ставится на паузу и не включается сама по себе.
- **Импорт из SoundCloud, Яндекс Музыки и Spotify** прямо с телефона в разделе «Медиатека».
- **Удобное управление** с экрана блокировки, из шторки уведомлений и кнопками на гарнитуре.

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

Исходный код Cosmos распространяется под лицензией [MIT](LICENSE). Уведомления об изменениях и лицензиях сторонних компонентов собраны в [NOTICE](NOTICE) и [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md):

- **Inter Cosmos** (модификация Inter v4.1) — [SIL Open Font License 1.1](desktop/assets/fonts/OFL-Inter.txt)
- **gpui_renderer_d3d11** (с изменениями Cosmos) — [Apache-2.0](desktop/vendor/gpui_renderer_d3d11/LICENSE-APACHE)

**Отказ от ответственности.** Cosmos — независимый неофициальный клиент. Проект не связан с **SoundCloud**, **Яндекс Музыкой**, **Spotify**, **Genius**, **LRCLIB**, **MusicBrainz** или **Discord**, не одобрен и не спонсируется ими. Все товарные знаки, логотипы и медиаматериалы принадлежат их правообладателям.

- Приложение **не хранит и не распространяет** аудиофайлы и обложки на собственных серверах — воспроизведение идёт напрямую из публично доступных сторонних источников.
- Приложение **не обходит DRM** и платные ограничения.
- OAuth-токены для импорта (например, Яндекс Музыки) обрабатываются **только в оперативной памяти** на время запроса и нигде не сохраняются.
- Превью в этом README не содержат обложек, названий треков или текстов песен.
- Ответственность за соблюдение условий использования сторонних сервисов и местного законодательства лежит на пользователе.

Если вы правообладатель и считаете, что какой-то материал в репозитории нарушает ваши права, откройте Issue — оперативно рассмотрим и удалим.

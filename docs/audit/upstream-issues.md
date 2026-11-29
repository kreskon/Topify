# Upstream issues triage (SimoHypers/limusic)

Срез: 2026-11-29. База Topify: `843dda1c` = `v1.5.0-rc.3`. Источник: `gh issue list/view`, `gh pr list`,
`gh api compare v1.5.0-rc.3...dev`. На GitHub ничего не менялось (только чтение).
Пути кода указаны по `C:\files\programing\Topify-baseline` (pristine rc.3); причины помечены как
гипотезы, глубокой отладки не было.

## 1. Сводка

Открыто всего: **99** = 18 `bug` + 79 `enhancement` + 2 без метки (#549, #733).
В таблицу ниже вошли 18 багов и 2 неразмеченных запроса (#549 — производительность, #733 — UI
блокирует плеер), потому что они бьют в наши болевые точки. Итого 20 строк.

| Категория (основная) | Кол-во | Issues |
|---|---|---|
| Visual / UI | 8 | #729, #747, #411, #704, #778, #613, #663, #733 |
| Performance / lag | 1 | #549 (плюс #788: аудио-заикание, см. playback) |
| Memory | 0 | открытых нет. Закрытый #678 (Windows, ~326 MB WebView2) владелец назвал нормой |
| Playback / audio | 3 | #788, #714, #662 |
| Crashes | 0 | открытых нет (закрытые падения — только Linux/WebKitGTK) |
| Sign-in / account | 1 | #801 |
| Lyrics | 3 | #783, #779, #694 |
| Sync / listen-together / device link | 1 | #666 |
| Прочее (library/data, автозапуск) | 3 | #797, #789, #546 |
| **Feature requests** | **79** | только счёт (включая #534, #611, #653, оформленные шаблоном бага) |

Платформа, на которой сообщили (20 строк): **Windows 14**, Linux 4 (#714, #704, #549, #546),
macOS 2 (#801, #778).
Код, специфичный для ОС: Windows — #788, #789, #411 (нативное окно видео); Linux — #714 (PipeWire);
macOS — #778. У #783 причина, скорее всего, в системной настройке Windows (см. таблицу).

Статус: **4 уже исправлены в `dev` после rc.3** (#788, #789, #779, #797). **У 3 есть открытый PR**
(#778 → #785, #549 → #550, #546 → #547).

## 2. Баги по приоритету для Topify

Порядок: сначала Windows, сначала visual/perf/memory/playback/crash. P0 — чинить сразу, P3 — по остатку.

| # | Title | Platform | Repro | Likely code area | Open PR | Prio | Note |
|---|---|---|---|---|---|---|---|
| [#788](https://github.com/SimoHypers/limusic/issues/788) | Windows - Phone connection makes songs lag when laptop screen goes into sleep mode | Win (rc.3) | clear | `src-tauri/src/inhibit.rs` (в rc.3 только Linux) | — (fix в dev) | P0 | Исправлено в dev `090774e`: держит систему без сна, пока играет музыка. Cherry-pick |
| [#729](https://github.com/SimoHypers/limusic/issues/729) | Bug Album Cover Art | Win (1.4.0+) | partial | `ui/src/lib/thumb.ts`, `NowPlaying.svelte:138` (цепочка 720→400→120), `ui/src/lib/browse.ts:78` `playItem(shuffle)` | — | P0 | Обложка не грузится или пикселит после skip и «Liked Songs → Shuffle play». 4 репортера. Shuffle переписали в rc.3 (dynamic shuffle), риск выше |
| [#783](https://github.com/SimoHypers/limusic/issues/783) | Enhanced lyrics animation didnt show even though it's already enabled | Win (rc.2) | partial | `ui/src/lib/components/LyricsView.svelte:383`, `ui/src/routes/layout.css:1616` | — | P1 | Гипотеза: в Windows выключены «Animation effects», отсюда `prefers-reduced-motion: reduce`, и word-transform возвращает 0. Подсказки в `EnhancedLyricsSettings.svelte` нет |
| [#747](https://github.com/SimoHypers/limusic/issues/747) | Random library playlist loses its cover image after app restart | Win (rc.1) | clear | `src-tauri/src/commands.rs:1314` `get_library`, `:2286` `local_playlist_card`, `:2240` `custom_cover` | — | P1 | После рестарта у одного случайного плейлиста нет обложки (signed out). Удалишь его — пропадёт у другого |
| [#613](https://github.com/SimoHypers/limusic/issues/613) | Player doesnt respond to clicks on certain buttons. | Win (1.3.0) | vague | `ui/src/lib/player.svelte.ts`, `PlayerBar.svelte`, `TrackRow.svelte`, `ui/src/lib/dnd.ts` | — | P1 | Клики случайно игнорируются (prev/next, выбор трека). Есть видео и диагностика. Проверить на rc.3 |
| [#779](https://github.com/SimoHypers/limusic/issues/779) | Missing artist on a video (causes lyric submit fail) | Win (1.4.1) | partial | `src-tauri/src/orchestrator.rs`, `state.rs`, `db.rs`, `crates/innertube/src/rustypipe_fallback.rs` | — (fix в dev) | P1 | Исправлено в dev `4c0ad69`: артист теряется при повторе из stream cache. Вторая часть (атрибуция) закрыта #744, уже в rc.3 |
| [#789](https://github.com/SimoHypers/limusic/issues/789) | Launch on Startup does not work after updates | Win (1.4.1) | clear | `src-tauri/src/lib.rs` (autostart) | — (fix в dev) | P1 | Исправлено в dev `0905ee4`: старый деинсталлятор удаляет HKCU Run, теперь запись восстанавливается |
| [#549](https://github.com/SimoHypers/limusic/issues/549) | Lite mode for GPU-starved machines (opt-in, with auto-arm) | Linux (полезно и Win iGPU) | clear | `ui/src/lib/theme.svelte.ts`, `LyricsView.svelte`, `Marquee.svelte`, `M3SeekWave.svelte`, `layout.css` | [#550](https://github.com/SimoHypers/limusic/pull/550) | P1 | Гасит постоянные перерисовки (wash/blur/marquee/progress). Прямо про лаги; auto-arm только Linux |
| [#801](https://github.com/SimoHypers/limusic/issues/801) | Auth session expiring | mac (1.3.0) | partial | `src-tauri/src/db.rs:26` `account_key`, `commands.rs:861` `remove_google_account`, `session.rs`, `AccountMenu.svelte` | — | P1 | Ключ аккаунта = md5(SAPISID), поэтому каждый повторный вход даёт дубль. Протухший аккаунт не удалить. Ротация cookie в rc.3 уже есть (`crates/innertube/src/transport.rs:272`), сама «протухлость» могла уйти |
| [#411](https://github.com/SimoHypers/limusic/issues/411) | Roundness | Win (1.1.0) | clear | `src-tauri/src/nativevideo_windows.rs:123` `place()`, `VideoSurface.svelte`, roundness в `theme.svelte.ts` | — | P2 | При roundness ≥ 1.5 у музыкальных видео чёрные углы: дочернее HWND mpv не скругляется |
| [#733](https://github.com/SimoHypers/limusic/issues/733) | Tempo / pitch / reverb dialog blocks the player while adjusting effects | Win | clear | `ui/src/lib/components/TempoPitchDialog.svelte` | — | P2 | Модалка с backdrop перекрывает плеер. У автора есть локальный патч (панель без backdrop) |
| [#662](https://github.com/SimoHypers/limusic/issues/662) | [Bug]: Karaoke is re-doign after seeking before the playing moment | Win (1.4.0-rc.6) | partial | `src-tauri/src/karaoke.rs` (~:430, покрытие стемов), `crates/karaoke` | — | P2 | После перемотки назад karaoke заново разделяет трек с начала. Автор хочет чинить сам |
| [#704](https://github.com/SimoHypers/limusic/issues/704) | Toggle's inner sphere is misplaced in Material You Theme | Linux (WebKitGTK) | clear | `ui/src/routes/layout.css:821-853` (`.theme-material` switch), `ui/src/lib/components/ui/switch/switch.svelte` | — | P2 | Подозрение: Tailwind `translate-x-*` (свойство `translate`) складывается с `transform: translateX()` из Material. Проверить в WebView2. Назначено noxygalaxy, PR нет |
| [#797](https://github.com/SimoHypers/limusic/issues/797) | Weird bug, album with all its stats disappeared. | Win | clear | `src-tauri/src/commands.rs` (album), `db.rs`, `ui/src/routes/album/[id]/+page.svelte` | — (fix в dev) | P2 | Исправлено в dev `c37bea2` (+177 строк): перевыпуск альбома и перенос статистики. Cherry-pick крупнее остальных |
| [#714](https://github.com/SimoHypers/limusic/issues/714) | Audio sounds distorted/crackling when playing through headset/IEM | Linux (1.3.0) | vague | `crates/player/src/lib.rs` (настройка `ao` в mpv, `audio-buffer` не задан) | — | P2 | Похоже на закрытый без фикса #655 (слишком маленький PipeWire quantum) |
| [#663](https://github.com/SimoHypers/limusic/issues/663) | [Bug]: Sometimes like button dosen't work in comments. | Win (1.4.0-rc.6) | vague | `src-tauri/src/commands.rs:1184` (like комментария), `CommentRow.svelte`, `ui/src/lib/comments.svelte.ts` | — | P2 | «Иногда» не срабатывает лайк, счётчики не обновляются. +1 от второго юзера |
| [#546](https://github.com/SimoHypers/limusic/issues/546) | Add to playlist dialog does not filter out unwritable playlists | Linux (код общий) | clear | `ui/src/lib/components/AddToPlaylist.svelte`, `crates/innertube/src/models/browse.rs` | [#547](https://github.com/SimoHypers/limusic/pull/547) | P2 | В пикере чужие плейлисты, потом ложный тост «account changed» (`auth.epoch` растёт при ошибке, отдельный баг) |
| [#694](https://github.com/SimoHypers/limusic/issues/694) | crossfading should be turned off while editing lyrics | Win | clear | `ui/src/routes/lyrics-editor/+page.svelte`, `src-tauri/src/state.rs:5181` `set_crossfade` | — | P3 | Crossfade обрезает конец трека в редакторе lyrics |
| [#666](https://github.com/SimoHypers/limusic/issues/666) | [Bug] Fixed 34s timestamp offset on every track during Device Link | Win + Android | partial | `crates/listen-protocol/src/lib.rs:58` `live_position_ms`, `crates/sync-server/src/main.rs:230`, `src-tauri/src/devicelink.rs` | — | P3 | Гипотеза: `last_update_ms` ставит сервер, а позицию клиент считает по своим часам, отсюда сдвиг на расхождение часов. Владелец не воспроизвёл |
| [#778](https://github.com/SimoHypers/limusic/issues/778) | Navigation arrow icons and MacOS traffic light icons overlapping when zoom level is adjusted | mac (1.4.1) | clear | `ui/src/lib/components/Titlebar.svelte:151` (`pl-[70px]`) | [#785](https://github.com/SimoHypers/limusic/pull/785) | P3 | Отступ не учитывает zoom. PR делит 70 на `zoom.level`, на Mac не проверен |

Открытые PR с багфиксами без отдельного issue:
- [#780](https://github.com/SimoHypers/limusic/pull/780): в теме Material выбранная строка command palette не видна. 1 строка в `ui/src/lib/components/ui/command/command-item.svelte`. P3, visual.
- [#628](https://github.com/SimoHypers/limusic/pull/628): Intel macOS 12, прозрачные фоны тем на старом WebKit (`src-tauri/build.rs`). P3, только mac.

Запросы с меткой `enhancement`, которые касаются наших болей (visual/jank). Только номера:
#746 (дискретный прогресс-бар, PR [#787](https://github.com/SimoHypers/limusic/pull/787) с плавной заливкой),
#213 и #104 (минимальный размер окна на Windows), #192 (слишком жирная типографика), #474 (чёрные полосы видео),
#719 (shuffle/repeat через SMTC на Windows), #740 (размер боковой панели).

## 3. Исправлено upstream после `v1.5.0-rc.3`, но не в нашей базе

`dev` опережает `v1.5.0-rc.3` на 32 коммита (`master` = rc.3). Багфиксы:

| Issue | Fix commit | Merge | Файлы |
|---|---|---|---|
| #789 autostart после обновления (Win) | [`0905ee4`](https://github.com/SimoHypers/limusic/commit/0905ee4ee99391f4fceba3259f2a06d1c8de44db) | `9cfd4da` | `src-tauri/src/lib.rs`, `Cargo.toml` |
| #779 пропадает артист при повторе из stream cache | [`4c0ad69`](https://github.com/SimoHypers/limusic/commit/4c0ad6978c050b7b91f10e12054805332660b9c1) | `634acc4` | `orchestrator.rs`, `state.rs`, `db.rs`, `rustypipe_fallback.rs` |
| #788 Windows засыпает во время воспроизведения | [`090774e`](https://github.com/SimoHypers/limusic/commit/090774e99d0df40514a3ac96b4d6bd0425de622a) | `01aeb5f` | новый `inhibit_windows.rs`, `inhibit.rs`, `lib.rs`, `state.rs` |
| #797 перевыпущенный альбом открывается пустым | [`c37bea2`](https://github.com/SimoHypers/limusic/commit/c37bea2d679dfa7bf31cbda01eb805830a3d979c) | `6497ac0` | `commands.rs`, `db.rs`, `album/[id]/+page.svelte`, `browse.rs` |
| — crossfade затягивается (1.45 s → 2.2 s), когда запись громкости тормозит при rubberband/reverb | [`f415b87`](https://github.com/SimoHypers/limusic/commit/f415b876a7839b1dbda0b1955339235d93c44c79) | `ee14f10` | `crates/player/src/lib.rs` |
| — загрузка поверх трека на паузе ждёт выгрузку до 500 ms вместо ~50 ms (#306) | [`27f2d64`](https://github.com/SimoHypers/limusic/commit/27f2d64458147f825417e2c9555c7ce637e1114e) | `ee14f10` | `crates/player/src/lib.rs` |

Остальное в `dev` — фичи: совместные плейлисты (#794), имена исполнителей дуэта (#768),
отметка «instrumental», год альбома (#664). Мелкие `fix(playlist)` относятся к этой новой фиче.
Ветка `dev`, сравнение: <https://github.com/SimoHypers/limusic/compare/v1.5.0-rc.3...dev>.

## 4. Где upstream регрессирует чаще всего (закрытые за ~30 дней)

За 30 дней закрыто 134 issue, из них 54 `bug`. Кластеры:

- **Lyrics** (рендер, синк, редактор, кэш): #751, #744, #722, #695, #686, #649, #727, #731 (регрессия 1.4.0), #720, #361.
- **Layout / scaling / zoom**: #688 (регрессия с rc.8, ломается ниже 900px), #652 (при interface ≥125% список
  не скроллится дальше 100-го трека), #608 (иконка play смещается при масштабе), #661, #585, #682, #703. Открытый
  #778 из того же кластера.
- **Queue / shuffle / autoplay / video-vs-song**: #616, #587, #610, #635, #542, #672. В rc.3 shuffle переписан
  целиком (dynamic shuffle), это зона риска для #729.
- **Linux WebKitGTK** (чёрное окно, мерцание, segfault): #728, #523, #289, #693, #572. Раньше были #458, #548, #433, #420, #343.
- **История / статистика / watch-time**: #764, #736, #595. **Sign-in**: #430, #634. **Device link / LT**: #732, #657, #627.
- **Производительность на Windows** (старые, закрыты): #341 (лагает всё из-за hover-zoom), #87 (лаги при скролле),
  #199 (заикания gapless), #321 (видео отстаёт). Утечка памяти и фризы после долгого воспроизведения — #217
  (Linux, v0.7.0). Открытых issue про память нет, так что нашу боль по памяти придётся мерить самим.

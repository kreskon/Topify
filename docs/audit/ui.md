# UI audit: performance, memory, visual-bug risks

Scope: `ui/` (SvelteKit 2 + Svelte 5 runes, Vite 8/rolldown, Tailwind 4, bits-ui/shadcn-svelte), upstream Limusic
1.5.0-rc.3 as of `Topify-baseline`. Primary target: Windows / WebView2 (Chromium).
Method: code reading plus one `pnpm build` for bundle numbers. Nothing was run in a webview.

Paths are relative to the repo root. Impact: **H/M/L**; effort: **S/M/L**. "Hypothesis" means read from the code
but not measured. Each one names the measurement that would confirm it.

## Scorecard

| Metric | Value | Source | Status |
|---|---|---|---|
| Startup to interactive, main window | not measured | — | — |
| INP-like click latency (play → player view open) | not measured (upstream measured ~800 ms at 6x CPU on Chromium for a 150-row queue) | upstream `docs/UI-PERFORMANCE.md` | — |
| Idle CPU while playing / lyrics tab | not measured | — | — |
| WebView2 renderer memory | not measured | — | — |

> Artifacts used: the `pnpm build` output only (Vite 8.1.3, `ui/build`). No Lighthouse report, trace, or live capture.
> Stack: SvelteKit 2.70 SPA (`adapter-static`, fallback `index.html`), Svelte 5.57 runes, Tailwind 4.3, bits-ui 2,
> `@hugeicons/svelte` 1.1.4, layerchart (only on `/stats`), Tauri 2 IPC events.

### Measured from the build (`ui/build`, 6.3 MB on disk)

| Chunk | Raw | gzip | What it is |
|---|---|---|---|
| `chunks/CPhuFO5Z.js` | 2,416 KB | 724 KB | **26 locale catalogs**, bundled eagerly (26 × `general_hint` found in it). Imported by 46 chunks |
| `nodes/0.*.js` (root `+layout`) | 572 KB | 157 KB | every dialog, Settings with all its panels, NowPlaying, TheaterMode, MiniPlayer, LyricsView |
| `nodes/12.*.js` (`/stats`) | 207 KB | 60 KB | layerchart. Already route-split, fine |
| `assets/0.*.css` | 235 KB | 40 KB | Tailwind + shadcn + `@font-face` for 6 font families |
| fonts | 41 woff2, ~1.8 MB | — | 6 variable families × all unicode subsets (fetched only when used) |
| cold-start JS closure for `/` | ≈3.5 MB in 67 chunks | ≈1 MB | from `.vite/manifest.json`: entry + layout + home |

V8 (Node 24, fast desktop): `JSON.parse` of all catalogs took 13.8 ms and kept 4.6 MB of heap. English alone keeps
0.3 MB. Inside the bundle the source string is kept as well, and it is two-byte because of the non-Latin scripts.

---

## Findings, ranked by expected impact

### 1. [H / M] Long lists still mount every row: Library ▸ Songs, Local music, History
- **Where:** `ui/src/lib/components/LibrarySongs.svelte:302`, `ui/src/lib/components/LocalMusic.svelte:218`,
  `ui/src/routes/history/+page.svelte:203`. All three grow without bound through an IntersectionObserver sentinel
  (`LibrarySongs.svelte:198-205`, `LocalMusic.svelte:75`, `history/+page.svelte:97`) and rely on `TrackRow lazy`
  (`content-visibility:auto`).
- **Problem:** `content-visibility` skips layout and paint. The row still exists as DOM nodes, computed style, a
  Svelte component tree and a TrackMenu trigger with an icon. Upstream measured this in `ui/src/lib/rows.ts:5-13`:
  about **165 KB of web-process memory per rendered row** (1,000 rows 488 MiB, 5,000 rows 1,160 MiB on
  WebKitGTK). Liked or library lists routinely reach thousands. Each mounted row also subscribes to `playback.now`
  through `rated = $derived(ratingOf(song))` (`TrackRow.svelte:160` → `player.svelte.ts:1110-1111`), so every track
  change re-evaluates every mounted row.
- **Fix:** Use the windowing that already exists (`rowScroller` + `rowWindow`, as in `routes/playlist/[id]/+page.svelte:792-796`)
  for all three lists. History needs `blockWindows` (one block per day). Then drop `lazy` from these lists.
- **Hypothesis for Chromium magnitude:** attach Edge DevTools to WebView2, scroll Library ▸ Songs to 2,000 rows,
  and compare a heap snapshot and Task Manager private bytes of the `msedgewebview2.exe` renderer before and after.

### 2. [H / M] Opening the player view mounts up to 200 full queue rows (upstream's open complaint, still present)
- **Where:** `ui/src/lib/components/QueueList.svelte:75` (`WINDOW_ABOVE = 200`), `:81-86`.
  `ui/src/routes/+layout.svelte:300` mounts `NowPlaying` on every open and destroys it on close.
- **Problem:** Below 200 items every `TrackRow` is mounted so `animate:flip` can slide edits. Defaults make this
  the hot path: `openPlayerOnPlay: true`, the tabbed player, and `np.tab = 'queue'`. Clicking play on any playlist
  therefore opens the view and mounts up to 200 rows in one task. Upstream measured a 150-row queue at about
  **800 ms on Chromium at 6x CPU** (`docs/UI-PERFORMANCE.md:61-64`). That block lands right on the click, and the
  cost repeats on every reopen because the view is unmounted on close.
- **Fix:** Always window, threshold 0. Keep `flip` for rows inside the window only (the window is about 30 rows).
  The shuffle `settle()` path (`QueueList.svelte:186-203`) already shows that a screenful animation is enough.
  Optionally defer the queue tab body to the frame after the view's fly-in.

### 3. [H / S-M] All 26 locale catalogs are bundled and parsed at startup, in every webview
- **Where:** `ui/src/lib/locales/index.ts:4-29` (static JSON imports);
  `ui/src/lib/i18n.svelte.ts:101-106` (`COVERAGE` walks all 26 catalogs at module load).
- **Problem:** About 2.4 MB of JS (724 KB gzip) is parsed and kept on every cold start, and again in the
  mini-player webview (finding 5). The user sees one language. In V8 that is about 4.6 MB of heap for the
  objects plus the retained two-byte script source. The language picker's coverage numbers are computed at
  runtime from data that only changes at build time. Seven files (`ar fi fil he hr si sk`) exist but are not
  wired in.
- **Fix:** Load `en.json` statically as the fallback. Load the active locale with `import.meta.glob('./*.json')`
  (one dynamic chunk per language), and await it before the first render. The first paint is already gated by
  `initTheme`, and the locale id is read synchronously from localStorage, so the catalog can be preloaded with
  `<link rel=modulepreload>`. Generate `COVERAGE` at build time into a small JSON.
- **Hypothesis:** about 15-40 ms of startup main thread on a mid laptop and 5-9 MB of heap per webview. Measure
  with an Edge DevTools Performance recording of a cold start (Evaluate Script / Compile) and a heap snapshot
  filtered by `(string)`.

### 4. [H / M] The root layout eagerly ships, and partly mounts, everything that is closed at startup
- **Where:** `ui/src/routes/+layout.svelte:32-55` (static imports), `:346-359`
  (12 always-mounted dialog components), `:50` (`MiniPlayer` imported into the main window too).
- **Problem:** The 572 KB layout chunk carries SettingsDialog (1,850 lines plus Appearance, Scrobble, Discord,
  Devices, Hotkeys, LyricsSources and EnhancedLyrics panels), ImportDialog, TempoPitchDialog, ListenTogether,
  KaraokeSetupDialog, ShareDialog, LinkDialog, ChannelPicker, CommandPalette, KeyboardShortcuts, TheaterMode,
  NowPlaying and LyricsView. All of it is parsed before the first paint. Their closed roots also run their
  `$state`/`$derived`/effects at startup.
- **Fix:** Use a lazy-component wrapper: `{#if ui.settingsOpen || settingsLoaded}{#await import('…/SettingsDialog.svelte') then m}<m.default/>{/await}{/if}`,
  plus prefetch on hover or idle for the player view and theater. Move `MiniPlayer` behind the `isMini` branch
  with a dynamic import.
- **Hypothesis:** about 300-400 KB of the 572 KB layout chunk can move out of the cold path. Confirm with
  `vite build --sourcemap` plus source-map-explorer, or rollup-plugin-visualizer.

### 5. [M-H / M] The mini player is a second full copy of the app, and the main window stays alive behind it
- **Where:** `src-tauri/src/mini.rs:42-95` (new `WebviewWindow` on `index.html`, then `main.hide()`),
  `ui/src/routes/+layout.svelte:185,197-205,247-248`.
- **Problem:** The 560×180 widget loads the same 3.5 MB cold-start JS, 26 locales, 235 KB CSS and the full
  `player.svelte.ts` store with its own copy of the queue (`initApp(true)`). Meanwhile the hidden main window
  keeps its whole DOM, the page cache and the queue. That means two renderer processes and two copies of the
  data, exactly while the user wants a "light" mode.
- **Fix:** Give the mini player its own minimal entry: a separate route group with its own `+layout` that
  imports only `MiniPlayer`, the player store slice and the current locale, or a separate Vite input
  `mini.html`. On the main window, release heavy state while hidden (unmount the routed page; the parked-scroll
  logic in `+layout.svelte:96-115` already exists to restore it).
- **Hypothesis:** Task Manager shows two `msedgewebview2.exe` renderers. Compare their private bytes with the
  mini player open, before and after.

### 6. [M / S-M] `@hugeicons/svelte` renders every icon imperatively, twice, and freezes its `icon` prop (530 call sites)
- **Where:** dependency `ui/node_modules/@hugeicons/svelte/dist/components/HugeiconsIcon.svelte` and
  `dist/create-hugeicon-singleton.js`. Live bug at `ui/src/lib/components/TrackRow.svelte:307-308`.
- **Problem:**
  - (a) `onMount` renders the paths. The `$effect` then re-runs because `cleanup` is `$state` and renders them
    again: `innerHTML = ''` and a fresh `createElementNS` for every path, so **two full renders per icon at mount**.
  - (b) Any prop change (a `class` that depends on state, `showAlt`) clears and rebuilds the SVG.
  - (c) `icon` is read once, so `icon={cond ? A : B}` never updates. That is a whole class of visual bugs; the
    code is full of "frozen at mount" workarounds. Live case: `icon={guestAdd ? PlayListAddIcon : PlayIcon}`
    keeps showing the old glyph on rows already mounted when a Listen Together role changes. The same pattern
    appears at `LibrarySongs.svelte:266`, `PlaylistMenu.svelte:250` and `ImportDialog.svelte:614`.
  - Rows carry 1-7 icons each, so this multiplies list mount cost (findings 1 and 2).
- **Fix:** Add one local `Icon.svelte` that renders declaratively:
  `<svg …>{#each icon as [tag, attrs]}<svelte:element this={tag} {...attrs}/>{/each}</svg>`. It is reactive,
  renders once and has no effects. Switch with a codemod on the import. Alternatively use an SVG sprite with `<use href>`.

### 7. [M / S-M] Big server lists live in deep `$state` proxies
- **Where:** `ui/src/lib/player.svelte.ts:26-28` (`playback.queue`, which can hold "five figures" of rows per
  `QueueList.svelte:71`), `:1995-2020` (`onQueueChanged` replaces it; `onQueueIndex` mutates `items` in place and
  then replaces the object), `:686-694` (`local.songs/albums/artists`), `:610-614` (`savedIn.map`, a five-figure
  record). `ui/src/lib/queue.ts:33-51` (`queueView`) and `QueueList.svelte:67` rebuild over all items on every
  track change.
- **Problem:** Each item becomes a proxy with per-property signals the first time it is read. `queueView` reads
  `video_id/queued/autoplay` of every item on every `queue-index` event (a song change), and `queueLeft` reads
  `duration`. The result is O(n) proxy traps and signal allocations per track change, plus memory held for the
  session. The playlist page, LibrarySongs and history already use `$state.raw` for exactly this reason
  (`routes/playlist/[id]/+page.svelte:103-109`).
- **Fix:** Use `$state.raw` for `playback.queue`, `local.*` and `savedIn.map`, and always replace instead of
  mutating. `onQueueIndex` must copy `items` before patching the row.

### 8. [M / S] Non-passive `wheel` listener on the lyrics scroller
- **Where:** `ui/src/lib/components/LyricsView.svelte:523` (`onwheel={onUserScroll}`). Svelte 5.57 makes only
  `touchstart`/`touchmove` passive (`node_modules/svelte/src/utils.js:261`).
- **Problem:** A blocking wheel handler marks the scroller as a non-fast-scroll region in Chromium. Each wheel
  tick waits for the main thread, which in this view runs the karaoke sweep every frame. The handler only records
  a timestamp and never calls `preventDefault`.
- **Fix:** `{@attach (n) => on(n, 'wheel', onUserScroll, { passive: true })}` (`svelte/events`). Audit the other
  `onwheel=` sites: `NowPlaying.svelte:573,741`, `TheaterMode.svelte:554,764,1026`, `PlayerBar.svelte:469`,
  `MiniPlayer.svelte:299`. Keep a handler non-passive only where it really calls `preventDefault`.
- **Hypothesis:** confirm in Edge DevTools → Rendering → "Scrolling performance issues", which outlines blocking
  wheel regions.

### 9. [M / S] History's sticky day headings use `backdrop-blur` over scrolling rows
- **Where:** `ui/src/routes/history/+page.svelte:194`.
- **Problem:** This breaks upstream's own rule ("A sticky header over scrolling content turns opaque when
  pinned", `docs/UI-PERFORMANCE.md:113-116`). The backdrop filter re-runs over the rows under each pinned heading
  on every scroll frame, on top of an unwindowed list (finding 1).
- **Fix:** Use opaque `bg-background`, as Home and Search already do.

### 10. [M / M] The artwork accent (opt-in) restyles the whole document on every track and forces a sync style flush
- **Where:** `ui/src/routes/+layout.svelte:165-180`; `ui/src/lib/theme.svelte.ts:265-288` (`apply()`: removes
  every inline var and class from `<html>`, re-adds them, then `readBack()` at `:287` → `getComputedStyle(documentElement)`
  plus a canvas `getImageData` in `toHex`); `:490-508`.
- **Problem:** This is upstream's acknowledged "price of the feature" (UI-PERF-COMPLAINTS, 2026-11-21).
  Root custom properties invalidate the whole tree, and `readBack()` pulls that recalc synchronously into the
  IPC event task. `readBack` exists for the settings pickers and is not needed on the artwork path.
  `artcolor.ts:146` also loads the cover with `crossOrigin='anonymous'` while the player bar's `<img>` loads it
  without. That is a different request mode, so the image is likely fetched and decoded twice (hypothesis).
- **Fix for the redesign:** Put the tint variables on 2-3 wrappers that actually use them (player bar, now
  playing, hero) and not on `<html>`. Skip `apply()` when the computed accent equals the previous one. Call
  `readBack()` only when Settings is open.

### 11. [M / M] "Enhanced lyrics" (opt-in) brings back the per-frame effects upstream cut
- **Where:** `ui/src/lib/components/LyricsView.svelte:437-473` (`getEnhancedWordStyle`); defaults at
  `ui/src/lib/theme.svelte.ts:114-117` (`lyricsAnim: 'bounce'`, `lyricsGlow: 50`).
- **Problem:** Once enabled, every sung word of the active line gets a `filter: drop-shadow(...)` and a computed
  `transform` rewritten every animation frame. Upstream measured exactly this as the expensive path (word glow
  56%→70% of a core, word lift +9-11 points; `docs/UI-PERFORMANCE.md:171-180`). On Chromium each filtered inline
  block is its own render surface.
- **Fix:** Reuse the default mode's technique: a `text-shadow` copy faded by opacity, and motion as a CSS
  animation started once per word, not a per-frame style string. Ship with `lyricsGlow: 0`.

### 12. [M / S] The page cache is bounded by entry count, not by size, and never sweeps expired entries
- **Where:** `ui/src/lib/pagecache.ts:3-23`.
- **Problem:** It holds 80 entries. The TTL is checked only on read, so an expired entry holds its data until
  80 newer entries push it out. A playlist is cached once per sort order (`:28-36`), so a 5,000-track playlist can
  sit in memory several times. LibrarySongs puts the whole loaded library there (`LibrarySongs.svelte:126`).
- **Fix:** Bound by rows or bytes, sweep expired entries on `putCached`, and cache a playlist once and sort it
  on the client.

### 13. [M / M] Local artwork is used at its original resolution (hypothesis)
- **Where:** `ui/src/lib/thumb.ts:14` (`convertFileSrc` ignores `px`); `src-tauri/src/local.rs:381-416` writes the
  embedded picture bytes as-is, or points at `cover.jpg`/`folder.png` directly.
- **Problem:** 1000-3000 px covers end up in 40 px rows, 160 px cards, the artroom bake and the accent read.
  Chromium can decode JPEG at reduced scale; PNG decodes at full size (3000² × 4 ≈ 36 MB each).
- **Fix:** Rust writes 96 and 400 px thumbnails at scan time, and `thumb()` picks a file by `px`.
- **Measure:** Edge DevTools → Performance monitor and Memory with a local library of about 200 albums.

### 14. [L-M / S-M] The Material theme's seek wave keeps a 24 fps JS loop running for the whole song
- **Where:** `ui/src/lib/components/M3SeekWave.svelte:110-190`.
- **Problem:** While playing, the loop rebuilds an SVG path of about 220 points every ~42 ms. The app never goes
  idle with this theme selected. It is Material-only, so it is opt-in.
- **Fix:** Use a static periodic path with a CSS `transform: translateX` animation inside a clip (compositor-only),
  and pause it when the window is hidden.

### 15. [L-M / S] Marquee forces a sync layout on every track change
- **Where:** `ui/src/lib/components/Marquee.svelte:23-40`.
- **Problem:** `measure()` reads `scrollWidth`/`clientWidth` inside `$effect` immediately after the text is
  inserted. That runs for the title and artist lines in the player bar, mini player and theater mode. Upstream's
  rule is "Layout is read on demand, never at mount". The ResizeObserver already fires on `observe`, so the eager
  call is redundant.
- **Fix:** Measure only in the RO callback, and re-`observe` the inner span when `text` changes.

### 16. [L / S] List keys include the index
- **Where:** `LibrarySongs.svelte:302` and `history/+page.svelte:203` (`video_id + i`);
  `routes/playlist/[id]/+page.svelte:1399`, `routes/album/[id]/+page.svelte:491` and `routes/search/+page.svelte:370`
  (`JSON.stringify([id, i])`).
- **Problem:** A removal, prepend or filter keystroke shifts every following key, so those rows are destroyed and
  re-created instead of moved. The cost is large on the unwindowed lists (finding 1).
- **Fix:** Use an occurrence-based key, as `queue.ts:41-48` does (`${id}:${occ}`).

### 17. [L / S] Artroom wash baked synchronously on the main thread on each track
- **Where:** `ui/src/lib/artroom.svelte.ts:33-53`.
- **Problem:** Per track it decodes a 400 px cover, runs a JS blur over 160×160 RGBA, calls sync
  `toDataURL('image/png')`, and puts the result into a `style` string. That happens on the song-change frame,
  while the player view is open (the default).
- **Fix:** Use `OffscreenCanvas` in a worker or `createImageBitmap` + `toBlob`, then an object URL. Revoke it on
  eviction from `washes`.

### 18. [L / S] The row-windowing scroll handler reads layout (hypothesis)
- **Where:** `ui/src/lib/rows.svelte.ts:58-80`.
- **Problem:** Each scroll event calls `getBoundingClientRect()` up to three times plus `clientHeight`. Right
  after the window has moved, that can force the layout of the rows just mounted. Upstream's own rule: "A scroll
  listener is the wrong place".
- **Fix:** Read only `scrollTop` in the scroll handler. Take `rowPx`/`offsetPx` from a ResizeObserver on the
  first row and the `[data-rows]` header.
- **Measure:** Edge Performance panel, look for "Forced reflow" under `read`.

### 19. [L / S] Infinite animation in the titlebar during Listen Together
- **Where:** `ui/src/lib/components/Titlebar.svelte:221` (`animate-ping`).
- **Problem:** The compositor produces 60 fps for the whole session (GPU and battery). It is the same class of
  issue as the "anything that loops keeps the compositor from idling" note in `TrackRow.svelte:300`.
- **Fix:** A static dot, or `animation-iteration-count: 3` as `.marquee` does.

### 20. [L / S] Transparent main window on Windows (hypothesis)
- **Where:** `src-tauri/tauri.conf.json:25` (`"transparent": true`; only macOS overrides it).
- **Problem:** Transparency is needed for rounded corners on Linux and Windows 10. On Windows 11 DWM rounds
  undecorated windows itself (`+layout.svelte:250-254` acknowledges this). A transparent WebView2 is composited
  with alpha every frame.
- **Fix:** Make the window opaque on Windows 11.
- **Measure:** GPU % and GPU memory in Task Manager with lyrics playing, transparent against opaque.

### 21. [L / M] Visual-bug fragility: there is no layering scale, and portal workarounds are scattered
- **Where:** 13 distinct z values (`z-0…z-50`, `z-[49]`, `z-[60]`, `z-[70]`, `z-[100]`, `z-100`, `-z-10`) and
  repeated comments about banners hiding behind modals or clicks falling through `pointer-events:none` on
  `<body>` (`+layout.svelte:361-367`, `TrackMenu.svelte:229-233`).
- **Problem:** Every new overlay has to rediscover the order.
- **Fix:** Use a z-token scale (`--z-page/-panel/-bar/-overlay/-menu/-toast`). Put menus, dialogs and toasts in
  the browser's top layer (`<dialog>`, `popover`), which removes the portal and pointer-events hacks.

### 22. [L / S] The sidebar mounts every library playlist
- **Where:** `ui/src/lib/components/Sidebar.svelte:279`.
- **Problem:** It is always on screen with an `<img>`, a menu trigger and an icon per playlist. Accounts with
  hundreds of playlists pay for all of them permanently.
- **Fix:** Window it, or cap it with "Show all".

### Checked and fine (not re-reported)
- Position ticks (4 Hz) reach only leaf readers: PlayerBar seek, MiniPlayer, TheaterMode, the LyricsView/CoverLyric
  clocks, and VideoSurface sync. There are no broad subscriptions.
- rAF loops are gated (`needsFrameClock`, CoverLyric's `worded`, Ambient at 15 fps, the M3 wave on a budget). The
  hidden `<video>` is released after 60 s (`VideoSurface.svelte:71`).
- Blurred backdrops use 96 px sources inside `.art-wash`. Full-screen blur is baked into a canvas. Dialog
  overlays are opaque.
- Listeners and timers: every component pairs add/remove or uses `{@attach}` cleanup. The module-level listeners
  in `player.svelte.ts:1948`, `LyricsView.svelte:44`, `reconnect.ts` and `errlog.ts` are singletons. Session maps
  (`ratings`, `lookedUp`, `songLibrary`) are capped. `videoReady` is not capped, but it holds only ids.
- Async races are guarded: accent `wanted`, artroom `alive`, LyricsView `requested`, search suggestions `loadedFor`,
  library generation counters.
- Settings mounts only the active tab. Track menus mount their content only when open. Images carry size classes,
  so there is no layout shift.

## Positive observations
- Upstream measures before and after and writes the numbers next to the code. Several plausible "fixes" were
  rejected by those measurements.
- The windowing primitives (`rows.ts`, `rowScroller`) are pure and tested, the right base for every list.
- `$state.raw` is already used for the playlist page, Library Songs and history data.
- The page under full-view overlays leaves rendering (`+layout.svelte:96-115`), and the artwork restyle pauses
  while the window sits in the tray (`theme.svelte.ts` `setUiVisible`).

## Rules for the redesign
1. **Window every list that can pass ~50 rows:** queue, library, local, history, sidebar, search "show all".
   Animate only rows inside the window. `content-visibility` is not a substitute for unmounting.
2. **The cold path loads only the shell:** player bar, sidebar, current route, current locale. Dialogs, settings,
   theater, player view, lyrics editor and stats are `import()`ed on first open and prefetched on idle or hover.
3. **The mini player gets its own entry and its own tiny layout.** Hiding a window should release its heavy page.
4. **Server data goes in `$state.raw`, replaced immutably.** Deep `$state` only for small, user-edited UI state.
   Never read a global like `playback.now` per row; pass a precomputed `activeId` from the list.
5. **Per-tick and per-track writes land on leaves:** no root custom properties, no `getComputedStyle` in an event
   path. Theme tokens change only on explicit user action.
6. **Anything that repeats or runs every frame carries no `filter`, `backdrop-filter` or large blurred shadow.**
   Motion is CSS `transform`/`opacity`, started once, never a per-frame style string. Nothing loops forever.
7. **Keep listeners passive and reads free:** `wheel`/`scroll` via `on(..., { passive: true })`, layout reads only
   in ResizeObserver or IntersectionObserver callbacks, never at mount or in scroll handlers.
8. **Icons are a declarative, reactive local component (or a sprite).** No imperative DOM building, no props
   frozen at mount.
9. **One z-index token scale plus the top layer (`<dialog>`, `popover`) for overlays.** Keys are stable ids, never
   indices.
10. **Measure in WebView2 with the CPU throttled to 4x and a song playing.** Track bundle size, renderer memory
    and click-to-paint for "play → player view" per PR, and put the numbers next to the code, as upstream does.

# Rust backend audit: memory, CPU/wakeups, startup, dependencies

Scope: `src-tauri/src/` and `crates/` (innertube, player, karaoke, listen-protocol) of upstream Limusic
1.5.0-rc.3 as of `Topify-baseline`. `crates/sync-server` is a separate self-hosted binary and is out of scope
for app RAM. Primary target: Windows 11 / WebView2.

Method: code reading only. Rust is not installed, so nothing was built, run or profiled. Every number is
either quoted from an upstream measurement in a code comment (cited) or a back-of-envelope estimate that says
so. Paths are relative to the repo root, lines are as of the baseline.

Impact: **H / M / L**. Effort: **S** (< 1 day), **M** (1-3 days), **L** (> 3 days).
**Hypothesis** = inferred from the code, not measured; each one names the measurement that settles it.

## Summary

The upstream code is already disciplined about the obvious things (one shared HTTP client, bounded
URL/video maps, `queue-index` instead of re-sending the queue, `KEEP_PLAYED` trimming, lazy second mpv deck,
lazy karaoke worker with idle model unload, `LazyLock` IPADIC, Linux `tune_webview` + `malloc_trim`). The
remaining wins are mostly structural:

1. **Two extra JavaScript runtimes run during every playback session**: a hidden cipher webview (a whole
   WebView2/WebKit renderer, never torn down on Windows) and a V8 isolate for BotGuard whose platform
   memory is never returned. Both exist to run a few YouTube functions. This is the biggest memory item.
2. **Nothing in the backend stops feeding a webview nobody can see**: close-to-tray and mini-player mode
   keep the main SPA alive and keep evaluating 4 position events a second into it, and Windows has no
   counterpart of the Linux webview tuning.
3. **Karaoke separation materialises the whole song 6-8 times as f32**, so its peak scales to >1 GB on long
   tracks.
4. **The playback tick is a fan-out chain wired by hand** (`on_position` / `record_position`): mpv's
   `time-pos` crosses threads at full rate and is throttled only at the very end, and mpv is called
   synchronously from tokio workers and the event pump.

## Findings, ranked by expected impact

### F1. Hidden cipher webview held for the session; never torn down on Windows — **H**, effort **L**

- `src-tauri/src/cipher/mod.rs:357-366` builds a 2.9 MB injection of the whole `player.js` and creates a
  hidden webview (`Bridge::create`, `src-tauri/src/webview.rs:82`) to run two functions (`sig`, `n`) once
  per track resolve.
- `src-tauri/src/cipher/mod.rs:268-271`: `teardown_if_idle` returns immediately on Windows (rebuilding the
  WebView2 controller freezes the main thread, issue #288), so after the first deciphered track the
  renderer stays for the life of the process. On Linux it is dropped after 10 min idle
  (`src-tauri/src/lib.rs:1364-1369`).
- Cost, upstream measurement: one `WebKitWebProcess` = **91 MiB PSS / 234 MiB RSS** on Fedora
  (`src-tauri/src/cipher/mod.rs:243`, `src-tauri/src/lib.rs:1358`). WebView2 renderer on Windows is a
  hypothesis: expect the same order (tens to ~150 MB private working set) because it holds a JIT-compiled
  2.9 MB script plus a Chromium renderer baseline.
- WEB_REMIX is the primary stream client (`src-tauri/src/orchestrator.rs:1-9`), so this runs on every
  ordinary session, not only an edge case.

Fix: run `sig`/`n` in the V8 runtime the app already ships (`deno_core 0.331` via `rustypipe-botguard`,
driven on the `botguard` thread in `src-tauri/src/potoken/botguard.rs:94-140`). A second `JsRuntime` (or
a second context) on that same thread loads the player.js once per player hash with a minimal `window`/
`document`/`navigator` stub, which is the approach yt-dlp's external-runtime solver uses. Then delete
`webview.rs`, the `limusicharness://` scheme (`src-tauri/src/lib.rs:901-907`) and the Windows special case.
Best combined with F2 (put that runtime in a child process).
Expected: **-1 renderer process** during playback (Linux ~91 MiB PSS measured; Windows to be measured), no
#288 freeze path, Windows idle teardown becomes possible.
Verify: Task Manager "Details" or `Get-Process msedgewebview2 | select Id,PM,WS` while playing, then compare
after the change; count `msedgewebview2.exe --type=renderer` processes.

### F2. V8 platform memory retained forever; eager BotGuard bootstrap at launch — **H**, effort **M** (defer) / **L** (sidecar)

- `src-tauri/src/lib.rs:1338-1344` prewarms PoToken 2.5 s after launch. `src-tauri/src/potoken/mod.rs:281-301`
  skips it only while the persisted ~12 h session token is valid, so the first launch of each day boots V8
  whether or not anything is played.
- Upstream measurement (`src-tauri/src/lib.rs:1346-1349`): the live isolate costs **~92 MB RSS**; a teardown
  returns **~39 MB**; the rest (~53 MB, V8 platform + arenas) stays for the life of the process.
- The isolate thread is a process-wide singleton by necessity (PKU/`SEGV_PKUERR`, issue #133,
  `src-tauri/src/potoken/botguard.rs:12-25`), so the in-process design cannot return that memory.
- A bootstrap can build up to 8 isolates in a row hunting for the accepted token class
  (`src-tauri/src/potoken/botguard.rs:46`), which churns the V8 heap further.

Fix, two steps:
1. (S) Defer `potoken.prewarm` until the first playback intent (play/resume command, `play_on_start`,
   or a hover-to-play hint from the UI), not a timer. Sessions that never play save the full ~92 MB.
2. (L) Move BotGuard (and F1's cipher) into a short-lived child process: the same exe started with a
   `--js-worker` flag, JSON lines over stdin/stdout, owned by a small `JsWorker` handle in Rust. Kill it
   after the existing 10 min idle window. Killing a process returns 100% of V8 memory, removes the PKU
   thread constraint and the "V8 panic takes the app down" risk, and lets the main binary drop V8 from its
   own address space (the code pages stay in the exe but are never touched).
Expected: ~53 MB permanent saving after the first idle teardown, plus F1's renderer.
Verify: private bytes of the main process before the first play, during playback, and 11 min after
pausing; today the last value should stay ~53 MB above the first.

### F3. Hidden windows keep receiving every event; no WebView2 memory controls on Windows — **H**, effort **S-M**

- The backend knows whether the main window is visible (`src-tauri/src/tray.rs:35`, `:67-70`) but only
  forwards that to the SPA. No emitter reads it: position ticks (`src-tauri/src/lib.rs:1770-1777`), duration,
  playback-state, now-playing and queue events all go out while the window is closed to tray.
- Mini player mode hides the main window and keeps its whole SPA alive (`src-tauri/src/mini.rs:11-13`, `:90`),
  and every event is global (`app.emit`), so both web processes process every tick.
- A Tauri event is delivered by `eval`-ing its JSON as JS source in every listening webview
  (`src-tauri/src/state.rs:4020-4024`), so each tick is a script parse + run per webview.
- Upstream measured the cost of working while hidden on WebKitGTK: a hidden window grew **137 MB over 20
  track changes** and only gave it back when shown (`src-tauri/src/tray.rs:60-66`).
- Windows has no equivalent of the Linux `tune_webview` (`src-tauri/src/lib.rs:85-180`): no
  `MemoryUsageTargetLevel`, no `SetIsVisible(false)` on hide, no `TrySuspend`.

Fix:
1. (S) Route tick-class events (position, duration, karaoke progress) through one gate that drops them
   when no window is visible (main hidden and mini closed), and re-emit a snapshot on show
   (`emit_own_playback`, `src-tauri/src/state.rs:5980`, already builds one).
2. (M) Windows: on hide-to-tray and on mini open, via `with_webview` get the `ICoreWebView2Controller`, call
   `SetIsVisible(false)` and `ICoreWebView2_19::SetMemoryUsageTargetLevel(LOW)`; reverse on `show_main`
   (`src-tauri/src/tray.rs:49`). Optional: `ICoreWebView2_3::TrySuspend` while hidden (then nothing may be
   evaluated into it until `Resume`, which step 1 already guarantees).
3. Mini mode (product decision): with memory first, consider destroying the main webview while the mini
   player is open, or the reverse (mini as a resized main window), as the `ponytail` note in `mini.rs`
   suggests.
Expected: 0 webview wakeups/s from the backend while in tray (today 4/s plus per-track bursts); renderer
memory drop in tray (hypothesis: WebView2 docs describe Low as freeing caches and trimming; measure).
Verify: in tray, renderer CPU in Task Manager and `document.visibilityState` logged from the SPA; renderer
private bytes before/after `SetMemoryUsageTargetLevel(LOW)`.

### F4. Karaoke separation peak memory scales to >1 GB — **H** for karaoke users (opt-in), effort **M**

For a 4:00 track: 10.58 M frames, one channel in f32 = 42.3 MB (estimate below; the cap is 15 min,
`crates/karaoke/src/jobs.rs:17`, which multiplies everything by 3.75).

| Allocation | Where | Size at 4:00 |
|---|---|---|
| interleaved `samples` collected through `Result<Vec>` (no exact reserve; doubling) | `crates/karaoke/src/pipeline.rs:169` | 85 MB used, up to 134 MB capacity, ~200 MB during the last realloc |
| `left`/`right` grown by `push` with no reserve | `pipeline.rs:164-200` | 85 MB used, up to 134 MB capacity |
| `mixture_l/r`, padded copies of the input | `crates/karaoke/src/mdx.rs:330-333` | 85 MB |
| `result_l/r` + `divider` | `mdx.rs:337-339` | 127 MB |
| `final_l/r` (allocated while the above are alive) | `mdx.rs:503-504` | 85 MB |
| interleaved `i32` copy for FLAC + flacenc's in-memory `Stream` + `ByteSink` | `crates/karaoke/src/cache_codec.rs:33-54` | 85 MB + encoded frames |

Peak inside `separate_cancellable` is ~430 MB at 4:00 before ONNX Runtime's own model/tensor memory, ~1.6 GB
at the 15 min cap. Large frees go back to the OS (mmap/VirtualAlloc), so this is a peak, not a leak, but it is
the largest single allocation burst the app can make and it lands while music is playing.

Fix: `Vec::with_capacity(reader.len()/channels)` and deinterleave straight from `reader.samples()` (no
`samples` Vec); allocate `left/right` with `trim + pad` headroom and pad in place instead of copying into
`mixture_*`; normalise into `result_*` in place and truncate instead of allocating `final_*`; drop `left/right`
right after the vocals subtraction; encode FLAC from planar f32 through a custom `flacenc` `Source` and write
frame by frame instead of building the whole `Stream`. Target ~170-200 MB at 4:00 (2-2.5x lower).
Verify: peak working set during one "karaoke prepare done" log line (`pipeline.rs:299`) for a 4 min and a
12 min track, before/after.

### F5. Synchronous mpv calls on tokio workers and on the event pump — **M** (lag), effort **M**

- mpv answers `get/set_property` and `command` synchronously under its core lock, and upstream documents that
  this stalls while mpv opens a stream (`crates/player/src/lib.rs:1202-1206`). The pump avoids it in
  `record_position`, but not everywhere:
  - `on_track_ended` runs on the pump and calls `self.player.is_idle()` (`src-tauri/src/state.rs:2258`,
    `crates/player/src/lib.rs:675-677`) at exactly the gapless transition, when mpv is busiest.
  - `Player::load_with` issues `stop` and then polls `path` with `thread::sleep(1 ms)` up to 50 times on the
    calling tokio worker (`crates/player/src/lib.rs:548-557`), called from `start_current`
    (`src-tauri/src/state.rs:2565`).
  - The first crossfade preload builds a whole mpv instance (`new_mpv`) synchronously on a worker
    (`crates/player/src/lib.rs:461-482`).
- With Tauri's default runtime this blocks a worker, not the UI, but a blocked pump delays track-end,
  failure recovery and every UI event behind it.

Fix: a Player actor: one OS thread owns both `Mpv` handles and executes commands from a channel; the async
API returns futures (oneshot replies); `is_idle`/`is_paused` read a state mirror maintained by the event
thread (it already derives `idle`/`paused`, `crates/player/src/lib.rs:1209-1211`) instead of asking mpv.
Verify: log the duration of every mpv call over a session with gapless transitions and seeks; anything
over ~5 ms on the pump is the stall this removes.

### F6. `time-pos` crosses threads at full rate and is throttled only at the UI edge — **M** (CPU/wakeups), effort **S**

- `crates/player/src/lib.rs:393` observes `time-pos`; every change becomes a `PlayerEvent::Position` on an
  unbounded channel (`:1216-1233`), wakes the async pump, and runs `AppState::on_position`
  (`src-tauri/src/state.rs:4147-4222`: listen/watch mutexes, a Tauri state lookup for the karaoke engine,
  and until the history latch fires a `queue.lock().await` per tick). Only then does `PositionThrottle`
  (`src-tauri/src/lib.rs:1735-1759`) cut UI emits to 4 Hz.
- Hypothesis: mpv notifies `time-pos` on each play-loop pass, tens of times a second for audio. Verify with
  a counter in `event_loop` (events/s while playing).

Fix: throttle at the source. Keep `maybe_crossfade` and `loop_wrapped` on the mpv thread at full rate (they
are already there), and forward `Position` at most every 200-250 ms or on a discontinuity (same rule as
`PositionThrottle`). Downstream consumers tolerate it: `hear` accepts steps < 2 s, `Watch::tick` < 2 s
(`src-tauri/src/watchtime.rs:69-84`). The karaoke underrun guard (`state.rs:4160-4174`) gets up to 250 ms
later; keep its 0.5 s margin or raise it slightly.
Expected: cross-thread wakeups and `on_position` runs drop to ~4/s (an estimated 5-20x reduction).

### F7. Position contract: 4 Hz evals per webview for a value that changes predictably — **M**, effort **M** (needs UI)

- Every 250 ms a `position` event is serialized with `json!` and evaluated in each listening webview
  (`src-tauri/src/lib.rs:1774`), and upstream's UI doc prices every such tick as a repaint
  (`docs/UI-PERFORMANCE.md`, "the player bar repaints four times a second").
- Fix: emit `{position, rate, playing, at}` only on discontinuities (seek, play/pause, track, rate change)
  plus a 1 Hz heartbeat; the UI extrapolates (the time label only changes once a second; the bar can be a
  CSS transition). The backend already exposes a clock (`AppState::playback_clock`, `state.rs:3907`).
- Combined with F3 and F6 this replaces three separate throttles with one `PlaybackClock` (see Restructure).

### F8. InnerTube responses go through a full `serde_json::Value` DOM, with `preserve_order` unified in — **M** (peak heap), effort **S** (`/player`) / **L** (browse)

- `crates/innertube/src/transport.rs:516` returns `resp.json::<Value>()` for every call; typed endpoints then
  re-materialise from the DOM, e.g. `/player` at `crates/innertube/src/endpoints.rs:74-75`
  (`serde_json::from_value`), which runs for the main client, the fallbacks and the lookahead on every track.
- `Cargo.lock` shows `serde_json` depending on `indexmap` (feature `preserve_order` enabled by some
  dependency), so every JSON object in those DOMs is an `IndexMap` (hash table + entries), heavier than the
  default `BTreeMap`. Hypothesis: a YTM browse page (0.5-1 MB of JSON) costs ~3-5x its size while parsed.
- Playlist crawls parse up to 50 such pages per owned playlist (`src-tauri/src/commands.rs:1817-1880`).
- Minor: the request body is `body.clone()`d on every attempt including the first
  (`crates/innertube/src/transport.rs:508`); use `Bytes`.

Fix: add `post_typed<T: DeserializeOwned>` that reads `resp.bytes()` and calls `serde_json::from_slice::<T>`
for endpoints that already have typed models (`/player` first). Keep the DOM only for renderer-walking parsers;
over time give those typed partial models (`#[serde(default)]`, unknown fields ignored). Find the
`preserve_order` enabler with `cargo tree -e features -i serde_json`.
Verify: heap peak (dhat or `heaptrack` on Linux, VMMap on Windows) across a playlist-index crawl.

### F9. Thread and runtime sprawl; allocator never tuned on Windows — **M** (Linux) / **L-M** (Windows, hypothesis), effort **S**

- No runtime is configured (`src-tauri/src/lib.rs:706`, no `tauri::async_runtime::set`), so Tauri's default
  multi-thread tokio runs one worker per logical CPU plus the blocking pool. Dedicated OS threads on top:
  mpv events per deck, `discord-rpc` (started even when presence is off, `src-tauri/src/discord.rs:280-298`),
  `autopause-smtc` (started even when the setting is off, `src-tauri/src/autopause.rs:86-110`),
  `media-controls`, `botguard` (own current-thread runtime), one thread per notification, karaoke worker.
- Upstream measured the Linux consequence: ~45 threads, glibc arenas, `malloc_trim` takes 211 MiB to 160 MiB
  PSS and the slack returns at ~15 MiB / 15 min (`src-tauri/src/lib.rs:65-84`).

Fix: `tauri::async_runtime::set` with a 2-4 worker multi-thread runtime built at the top of `run()`; start
`discord` and `autopause` threads only when their setting turns on; on Windows try opting the process into
the segment heap (`<heapType>SegmentHeap</heapType>` in `src-tauri/windows-app-manifest.xml`), which applies
to mpv's and WebView-host allocations too. Alternative for Rust-side allocations: `mimalloc` as
`#[global_allocator]`.
Verify: thread count and private bytes after 30 min of playback, before/after each change separately.

### F10. Startup work that can wait — **M**, effort **S**

All of this runs in the first seconds of every launch (`src-tauri/src/lib.rs:1260-1345`), competing with the
first paint and the first resolve:
- cipher prewarm at 1.5 s (`lib.rs:1330-1336`): always fetches `iframe_api` from the network
  (`src-tauri/src/cipher/fetcher.rs:45-46`), then reads and regex-scans the 2.9 MB player.js;
- PoToken V8 bootstrap at 2.5 s when the stored token expired (F2);
- `account_menu` ping when signed in (`lib.rs:1290-1296`);
- the playlist-membership crawl the UI starts on load (`ui/src/lib/player.svelte.ts:662` ->
  `src-tauri/src/commands.rs:1817`): every owned playlist, up to 50 pages each, when the 6 h TTL lapsed;
- `restore_queue` emits a full `queue-changed` (`src-tauri/src/state.rs:4702`) that may land before the SPA
  listens (it re-reads via `get_queue` anyway).
Fix: gate the first three on "UI mounted + first playback intent or 20-30 s idle"; run the playlist crawl
after the first track has started or on idle; skip the restore-time emit until `UI_MOUNTED`.
Verify: time-to-first-paint and CPU in the first 10 s (WPR/ETW on Windows), before/after.

### F11. Queue rows copied up to four times and serialized through a DOM — **L-M** (large queues), effort **S** / **M**

- `QueueState` holds `items` and a full `shuffle_orig` clone (`src-tauri/src/state.rs:355-358`, clones at
  `:1634`, `:1737`, `:6408`), and `prev_context` keeps the previous queue and its shuffle snapshot
  (`:446-449`, `:495-512`). `SongItem` is ~15 heap strings (`crates/innertube/src/models/metadata.rs:15`).
- Every full emit and persist builds a `serde_json::Value` first: `json!({"items": &q.items, ...})` at
  `state.rs:4050`, `:4078`, `:4130`, `:4585`, all under the queue mutex. Upstream measured 526 B/track
  serialized and 2.6 MB / ~26 ms webview parse for 5,000 tracks (`state.rs:4020-4024`, `:4560-4562`).
- Fix: borrowed `#[derive(Serialize)]` payload structs (no intermediate DOM, shorter lock hold) (S);
  `Arc<SongItem>` rows so `shuffle_orig`/`prev_context` become pointer vectors (M).
- Typical queues (< 500 rows) make this low; a 5,000-track playlist queue makes it ~10+ MB.

### F12. libmpv built-in Lua scripts per deck — **L-M**, effort **S**, hypothesis

`new_mpv` (`crates/player/src/lib.rs:267-372`) disables video, OSD and ytdl but never the built-in scripts.
Hypothesis: depending on the shipped `libmpv-2.dll` build, mpv still starts `stats`, `console`, `select`,
`positioning`, `commands` and `auto_profiles` (each its own thread and Lua state) for a libmpv client.
Fix: best-effort `load-scripts=no`, `load-stats-overlay=no`, `load-console=no` (`load-osd-console` on newer
mpv), `load-select=no`, `load-positioning=no`, `load-commands=no`, `load-auto-profiles=no`, `osc=no`,
`config=no`, using the same "warn and continue" loop as the video options (`:280-293`).
Verify: `LIMUSIC_MPV_LOG=v` and look for "Loading lua script", or count threads in `libmpv-2.dll` with
Process Explorer.

### F13. mpv cache settings: leave as they are — **L**

`demuxer-max-bytes`/`demuxer-max-back-bytes` = 64 MiB with `cache-on-disk=yes`
(`crates/player/src/lib.rs:315-340`). With the disk cache those limits bound packet metadata only (mpv
manual, quoted in the comment at `:322-338`), roughly 1-3 MB for a normal track and up to the cap only for
hour-long mixes; payload lives in a temp file deleted on close. Lowering them would cost instant seeks
(issue #188) for little RAM. `prefetch-playlist` keeps two demuxers open at transitions, which is the gapless
feature. No change recommended; revisit only if F-measurements show mpv's heap growing with mix length.

### F14. SQLite usage — **L**, effort **S**

- One `Mutex<Connection>` (`src-tauri/src/db.rs:15`) called directly from async tasks; WAL +
  `synchronous=NORMAL` (`:167-168`) keep writes cheap, and the default 2 MB page cache is fine.
- No `prepare_cached` anywhere: `get_setting`/`set_setting` (`db.rs:466-480`) re-parse SQL on every call,
  including per-emit reads such as `autoplay_enabled` in `emit_queue` and `history_enabled`
  (`src-tauri/src/state.rs:4306`); loops like `set_playlist_tracks` prepare per row (`db.rs:1063-1074`).
- `queue_position` is written every 5 s during playback (`state.rs:4736-4739`), i.e. a WAL page every 5 s.
Fix: `prepare_cached`; an in-memory settings map with write-through; position every 15-30 s (pause and exit
already flush it, `state.rs:4792-4798`).

### F15. Logging — **L**, effort **S**

`src-tauri/src/lib.rs:493-513`: default filter `info,app_lib=debug` in release, two `fmt` layers (stdout and
file) so every event is formatted twice, and the file writer is an unbuffered `Mutex<File>` (one syscall per
line, on whatever thread logged, the mpv event thread included). On Windows release there is no console
(`src-tauri/src/main.rs:2`), so the stdout layer is pure cost. No size cap.
Fix: drop the stdout layer when not attached to a console; wrap the file in a `BufWriter` or use a
non-blocking writer; cap or rotate. Verify: log bytes per hour of playback.

### F16. Idle wakeups — **L**, effort **S**

- `autopause` wakes every second even while disabled (`src-tauri/src/autopause.rs:20`, `:34-37`); when on, it
  lists SMTC sessions every second where SMTC offers `SessionsChanged`/`PlaybackInfoChanged` events.
- Each mpv event thread wakes every second (`wait_event(1.0)`, `crates/player/src/lib.rs:1214`).
- `record_position` sends a message to the discord thread and the Last.fm task every second even when both
  are disabled (`src-tauri/src/state.rs:4767-4770`).
- Teardown ticker every 30 s (`src-tauri/src/lib.rs:1364-1369`), discord `IDLE_TICK` 15 s
  (`src-tauri/src/discord.rs:76`).
Fix: block indefinitely where shutdown does not need a timeout, spawn integrations only when enabled, skip
the per-second sends when the integration is off, event-driven SMTC.

### F17. rustypipe fallback builds a fresh client per resolve — **L**, effort **S**

`crates/innertube/src/rustypipe_fallback.rs:65-72` builds a new `RustyPipe` (its own reqwest client, TLS
config, storage file read/write) on every fallback resolve. Keep one in a `OnceLock`/`tokio::sync::OnceCell`.

### F18. Track-change event burst — **L**, effort **S**

One track change emits `now-playing`, `queue-index` (with the current `SongItem`), `playback-state`,
`duration`, `position`, karaoke events, and pushes to SMTC, Discord, Last.fm, tray, window title and a toast
(see `emit_own_playback`, `src-tauri/src/state.rs:5980-6002`, for the set). Each emit is a separate eval per
webview (F3). Coalesce into one `track-changed` payload once F3's gateway exists.

### F19. Session refresh loads full music.youtube.com in a hidden webview — **L**, effort **M**

`src-tauri/src/session.rs:196` opens the whole YTM web app (a heavy renderer) to rotate cookies after a
rejection (5 min cooldown). Transient and rare, but on Windows it is also a `CreateCoreWebView2Controller` on
the main thread (the #288 freeze path). Worth revisiting once F1/F2 exist; a lighter page or Google's
cookie-rotation endpoint could do (hypothesis; needs testing against Google).

### F20. Disk hygiene (not RAM) — **L**, effort **S**

`src-tauri/src/cipher/fetcher.rs:55` writes `player_<hash>.js` (~2.9 MB) per rotation and only deletes them on
a self-heal `invalidate`; the log file has no cap (F15). Prune old player files on write.

## Dependency bloat

Counts from `Cargo.lock` (878 packages). Runtime RAM impact is mostly indirect: exe code pages are
file-backed and only touched pages count, so the entries below matter for binary/updater size, build time,
and in D1/D2 for what actually runs.

- **D1. Three JS engines** (ties to F1/F2): V8 via `deno_core 0.331` / `v8 130.0.7` (from
  `rustypipe-botguard 0.1.2`), QuickJS via `rquickjs 0.9` (from `rustypipe 0.11.4`, used by the fallback),
  and the webview for cipher. Target: one (V8 in a worker process).
- **D2. Two reqwest stacks and probably two TLS stacks.** `reqwest 0.12.28` (app, innertube, karaoke,
  rustypipe, botguard) and `reqwest 0.13.4` (tauri 2.11, updater). `reqwest 0.12` resolves `native-tls`,
  `hyper-tls`, `tokio-native-tls` (OpenSSL on Linux: the rpm `depends` in `src-tauri/tauri.conf.json` lists
  `libssl.so.3`) next to `rustls` + `ring`. If any dependency enables reqwest's default `default-tls`,
  `reqwest::Client::builder()` without `.use_rustls_tls()` (`src-tauri/src/http.rs:93`,
  `crates/innertube/src/transport.rs:224`) defaults to native-tls, so the app's own clients may not use the
  rustls the manifests ask for (hypothesis). `quinn` also appears under reqwest 0.12. Verify:
  `cargo tree -e features -i reqwest@0.12.28`, `cargo tree -i native-tls`, `cargo tree -i quinn`. Fix: disable
  the enabler's default features (likely `rustypipe-botguard`), call `.use_rustls_tls()` explicitly, move to
  reqwest 0.13 once rustypipe does.
- **D3. CLI dependencies in the app**: `rustypipe-botguard` pulls `clap` and `env_logger`.
- **D4. lindera 0.30 + embedded IPADIC** (~45 MB in the binary per `src-tauri/Cargo.toml:67-72`), paged in
  only when Japanese romanization runs (`src-tauri/src/romanize.rs:251-258`). RAM is fine; size is not. Option:
  ship the dictionary as an on-demand download like the karaoke models. lindera also pins `encoding_rs`
  through botguard's `deno_web` (`Cargo.toml` comment).
- **D5. Duplicate versions**: `windows` x4 (0.44 souvlaki, 0.54 localzone, 0.61, 0.62
  tauri-winrt-notification), `windows-sys` x6, `zbus` 3 + 5 (souvlaki 0.8.3; Linux), `hashbrown` x4,
  `rand` 0.8 + 0.9, `thiserror` 1 + 2, `png` x2, `webpki-roots` x2, `syn` x3. Build time and some size;
  low runtime impact.
- **D6. `serde_json` `preserve_order`** unified across the graph (F8).
- **D7. tokio features** are lean (`rt-multi-thread, macros, sync, time` + `net, io-util`, `fs` in karaoke);
  nothing to cut. `tracing-subscriber` `env-filter` pulls regex automata; acceptable.

## Already handled upstream (do not redo)

Single shared HTTP client (`src-tauri/src/http.rs:1-14`); `queue-index` vs `queue-changed` fingerprinting and
`queue-appended` (`state.rs:4029-4089`); `KEEP_PLAYED = 200` trimming (`state.rs:6415-6421`); bounded
`video_urls`, `video_replies`, audio-proxy registrations (`audioproxy.rs:71`); streaming audio proxy with one
4 MiB chunk in flight (`audioproxy.rs:42-48`); lazy crossfade deck (`crates/player/src/lib.rs:459-482`); karaoke
worker started on first enable and model unloaded after 30 s idle (`src-tauri/src/karaoke.rs:28`, `:818-822`);
lazy IPADIC; Linux `tune_webview` (cache model, page cache off, media/WebGL off) and `malloc_trim`.

## Restructure proposals

1. **`js` worker service** (F1, F2, D1): one module owning all YouTube JS (BotGuard mint, `sig`, `n`), backed by
   a child process with a typed request/response protocol and idle kill. Replaces `webview.rs`, the cipher
   bridge, the `botguard` thread and the Windows teardown exception.
2. **`PlaybackClock`** (F6, F7, F3, F14, F16): the mpv event thread publishes a
   `watch::Sender<Clock { pos, rate, playing, at, track_gen }>` at <= 4 Hz plus discontinuities. Subscribers
   (UI gateway, SMTC/MPRIS, Discord, Last.fm, watch time, listen/history, karaoke guard, DB persister) pick their
   own cadence. Replaces the hand-wired chain in `on_position` / `record_position`
   (`src-tauri/src/state.rs:4147-4222`, `:4733-4772`).
3. **Player actor** (F5): one thread owns the mpv handles; async API; `is_idle`/`is_paused` from an event-fed
   mirror. The pump never blocks on mpv again.
4. **UI gateway** (F3, F11, F18): one `UiEmitter` that knows window visibility and mini state, drops ticks for
   hidden windows, replays a snapshot on show, coalesces track-change bursts, and only takes borrowed
   `Serialize` payloads. Today ~80 `app.emit` calls are scattered across modules.
5. **Split `state.rs` (8.6k lines) by domain**: `queue/` (the pure `QueueState` algorithms at `:6100-7160` with
   their tests), `auth.rs` (`:834-1400`), `playback.rs` (resolve, start, lookahead, track end/fail,
   `:1407-2890`), `karaoke_glue.rs` (`:2911-3460`), `remote/lt.rs` + `remote/link.rs` (`:4863-5200`,
   `:5797-6100`), `telemetry.rs` (history ping, watch time, listens). `AppState` keeps handles, not logic.
6. **Integrations as lazily started services** (F9, F16): discord, autopause, Last.fm/ListenBrainz, Listen
   Together, device link and karaoke behind a small `start/stop on setting change` trait, so a disabled
   integration has no thread, no channel traffic and no per-second messages.
7. **Domain folders** for the 45 flat modules in `src-tauri/src/`: `playback/`, `extract/` (orchestrator, js
   worker), `library/` (db, local, import, spotify, stats), `lyrics/` (lyrics, romanize), `integrations/`,
   `platform/` (webview tuning per OS, nativevideo, tray, mini, taskbar, appicon).
8. **`platform/webview`**: one per-OS lifecycle module for every webview (Linux `tune_webview` exists; add the
   Windows WebView2 visibility/memory handling from F3), used by main, mini and login windows.
9. **Db layer**: settings cache + `prepare_cached`; keep hot UI state (position, volume, queue index) apart from
   bulk tables; optionally a single writer thread so async tasks never take the SQLite mutex.
10. **innertube typed path** (F8): `post_typed<T>` for endpoints with models, DOM only where a renderer tree
   has to be walked; models own their parsing.

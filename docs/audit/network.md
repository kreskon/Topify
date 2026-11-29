# Network audit: every outbound request

Scope: upstream Limusic 1.5.0-rc.3 as checked out in `Topify-baseline` (Tauri 2 + Rust + Svelte 5 + libmpv).
Method: code reading only. Nothing was built or run, no traffic was captured. Paths are relative to the repo
root and point at `Topify-baseline`; they should still match `Topify` wherever that file has not been edited yet.

Legend: impact **H/M/L**, effort **S/M/L**. "Verified" means the behaviour can be read straight off the code.
"Hypothesis" means it depends on something the code does not show (server behaviour, crate internals, payload
sizes). Each hypothesis names the measurement that would settle it. All payload sizes are estimates unless a code
comment states a measured number.

---

## 0. What one track costs today

A signed-in user on defaults (autoplay on, watch history on, Last.fm and ListenBrainz connected, lyrics panel
open, comments closed, music videos off), playing a track whose stream URL is not cached:

| Step | Requests | Host | Where |
|---|---|---|---|
| `/player` as WEB_REMIX (+ VISIONOS, TVHTML5_SIMPLY when it fails) | 1 (up to 3) | music.youtube.com | `src-tauri/src/orchestrator.rs:270-276`, `:364-372` |
| Tail-range probe of the chosen URL | 1 | `*.googlevideo.com` | `src-tauri/src/orchestrator.rs:864-885` |
| Audio, bounded 4 MiB ranges through the loopback proxy | ~1-2 for a song | `*.googlevideo.com` | `src-tauri/src/audioproxy.rs:48`, `:420` |
| `/next` for the rating and the Song/Video twin | 1 | music.youtube.com | `src-tauri/src/state.rs:3553` |
| `/next` again, same body, for lyrics metadata | 1 (duplicate) | music.youtube.com | `src-tauri/src/lyrics.rs:799`, `:640` |
| Lyrics providers, staggered 300 ms | 2-4 on a hit, up to ~19 on a miss | 9 hosts | `src-tauri/src/lyrics.rs:798-861` |
| Limusic "hint" | 0-1 | lyrics.limusic.app | `src-tauri/src/lyrics.rs:1425-1453` |
| Gapless lookahead: `/player` + probe for the next track | 2 | music.youtube.com, googlevideo | `src-tauri/src/state.rs:2673` |
| Watch-history ping, watch-time reports every 40 s, final report | 1 + ~duration/40 + 1 | s.youtube.com | `src-tauri/src/state.rs:4233-4290`, `src-tauri/src/watchtime.rs:16` |
| Last.fm `updateNowPlaying` + `scrobble` | 2 | ws.audioscrobbler.com | `src-tauri/src/lastfm.rs:420`, `:463` |
| ListenBrainz `playing_now` + `single` | 2 | api.listenbrainz.org | `src-tauri/src/listenbrainz.rs:105`, `:148` |
| Artwork: bar 120, player view 720 (`maxresdefault` for videos), wash 400 (CORS), accent 120 (CORS), next track 120 (CORS) | 3-5 | lh3.googleusercontent.com / i.ytimg.com | `ui/src/lib/components/NowPlaying.svelte:138`, `ui/src/lib/artroom.svelte.ts:62`, `:78`, `ui/src/routes/+layout.svelte:179` |
| Windows SMTC cover at 512 px, fetched by the OS itself | 1 | lh3 / i.ytimg | `src-tauri/src/media.rs:194-208` (souvlaki `CreateFromUri`) |

Roughly **20-25 requests per track** when lyrics are found near the top of the list, **~40** when no provider
has the song. With the comments panel open, add another identical `/next` plus a continuation
(`crates/innertube/src/endpoints.rs:337-353`).

---

## 1. Inventory of outbound traffic

### 1.1 YouTube Music InnerTube (`https://music.youtube.com/youtubei/v1/*`)

One `reqwest::Client` for the whole process, owned by the crate: connect 30 s, total 60 s, idle pool 300 s,
10 idle per host, gzip + brotli (`crates/innertube/src/transport.rs:223-246`). Every POST retries a
connect/timeout error twice (500 ms, then 1 s) and retries once after a session heal on 401/403
(`crates/innertube/src/transport.rs:481-570`). `prettyPrint=false` is always set (`:492`).

| Endpoint | Purpose | Trigger | Frequency | Caching | Approx payload | Where |
|---|---|---|---|---|---|---|
| `player` | Stream URLs, metadata, tracking URLs | Track start, lookahead, retry after a playback 403, music-video picture, Repeat-One / cache-replay ping | 1-4 per track (fallback chain), +1 per replay for `fresh_ping` | Stream URL in SQLite until expiry (`state.rs:1433`, `:1479-1510`); never for uploads, live, rustypipe | ~25-60 KB gzip (est.) | `crates/innertube/src/endpoints.rs:50-75`, `src-tauri/src/orchestrator.rs:217-664`, `:714-731` |
| `next` (bare, `isAudioOnly`) | Rating + Song/Video twin; lyrics metadata; comments tab token | Every track start signed in; every uncached lyrics fetch; comments panel open | 2-3 identical per track | none | ~4 KB gzip (code comment, `state.rs:3551`) | `src-tauri/src/state.rs:3539-3602`, `src-tauri/src/lyrics.rs:632-647`, `crates/innertube/src/endpoints.rs:337-353` |
| `next` + `RDAMVM<id>` / playlist id | Radio hydration, autoplay top-up, dynamic shuffle, playlist twins | `play_song`, queue near tail, once per ~49 rows of a playlist | per queue / per window | none | ~100 KB gzip (code comment, `state.rs:3551`) | `src-tauri/src/state.rs:1576-1584`, `:3613-3672`, `:4384`, `:4435` |
| `navigation/resolve_url` | Follow a region-locked id to its twin | All clients refused a track | per dead track | none | small | `crates/innertube/src/endpoints.rs:289-310`, `src-tauri/src/orchestrator.rs:606-630` |
| `browse` `FEmusic_home` + continuations | Home feed | Home mount after 5 min; up to 6 continuations to find "Forgotten favourites" | per visit past TTL | UI memory, 5 min (`ui/src/lib/pagecache.ts:3`) | ~50-150 KB gzip per page (est.) | `crates/innertube/src/endpoints.rs:686-722`, `ui/src/routes/+page.svelte:215-228`, `:241-275` |
| `browse` artist page | Artist route; **Familiar artists shelf: 8 artist pages per home load** | Home mount, artist visit | 8 per cold home | UI memory 5 min | ~40-100 KB gzip each (est.) | `ui/src/lib/components/FamiliarArtists.svelte:69-90`, `ui/src/lib/browse.ts:50-60` |
| `browse` playlist / album + continuations | Pages, queue fill, community card previews | Visit (always revalidates), play (`fill_playlist`, ≤50 pages), each visible community card | per visit / per play | UI memory 5 min, always revalidated on visit | ~60-150 KB gzip per 100 rows (est.) | `ui/src/routes/playlist/[id]/+page.svelte:544-603`, `src-tauri/src/state.rs:1943-2030`, `ui/src/lib/components/CommunityCard.svelte:34-41` |
| `browse` library grids (`FEmusic_liked_playlists`, albums, artists, subscriptions) | Sidebar, card menus | App start (signed in), sign-in | 4 grid walks per launch, ≤21 pages each | none across launches | ~20-80 KB gzip per page (est.) | `crates/innertube/src/endpoints.rs:625-683`, `ui/src/lib/player.svelte.ts:449-500`, `:2243-2252` |
| `browse` library + **every owned playlist in full** | "Saved in" playlist-membership index | App start when the index is older than 6 h | per 6 h of launches | SQLite, 6 h TTL | all playlists × all pages (≤50 pages each) | `src-tauri/src/commands.rs:1796-1880` |
| `search` (all / songs / videos / cards / live) | Search page, import matching, home Live and Community shelves | Query submit (3 parallel), home (3 live searches/h + 3 playlist searches) | per query | UI memory 5 min; Live 1 h in Rust (`commands.rs:951-975`) | ~30-80 KB gzip (est.) | `ui/src/routes/search/+page.svelte:98-106`, `ui/src/routes/+page.svelte:341-354`, `src-tauri/src/import.rs:452-475` |
| `music/get_search_suggestions` | Typeahead | Typing (debounced) | per pause in typing | none | small | `ui/src/lib/components/SearchSuggest.svelte:53-80` |
| `browse` lyrics (IOS_MUSIC timed, WEB_REMIX plain) | YouTube lyrics provider | Lyrics fetch reaching that slot | ≤2 per song | SQLite lyrics cache | small | `src-tauri/src/lyrics.rs:890-937` |
| `account/account_menu` | Session check, visitor data | Startup (signed in), every 30 min keepalive | 48/day while open | none | small | `src-tauri/src/lib.rs:1284-1325`, `src-tauri/src/state.rs:1358-1380` |
| `like/*`, `playlist/*`, `browse/edit_playlist`, `subscription/*`, `feedback`, comment writes | User actions | User action | on demand | n/a | small | `crates/innertube/src/endpoints.rs:1033-1515` |
| `GET /sw.js_data` | Anonymous visitorData | First run only | once | SQLite setting | small | `crates/innertube/src/transport.rs:651-654`, `src-tauri/src/lib.rs:1256-1271` |
| `HEAD /` | "Is the network up" | `play_on_start`, UI reconnect ladder | backoff 0/2/4/8/15/30 s | none | tiny | `src-tauri/src/http.rs:111-130`, `ui/src/lib/reconnect.ts:32-60` |

### 1.2 YouTube playback and stats

| Endpoint | Purpose | Trigger | Frequency | Caching | Approx payload | Where |
|---|---|---|---|---|---|---|
| `*.googlevideo.com/videoplayback` tail range (last 256 B) | Validate a URL serves to the end | Every resolved URL, every client tried | 1 per candidate URL | none | 256 B | `src-tauri/src/orchestrator.rs:864-885` |
| `*.googlevideo.com/videoplayback` bounded ranges | Audio bytes for mpv, via loopback proxy | Playback, every seek outside mpv's cache | 4 MiB per request, sequential | mpv demuxer cache 64 MiB fwd/back, **per load only** | ~1.2 MB/min at Opus 160k | `src-tauri/src/audioproxy.rs:48`, `:410-470`, `:462-520`, `crates/player/src/lib.rs:314-347` |
| `*.googlevideo.com` video (720p) | Music-video picture | Music videos setting on: every video track (see N12) | per video track | `video_urls` 4 h, 8 entries (`state.rs:636`) | ~5-20 MB/track (est.) | `src-tauri/src/state.rs:741-775`, `ui/src/lib/components/VideoSurface.svelte:110-128`, `src-tauri/src/videoproxy.rs:155` |
| `manifest.googlevideo.com` HLS | Live broadcasts | Live track | per load | none | small | `src-tauri/src/orchestrator.rs:888-896` |
| `s.youtube.com/api/stats/playback` | Watch-history registration | Play crosses the threshold, history on, signed in | 1 per play | ping URL cached with the stream row, spent once | tiny | `src-tauri/src/state.rs:4233-4268`, `crates/innertube/src/transport.rs:660-707` |
| `s.youtube.com/api/stats/watchtime` | Heard stretches | Every 40 s while playing, on pause, on end | ~duration/40 + 2 | n/a | tiny | `src-tauri/src/watchtime.rs:16`, `src-tauri/src/state.rs:4271-4290` |

### 1.3 Extraction support (cipher, PoToken, fallback)

| Endpoint | Purpose | Trigger | Frequency | Caching | Approx payload | Where |
|---|---|---|---|---|---|---|
| `www.youtube.com/iframe_api` | Current player hash | Every `ensure_analyzed` that owes work: startup prewarm (+1.5 s), after each self-heal, unknown-hash retry every 15 min | several per session | **none** (hash file written, never read back) | ~10-20 KB (est.) | `src-tauri/src/cipher/fetcher.rs:45-80`, `src-tauri/src/lib.rs:1329-1337`, `src-tauri/src/cipher/mod.rs:42` |
| `www.youtube.com/s/player/<hash>/.../base.js` | player.js for STS + decipher | Cache older than 6 h, or deleted by self-heal | ≥1 per 6 h of use | disk, 6 h TTL keyed by hash | ~2.9 MB raw (code comment, `cipher/mod.rs:330`) | `src-tauri/src/cipher/fetcher.rs:16`, `:52-58`, `:96-103` |
| `raw.githubusercontent.com/ZemerTeam/zemer-cipher/...` and `.../MetrolistGroup/faraday/...` | Community cipher config registries | Unknown player hash; stream rejected (self-heal) | ≤1 per 5 min each | disk merged table, no ETag | small (est.) | `src-tauri/src/cipher/config.rs:32-35`, `:173-235` |
| BotGuard (`www.youtube.com/api/jnn/v1/*`, via `rustypipe-botguard`) | PoToken integrity token | No valid stored session token (12 h), minter expired or failed | up to 8 bootstraps per mint (`MAX_BOOTSTRAPS`), ~1-in-3 accepted | session token in SQLite until expiry | interpreter JS + challenge per bootstrap (est. 100s of KB) | `src-tauri/src/potoken/botguard.rs:46`, `:200-245`, `src-tauri/src/potoken/mod.rs:118-140` |
| rustypipe (`music.youtube.com`, `www.youtube.com`, googlevideo) | Last-ditch resolve | Every client failed for a non-upload | per dead track | rustypipe's own storage in `%TEMP%/limusic-rustypipe` | visitor data + its own `/player` calls (est.) | `crates/innertube/src/rustypipe_fallback.rs:63-97`, `src-tauri/src/orchestrator.rs:631-664` |

### 1.4 Session

| Endpoint | Purpose | Trigger | Frequency | Caching | Where |
|---|---|---|---|---|---|
| `accounts.google.com/ServiceLogin`, `/AddSession` (webview) | Sign in | User action | on demand | webview's own cookie jar | `src-tauri/src/session.rs:52-58` |
| `music.youtube.com/` full page in a hidden webview | Re-mint a rejected session | 401/403 on a signed-in request | ≤1 per 5 min (`REFRESH_COOLDOWN`) | webview HTTP cache | `src-tauri/src/session.rs:25-30`, `:183-290` |

### 1.5 Lyrics (`src-tauri/src/lyrics.rs`)

Fetch order (`PROVIDERS`, `:70-71`): Limusic, Boidu, Unison, LyricsPlus, LRCLIB, YouTube, Netease, QQ, Kugou.
Provider *i* starts at *i* × 300 ms (Limusic takes no slot), answers are read in order, the first synced one
wins and drops the rest (`:798-878`). Each provider is bounded at 10 s. Hits are cached in SQLite forever,
misses for 24 h (`:48`). The whole walk first awaits `/next` (`:799`).

| Host | Requests per song | Timeout | Where |
|---|---|---|---|
| `lyrics.limusic.app/v1/lyrics/{id}?title&artist&duration` (+ by id alone for music videos) | 1-2 | 2 s | `:1356-1396`, `:743-749` |
| `lyrics.limusic.app/v1/hints` POST (title, artist, album, duration) | 0-1 | 8 s | `:1425-1453` |
| `lyrics.limusic.app` recheck (ETag/304) of cached lyrics: Limusic's daily, any other source's weekly | 1 per song per day/week | 2 s | `:52-55`, `:506-538` |
| `lyrics-api.boidu.dev/getLyrics` | 1-2 (with and without album) | 8 s | `:1221-1280` |
| `unison.betterlyrics.org/lyrics` | 1 | 8 s | `:1458-1499` |
| `lyricsplus.binimum.org/v2/lyrics/get` | 1 | 8 s | `:1512-1588` |
| `lrclib.net/api/get`, `/api/search` | 1-4 | 15 s | `:958-1083` |
| music.youtube.com lyrics browse | 1-2 | 60 s | `:890-937` |
| `music.163.com` search + lyric | 2 | 8 s | `:1665-1727` |
| `c.y.qq.com` search + song + lyric | 3 | 8 s | `:1729-1781` |
| `songsearch.kugou.com`, `krcs.kugou.com`, `lyrics.kugou.com` | 3 | 8 s | `:1783-1833` |

### 1.6 Scrobbling and presence

| Endpoint | Purpose | Trigger | Frequency | Where |
|---|---|---|---|---|
| `ws.audioscrobbler.com/2.0/` | `track.updateNowPlaying`, `track.scrobble`, `auth.*`, `user.getInfo` | Track start, scrobble threshold, connect, settings | 2 per track | `src-tauri/src/lastfm.rs:52-53`, `:420`, `:463`, `:750-880` |
| `www.last.fm/api/auth/` (browser) | OAuth-like token approval | Connect | on demand | `src-tauri/src/lastfm.rs:807-840` |
| `api.listenbrainz.org` (or a custom root) | `playing_now`, `single`, `validate-token` | Track start, scrobble threshold, connect | 2 per track | `src-tauri/src/listenbrainz.rs:23`, `:105`, `:148`, `:233` |
| Discord IPC (local socket, no HTTP from us) | Rich presence | Track/state change, 45 s refresh while playing | ≤5 per 21 s | `src-tauri/src/discord.rs:57-110`, `:86` |

### 1.7 Listen Together and device link (WebSocket)

| Endpoint | Purpose | Trigger | Frequency | Where |
|---|---|---|---|---|
| `wss://sync.limusic.app/ws` (default) | Listen Together room | Create/join only | Ping every 25 s, queue (≤50 tracks) re-sent on every queue change | `src-tauri/src/listentogether/mod.rs:92`, `:425-460`, `src-tauri/src/state.rs:5776-5791` |
| same server, device-link room | Phone remote / "Continue here" | **Always connected once a device is linked**, from startup | Ping every 25 s, playback/status/volume on change | `src-tauri/src/devicelink.rs:9-11`, `:516-560` |

### 1.8 Updates and changelog

| Endpoint | Purpose | Trigger | Frequency | Caching | Where |
|---|---|---|---|---|---|
| `github.com/SimoHypers/limusic/releases/latest/download/latest.json` | Stable updater manifest (minisign-verified with the author's key) | App open, then every 6 h | 4/day | none | `src-tauri/tauri.conf.json:71-74`, `ui/src/lib/updater.svelte.ts:17`, `:63`, `ui/src/routes/+layout.svelte:208-211` |
| `github.com/SimoHypers/limusic/releases/download/beta/latest.json?t=<now>` | Beta channel | Same, beta channel | 4/day, cache-busted | none | `src-tauri/src/commands.rs:3153-3196` |
| `api.github.com/repos/SimoHypers/limusic/releases?per_page=20` | Changelog; update fallback when the manifest is broken | About tab, updater fallback | once per process | process memory | `src-tauri/src/commands.rs:3083-3122`, `ui/src/lib/updater.svelte.ts:82` |
| Release asset download (`objects.githubusercontent.com`) | Installer / AppImage | User accepts an update | on demand | n/a | tauri-plugin-updater |

### 1.9 Import (Spotify)

| Endpoint | Purpose | Trigger | Frequency | Where |
|---|---|---|---|---|
| `open.spotify.com/embed/...` | Playlist metadata + first 100 rows, token | Import, auto-update of imported playlists | every 6 h per auto playlist (`AUTO_EVERY`), checked every 30 min from +120 s | `src-tauri/src/spotify.rs:141-190`, `src-tauri/src/import.rs:1749-1800` |
| `api-partner.spotify.com/pathfinder/v2/query` | Rows past 100 | Same | 1 per 100 rows, 400-800 ms apart | `src-tauri/src/spotify.rs:285-420` |
| `open.spotify.com/` + `open.spotifycdn.com/.../web-player.*.js` | Re-read the persisted-query hash | Built-in hash rejected | once per process (memory only) | `src-tauri/src/spotify.rs:291-321` |
| `i.scdn.co` (cover) | Carry the playlist cover over | Import | once | `src-tauri/src/import.rs:1270-1290` |
| InnerTube `search` | Track matching | Import, update | paced and budgeted (`before_youtube`) | `src-tauri/src/import.rs:406-475` |

### 1.10 Karaoke downloads (opt-in)

| Endpoint | Purpose | Where |
|---|---|---|
| `github.com/TRvlvr/model_repo/releases/...` | UVR separation models | `crates/karaoke/src/models.rs:56`, `:141` |
| `api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime*`, `microsoft.ai.directml` | ONNX Runtime / DirectML | `crates/karaoke/src/runtime_pkg.rs:54-210` |
| `files.pythonhosted.org/.../onnxruntime_ep_webgpu...` | Linux WebGPU EP | `crates/karaoke/src/runtime_pkg.rs:93` |
| `aka.ms/vc14/vc_redist.x64.exe` (link only) | VC++ runtime | `crates/karaoke/src/runtime.rs:46`, `ui/src/lib/api.ts:437` |

Downloads resume with `Range` and are SHA-256 checked (`crates/karaoke/src/download.rs:149-330`). When karaoke
is on, the current and next two tracks are fully downloaded for separation (`src-tauri/src/state.rs:2600-2610`).

### 1.11 Image loads from the UI (webviews)

No CSP (`src-tauri/tauri.conf.json:31`), no remote fonts or CDNs. Hosts: `lh3.googleusercontent.com`,
`yt3.ggpht.com` / `yt3.googleusercontent.com`, `i.ytimg.com`, `lastfm-img2.akamaized.net` / fastly (Last.fm
profile), avatar URLs returned by `lyrics.limusic.app` (`ui/src/lib/components/LimusicAccountSettings.svelte:98`,
`ui/src/routes/team/+page.svelte:113`). Sizes are set by `thumb()` (`ui/src/lib/thumb.ts:8-23`): lh3/yt3 URLs
are rewritten to `=w{px}-h{px}` / `=s{px}`; i.ytimg video thumbs pass through unchanged unless `px >= 720`,
which swaps in `maxresdefault.jpg`. The webview HTTP cache applies (WebKitGTK uses `DocumentBrowser`,
`src-tauri/src/lib.rs:165-168`).

### 1.12 Loopback only (not outbound)

`audioproxy` and `videoproxy` listen on `127.0.0.1:<ephemeral>` with a random path token
(`src-tauri/src/audioproxy.rs:100-140`, `src-tauri/src/videoproxy.rs`). The cipher webview runs player.js from
the `limusicharness://` scheme and fetches nothing itself.

### 1.13 Startup sequence (signed in, nothing playing)

Fired without user action, in rough order: `account/account_menu` (`lib.rs:1290-1300`); cipher prewarm at
+1.5 s: `iframe_api` (+ `base.js` if the 6 h cache lapsed) (`lib.rs:1329-1337`); PoToken prewarm at +2.5 s, a
BotGuard bootstrap only without a stored token (`lib.rs:1338-1343`); updater manifest
(`+layout.svelte:208`); `lyrics.limusic.app/v1/auth/providers` and, with a contributor session, `/v1/me` and
the review queue (`ui/src/lib/limusic.svelte.ts:60-73`); four library grid walks (`player.svelte.ts:2243-2247`);
the playlist-membership crawl if the index is >6 h old (`player.svelte.ts:2252`, `commands.rs:1817`); Home's
fan-out (N6); the device-link WebSocket if a phone was ever linked; Spotify auto-update at +120 s.

---

## 2. Inefficiencies, ranked by impact

### N1. Playlist-membership crawl re-reads every owned playlist in full every 6 hours, and duplicates the library walk — **H / M**

- Where: `src-tauri/src/commands.rs:1796-1880`; trigger `ui/src/lib/player.svelte.ts:642-666`, `:2252`;
  the same grid in `src-tauri/src/commands.rs:1315-1320`.
- Problem: when the stamp is older than `PLAYLIST_INDEX_TTL_SECS` (6 h), startup walks the library grid, then
  sequentially fetches **every** owned playlist and up to 50 continuation pages each (Liked Music alone can be
  thousands of rows). At the same moment `get_library` walks the same library grid again in parallel. A user with
  30 playlists and a 3,000-track Liked Music pays roughly 100+ InnerTube requests and several MB of JSON on any
  launch more than 6 h after the last one. Verified.
- Fix: (1) single-flight `library_playlists` for a few seconds so both callers share one walk; (2) re-crawl only
  playlists whose grid subtitle (track count) or thumbnail changed since the last crawl, keep the rest;
  (3) raise the TTL to 24-72 h, since in-app edits already update the index locally (`noteSavedIn`,
  `player.svelte.ts:670`); (4) run it at idle priority after the first page has painted.
- Measure: count `browse` requests in `limusic.log` on a launch with a stale stamp.

### N2. The same `/next` is sent 2-3 times per track, and lyrics wait on it before asking anyone — **H / S**

- Where: `src-tauri/src/state.rs:2647` → `:3553` (rating refresh); `src-tauri/src/lyrics.rs:799` → `:640`
  (lyrics metadata); `crates/innertube/src/endpoints.rs:337-353` (comments tab lookup). All three send the same
  body: context + `videoId` + `isAudioOnly: true` (`endpoints.rs:253-275`).
- Problem: signed in, every track start sends a bare `/next` for the rating; an uncached lyrics fetch sends the
  identical request again; the comments panel sends it a third time. Worse, `fetch` awaits that `/next` before
  starting **any** provider, although only the YouTube provider needs its `lyrics_browse_id`, and duration/album
  are usually already in the request (`ui/src/lib/nowlyrics.svelte.ts:30-40`). That puts one full InnerTube round
  trip in front of every lyrics lookup. Verified.
- Fix: a per-`(videoId, playlistId, account)` single-flight memo of the parsed `/next` with a ~60 s TTL in
  `AppState` (or in `InnerTube::next`). In `lyrics::fetch`, start the providers immediately and await `/next`
  only inside `youtube_get`, or up front only when `duration` is missing. Saves 1-2 requests per track and
  ~0.3-0.7 s of lyrics latency.

### N3. HTTP/2 is probably never negotiated, and the TLS backend is not the one the manifests ask for — **M-H / S (hypothesis)**

- Where: `src-tauri/Cargo.toml:41`, `crates/innertube/Cargo.toml:12`, `src-tauri/src/http.rs:93-105`,
  `crates/innertube/src/transport.rs:224-243`. `rustypipe` 0.11.4 and `rustypipe-botguard` 0.1.2 depend on
  `reqwest` with **default features** (checked in the local cargo registry), and `Cargo.lock` lists `native-tls`,
  `hyper-tls` and `h2` under reqwest 0.12.
- Problem: feature unification turns on `default-tls` (native-tls) and `http2` for every reqwest 0.12 client in the
  binary. With both TLS backends compiled in, `Client::builder()` defaults to native-tls (SChannel on Windows),
  and native-tls only offers ALPN `h2` with the `native-tls-alpn` feature, which nobody enables. So every
  connection to music.youtube.com and googlevideo is likely HTTP/1.1: no multiplexing for Home's 15-25 parallel
  calls (N6), a TLS handshake per extra parallel connection, and two TLS stacks in the binary.
- Fix: call `.use_rustls_tls()` on both builders (and on rustypipe's if it exposes one), keep `http2` explicit in
  the features, set `.http2_adaptive_window(true)`. Optionally set `default-features = false` cannot be forced on
  rustypipe, so the explicit builder call is the reliable lever.
- Measure: log `resp.version()` once per host at debug level.

### N4. Lyrics fan out to up to 9 hosts (~19 requests) per new song, and misses re-run daily — **M-H / S**

- Where: `src-tauri/src/lyrics.rs:60`, `:70-71`, `:798-878`, `:48`.
- Problem: on a song no provider has, all nine start within 2.1 s and run to completion: Boidu ×2, LRCLIB ×4,
  QQ ×3, Kugou ×3, Netease ×2, YouTube ×2, Unison, LyricsPlus, Limusic. The "no lyrics" verdict lives 24 h, so a
  regularly played instrumental-ish track repeats the whole fan-out every day. The three CN providers are slow and
  far away for most users and every one of them receives title + artist for every song.
- Fix: (1) default-off Netease/QQ/Kugou unless the title or artist has CJK characters (or the UI locale is
  zh/ja/ko); (2) grow the stagger after the first three (e.g. 300 ms → 800 ms) so a late hit cancels more;
  (3) raise `MISS_TTL_SECS` to 7 days and re-ask only the top two providers on expiry; (4) remove Limusic from the
  chain (see section 3).

### N5. No negative cache for unplayable tracks; each attempt re-runs the full fallback chain, and its last step is almost always wasted — **M-H / S**

- Where: `src-tauri/src/orchestrator.rs:330-664`, `crates/innertube/src/rustypipe_fallback.rs:63-97`,
  `src-tauri/src/state.rs:2453-2530`, `:2673-2700`, `src-tauri/src/db.rs:729-800` (positive cache only).
- Problem: a dead or region-locked track costs WEB_REMIX `/player` → VISIONOS → TVHTML5_SIMPLY (each with a
  probe if it returned a URL) → `navigation/resolve_url` → a full recursive resolve of the twin → rustypipe. The
  rustypipe step builds a **new client per call** (new pool, new TLS, its own visitorData fetch, no user proxy),
  and its URL is then rejected by the tail probe because googlevideo caps those URLs at the first MiB
  (`orchestrator.rs:633-636`, comment at `:848-855`). The lookahead removes up to 3 such tracks per prime, and the
  same ids come back on the next queue load, so a region-locked playlist burns ~8-15 requests per dead track
  every time it is played. Verified (the "always capped" part is the code's own 2026-09-22 measurement).
- Fix: store "unplayable, reason R" per videoId in SQLite for 6-24 h (not for `Unreachable` or `SignInRequired`)
  and skip without network; gate rustypipe behind a setting (default off) or a circuit breaker that disables it
  for the session after N capped URLs; build the rustypipe client once in a `OnceLock` with the user proxy.

### N6. Opening Home fans out into 15-25+ requests, eight of them full artist pages — **H / M**

- Where: `ui/src/lib/components/FamiliarArtists.svelte:28-34`, `:69-90`; `ui/src/routes/+page.svelte:215-228`,
  `:341-354`; `src-tauri/src/commands.rs:951-975`; `ui/src/lib/components/CommunityCard.svelte:34-70`.
- Problem: a cold Home loads the feed, up to 6 continuations to find one shelf, `get_live_now` (3 searches, 1 h
  cache), `cater` (3 playlist searches), **8 full artist pages** to show name + photo + subscriber count, and one
  full playlist page per community card that scrolls into view (to show 3 track titles). The memory cache lives
  5 minutes and dies with the process, so this repeats on every launch.
- Fix: persist a small artist header (name, avatar URL, subscribers, subscribed) in SQLite with a 24 h TTL and read
  it before falling back to `getArtist`; cap the seekForgotten walk at 2 pages or run it on idle; cache the
  community previews' first three rows with the card instead of the whole playlist page; persist the Home first
  page across launches and revalidate it in the background.

### N7. Thumbnails: video thumbs at full size in tiny slots, JPEG instead of WebP, no DPR awareness, 4 sizes of one cover per track — **M / S**

- Where: `ui/src/lib/thumb.ts:8-23`, `crates/innertube/src/models/metadata.rs:1171-1189` (`last_thumbnail` takes
  the largest), `ui/src/lib/components/NowPlaying.svelte:138`, `ui/src/lib/artroom.svelte.ts:62`, `:78`,
  `ui/src/lib/artcolor.ts:145-148`, `ui/src/routes/+layout.svelte:179`.
- Problem: (1) for `i.ytimg.com/vi/<id>/…` the parser keeps the largest variant (often `hq720.jpg`,
  1280×720) and `thumb()` returns it unchanged below 720 px, so music-video rows (search videos, queue, history,
  podcasts) load ~50-150 KB images into 40-96 px slots; (2) lh3/yt3 URLs keep the `-rj` (force JPEG) suffix;
  `-rw` serves WebP, typically 25-35 % smaller; (3) sizes are fixed (`96` for a 40 px row, `400` for a ~180 px
  card) regardless of `devicePixelRatio`; (4) one cover is requested at 120 (bar), 720 (player view), 400 with CORS
  (wash) and 120 with CORS (accent): CORS and no-CORS loads do not share Chromium's memory cache.
- Fix: in `thumb()`, map i.ytimg video thumbs by size: `px <= 120` → `default.jpg` (120×90), `<= 320` →
  `mqdefault.jpg` (320×180, always present), `<= 480` → `hqdefault.jpg`; optionally `vi_webp/<id>/mqdefault.webp`.
  Replace `-rj` with `-rw` for lh3/yt3. Bucket `px × devicePixelRatio` into {64, 120, 240, 400, 720}. Load the
  bar/accent 120 with `crossorigin="anonymous"` too so the accent read hits the same cache entry.
- Hypothesis for `-rw` and `vi_webp`: check a handful of URLs by hand before rolling out.

### N8. player.js is re-downloaded although its file name already pins its content — **M / S**

- Where: `src-tauri/src/cipher/fetcher.rs:16`, `:45-59`, `:63-75`, `:77-80`, `:96-103`;
  `src-tauri/src/cipher/mod.rs:157`, `:225-238`.
- Problem: `player_<hash>.js` is content-addressed, yet `read_if_fresh` expires it after 6 h, so a user who opens
  the app daily re-downloads the same ~2.9 MB file whenever the hash has not rotated. Meanwhile the hash lookup
  (`iframe_api`), the part that actually changes, is fetched on every analysis and never cached
  (`current_hash.txt` is written and never read). Every self-heal deletes the file again (`invalidate`). Neither
  request has a timeout, and `signature_timestamp()` is the first await of every resolve
  (`orchestrator.rs:248`), so a stalled `iframe_api` stalls playback.
- Fix: keep `player_<hash>.js` until the hash changes (prune others); cache the hash for ~1-6 h and refresh it in
  the background; on self-heal re-check the hash instead of deleting the file; add 15 s / 60 s timeouts; wrap
  `ensure_analyzed`'s fetch in a single-flight mutex (today the `inner` lock is released before the fetch, so
  concurrent callers can each download; hypothesis on how often that overlaps).

### N9. Replays re-download the whole track; the stream-URL cache does not save the `/player` either — **M-H / M-L**

- Where: `crates/player/src/lib.rs:314-347` (mpv `cache-on-disk` is per load), `src-tauri/src/audioproxy.rs`,
  `src-tauri/src/state.rs:1433-1475`, `:4233-4240`, `src-tauri/src/orchestrator.rs:714-731`.
- Problem: mpv's disk cache is a scratch file per playback, so On Repeat, a queue played twice, or a track played
  again an hour later fetches every byte again (~4-10 MB per song). On a stream-cache hit the code skips
  `/player`, but for a signed-in user with history on, `register_play` then calls `fresh_ping`, which sends a
  full `/player` just to read two tracking URLs and throws the rest away.
- Fix: a persistent LRU audio cache in the audio proxy keyed by `(videoId, itag)` with a size cap (the karaoke
  cache already has the eviction machinery, `crates/karaoke/src/cache.rs`); serve ranges from it before going
  upstream. In `fresh_ping`, use the reply to refresh the stream-cache row (URL, expiry) instead of discarding it.

### N10. Revalidate-on-every-visit plus no cross-launch cache for browse data — **M / M**

- Where: `ui/src/lib/pagecache.ts:1-27`, `ui/src/routes/playlist/[id]/+page.svelte:544-603`,
  `ui/src/routes/album/[id]/+page.svelte:87-102`, `ui/src/routes/artist/[id]/+page.svelte:58-94`,
  `ui/src/lib/player.svelte.ts:449-500`.
- Problem: playlist, album and artist pages show the cached copy and refetch anyway on every visit, even a
  back-navigation seconds later. The cache is in memory only (80 entries, 5 min), so every launch re-walks the four
  library grids (up to 21 sequential pages each) before the sidebar is complete.
- Fix: skip the revalidation when the entry is younger than ~60 s; persist library grids and the last-seen
  playlist headers in SQLite and revalidate them in the background after first paint; revalidate library extras
  (albums, artists, subscriptions) lazily when Library is opened.

### N11. Every search sends three searches — **M / S**

- Where: `ui/src/routes/search/+page.svelte:98-106`.
- Problem: each query sends `search` (all), `search` (songs filter) and `search` (videos filter) in parallel, and a
  cache hit still re-sends all three. Most users look at the mixed results first.
- Fix: send the mixed search first; fetch songs/videos when their tab or section is shown (or after the first
  paint, at low priority); skip the revalidation on a hit younger than ~60 s.

### N12. Music videos (opt-in) download the picture even when nobody is looking — **M / S (hypothesis)**

- Where: `ui/src/lib/components/VideoSurface.svelte:10-20`, `:110-128`, `:320-326`;
  `ui/src/lib/player.svelte.ts:1984`; `src-tauri/src/state.rs:741-775`, `crates/player/src/video.rs:64-87`.
- Problem: with "music videos" on, Windows/macOS keep one `<video preload="auto">` always mounted and attach the
  720p stream for every video track, also with the player view closed (only a hidden window past a grace period
  releases it). Linux resolves the video and adds it to mpv for every video track; `vid=no` stops decoding, but
  whether mpv's external-file demuxer stops reading is not visible in the code. The resolve itself can cost an
  extra `/player` + probe.
- Fix: resolve and attach the picture only while the player view or theater mode is open (or after the user has
  opened it once during this track); keep the resolved URL cached as today so opening is still instant-ish.
- Measure: bytes received on the video proxy / googlevideo while the view is closed.

### N13. The cold-start path is a chain of sequential round trips — **M / M**

- Where: `src-tauri/src/orchestrator.rs:248-276`, `:330-390`; `src-tauri/src/state.rs:1563-1584`.
- Problem: STS (may need `iframe_api` + `base.js`) → session PoToken → WEB_REMIX `/player` → decipher → n-transform
  → streaming PoToken → probe → load; on a refusal, VISIONOS and TVHTML5_SIMPLY are asked one after the other.
  In `play_song` the radio `/next` is only sent after `start_current` has resolved and loaded the stream.
- Fix: start the radio `/next` concurrently with `start_current`; when WEB_REMIX returns not-OK, fire VISIONOS and
  TVHTML5_SIMPLY together and take the first that validates (hedged request); keep STS off the hot path by
  using the last known STS while a refresh runs in the background.

### N14. Startup work that could wait — **L-M / S**

- Where: `ui/src/lib/limusic.svelte.ts:60-73`; `src-tauri/src/lib.rs:1290-1310`, `:1329-1343`;
  `ui/src/lib/player.svelte.ts:2247`; `src-tauri/src/state.rs:1358-1380`.
- Problem: `/v1/auth/providers` goes to `lyrics.limusic.app` on every launch for every user, contributor or not;
  cipher prewarm runs even when the app starts to the tray and never plays; library extras (3 grid walks) load
  before any card menu needs them; `account_menu` keepalive runs every 30 min even while other signed-in requests
  are rotating the cookies anyway.
- Fix: ask `/v1/auth/providers` (if the feature survives at all) when Contributing or the editor opens; prewarm the
  cipher on first window focus or first play intent when started minimized; reset the keepalive timer on every
  successful signed-in request so it only fires when the app is actually idle.

### N15. Self-heal churn every 5 minutes while a web client keeps failing — **M / S**

- Where: `src-tauri/src/orchestrator.rs:149-165`, `:554`, `:582`, `:900-915`; `src-tauri/src/cipher/mod.rs:225-238`;
  `src-tauri/src/cipher/config.rs:32-35`, `:173-235`.
- Problem: any web-client URL that fails its probe triggers a heal at most every 5 min: both registries are
  downloaded again without `If-None-Match`, player.js is deleted (so re-downloaded, N8), the cipher webview is
  destroyed and rebuilt, and the session PoToken is dropped. When the cause is something a heal cannot fix (a
  rejected PoToken class, an IP flag), this repeats for the whole listening session.
- Fix: exponential backoff (5 → 15 → 60 min) when a heal changed nothing; conditional GETs (ETag /
  `If-Modified-Since`, raw.githubusercontent supports both) for the registries; keep player.js (N8).

### N16. Field masks on `/player` and `/next` — **M / S (hypothesis)**

- Where: `crates/innertube/src/transport.rs:614-648`, `crates/innertube/src/endpoints.rs:50-75`, `:253-287`.
- Problem: `/player` returns captions, storyboards, microformat, heartbeat and player config the app never reads;
  `/next` radio replies are ~100 KB gzipped.
- Fix: try `X-Goog-FieldMask` (Google's front end honours it on many APIs) with only `playabilityStatus,
  streamingData, videoDetails, playbackTracking, playerConfig.audioConfig` for `/player`. Hypothesis: confirm
  that YouTube honours it on `youtubei/v1` and that nothing parsed goes missing; gate behind a flag.

### N17. Gapless lookahead is primed the moment a track starts — **L / S**

- Where: `src-tauri/src/state.rs:1569`, `:1647`, `:2673-2870`; karaoke next-two at `:2600-2610`.
- Problem: in skip-heavy listening (radio browsing) the next track's `/player` + probe (and, with karaoke, two
  full audio downloads) are wasted when the user jumps elsewhere. The URL is cached for hours, so nothing is gained
  by priming in the first second.
- Fix: prime once playback passes ~20 s or 30 % of the track, or immediately only when less than ~60 s remain.

### N18. Spotify's healed query hash dies with the process — **L / S**

- Where: `src-tauri/src/spotify.rs:291-321` (the code's own `ponytail` note).
- Problem: once the built-in hash is stale, each launch's first auto-update re-downloads the Spotify web-player
  bundle (several MB) to find it again.
- Fix: persist `HEALED_HASH` in `settings` with the date it was read.

### N19. Windows media controls fetch the cover themselves — **L / S**

- Where: `src-tauri/src/media.rs:184`, `:194-208` (souvlaki uses `RandomAccessStreamReference::CreateFromUri`).
- Problem: a separate 512 px download per track by the OS, outside the app's proxy setting.
- Fix: download the 512 px cover through `http::client()` into a small temp file and hand SMTC a `file://` URI
  (also fixes the proxy bypass).

### N20. WebSocket traffic: full queue resend — **L / M**

- Where: `src-tauri/src/state.rs:5776-5791`, `:5099-5130`; `src-tauri/src/devicelink.rs:540-560`.
- Problem: every queue edit re-sends the next 50 tracks (~40 KB per message per the server's comment,
  `crates/sync-server/src/main.rs:37`) to the room and to the device link; the device link stays connected with
  25 s pings for as long as a device is linked.
- Fix: debounce queue broadcasts (~500 ms) and send diffs or a queue hash; connect the device link only while the
  app is playing or the phone is online (server push).

### Lower-priority notes

- `http::client()` has no `connect_timeout` and no client-wide read timeout (`src-tauri/src/http.rs:88-107`). The
  registry fetch (`cipher/config.rs:192`) and the player.js fetches (`cipher/fetcher.rs:86`) set none per request.
  Add a client-level `connect_timeout(10s)` and per-call timeouts.
- `refresh_session` loads the whole music.youtube.com web app in a hidden webview to rotate cookies
  (`src-tauri/src/session.rs:183-290`). Hypothesis: a lighter page on the same origin (or
  `accounts.google.com/RotateCookies`) would do; measure before changing.
- The audio proxy fetches chunks strictly one after another (`src-tauri/src/audioproxy.rs:462-520`). Fetching
  chunk n+1 while streaming chunk n would hide one RTT per 4 MiB; small win, only on long mixes.

### Already done well (keep)

One shared reqwest client in `src-tauri` (`http.rs:1-14`); gzip + brotli on; SQLite stream-URL cache with a
track-length horizon; lyrics cache with a miss TTL and ETag/304 rechecks; staggered (not serial) lyrics
providers; PoToken session token persisted for its lifetime; Live shelf cached 1 h; release notes cached per
process; import requests paced and budgeted; community cards fetch only once on screen for 120 ms; search
suggestions debounced; Discord updates rate-limited to its gateway budget; queue messages capped at 50 tracks;
bounded-range audio proxy that avoids googlevideo's open-ended throttle.

---

## 3. Dependencies on the original author's infrastructure

Everything below is owned or operated by the Limusic project or its author (SimoHypers). Third-party community
services the app also uses are listed separately at the end.

| # | Dependency | Where | What breaks or changes without it | Options (recommended first) |
|---|---|---|---|---|
| D1 | **Updater manifest + signing key**: `github.com/SimoHypers/limusic/releases/latest/download/latest.json` and the author's minisign `pubkey` | `src-tauri/tauri.conf.json:71-74` | Left as is, a Topify build polls Limusic's releases 4×/day and will offer, verify and install **Limusic's** signed builds over Topify. This is the most urgent item. | **Own GitHub repo releases + own key** (`tauri signer generate`, CI secrets `TAURI_SIGNING_PRIVATE_KEY*`), new endpoint; or disable `tauri-plugin-updater` until releases exist |
| D2 | Beta channel manifest `github.com/SimoHypers/limusic/releases/download/beta/latest.json` | `src-tauri/src/commands.rs:3153-3155` | Same as D1 for the beta channel | Point at own repo's `beta` tag, or remove the channel setting |
| D3 | Releases API `api.github.com/repos/SimoHypers/limusic/releases?per_page=20` | `src-tauri/src/commands.rs:3097-3098`; fallback in `ui/src/lib/updater.svelte.ts:82` | About ▸ What's new shows Limusic's changelog; the broken-manifest fallback reports Limusic versions as Topify updates | Own repo; or ship the changelog in the bundle and drop the network call |
| D4 | Download page link `github.com/SimoHypers/limusic/releases/latest` | `ui/src/lib/updater.svelte.ts:14` | Packaged-Linux "download" button opens Limusic's page | Own releases URL |
| D5 | **Limusic Lyrics service `lyrics.limusic.app`**, read side: provider #0 for every uncached song (`GET /v1/lyrics/{id}` with title, artist, duration), a second GET by id for music videos, daily recheck of its own lyrics, **weekly recheck of every other cached lyric**, `POST /v1/hints` with title/artist/album/duration | `src-tauri/src/lyrics.rs:1283-1293`, `:1356-1453`, `:506-538`, `:743-749`; default order `:70-71`, forced to the front by `provider_order` `:95-117` | Lyrics that only Limusic holds (community word-timed syncs) disappear; everything else still comes from the other 8 providers. Today it also tells the author's server what every user listens to | **Remove `limusic` from `PROVIDERS`** and the recheck/hint code; or keep it optional, default off, with the root URL as a user setting (the runtime env var `LIMUSIC_LYRICS_URL` already exists at `:1291-1293`). The server code is **not** in this repo, so self-hosting it is not an option without writing one |
| D6 | Limusic Lyrics accounts and contributions: anonymous session, Discord/GitHub linking (`/v1/auth/*`), `/v1/me`, rename, submit, vote, report, review queue, revisions, admin accounts, notes | `src-tauri/src/limusic.rs:115-1198` (~30 call sites); startup in `ui/src/lib/limusic.svelte.ts:60-73`; review page polls every 10 s `ui/src/routes/review/+page.svelte:160`; team page `ui/src/routes/team/+page.svelte:131` | Settings ▸ Contributing, "Sync these lyrics" submit, voting/reporting in the source picker, the review and team pages stop working | **Remove the account/submit/review/team UI, keep the lyric editor as a local tool** (it already exports LRC/TTML and can pin a local lyric); optionally later publish line-synced results to LRCLIB (`POST /api/publish`, needs its proof-of-work challenge; no word timings) — hypothesis, check LRCLIB's docs |
| D7 | Avatar URLs served by the Limusic service | `ui/src/lib/components/LimusicAccountSettings.svelte:98`, `ui/src/routes/team/+page.svelte:113` | Go with D6 | Remove with D6 |
| D8 | **Listen Together default server `wss://sync.limusic.app/ws`** | `src-tauri/src/listentogether/mod.rs:92`; resolved at `:389`; invites omit the host for it `ui/src/lib/invite.ts:8-11` | Rooms on the default server fail; custom-server rooms keep working | **Self-host `crates/sync-server`** (`PORT` env, plain `ws://`, TLS via Caddy / Cloudflare Tunnel / Tailscale Funnel, `crates/sync-server/src/main.rs:1-9`, `:989-991`) and set `DEFAULT_SERVER` to it; or make the server field required with no default |
| D9 | Old default `wss://fedora-1.tail9c4985.ts.net/ws` (the author's Tailscale node) | `src-tauri/src/listentogether/mod.rs:98-105` | Nothing; it is only mapped back to "default" | Keep the mapping (harmless) or delete it once D8 changes |
| D10 | **Device link** rooms on the same server, persistent socket once linked; the companion is "Limusic on your phone", the author's mobile app | `src-tauri/src/devicelink.rs:1-11`, `:30`, `:516-560` | Phone remote / Continue-here stops on the default server; with a self-hosted server it works only if the phone app can be pointed at that server too | Self-host with D8; otherwise hide the Devices tab until there is a Topify companion |
| D11 | **Discord application id `1525891596804161727`** (the author's Discord app: its name renders after "Listening to", its icon is the fallback art) | `src-tauri/src/discord.rs:57`, `:283-286`, `:766` | Rich presence shows "Limusic" and the author's icon, or stops working if the author deletes the app | **Register a "Topify" app** in the Discord developer portal and replace the id (no secret needed) |
| D12 | Discord badge image `raw.githubusercontent.com/SimoHypers/limusic/master/src-tauri/icons/128x128.png` | `src-tauri/src/discord.rs:67-68`, `:697` | Badge disappears if the repo moves; meanwhile it shows Limusic's logo | Own repo raw URL, or an asset uploaded to the Topify Discord app |
| D13 | Discord button "Get Limusic" → `github.com/SimoHypers/limusic` | `src-tauri/src/discord.rs:62`, `:862` | Advertises Limusic | Own repo URL and label, or drop the `app` button option |
| D14 | **Last.fm API credentials** `LIMUSIC_LASTFM_API_KEY` / `LIMUSIC_LASTFM_API_SECRET` (compile-time, from `src-tauri/lastfm.keys` or CI secrets `LASTFM_API_KEY*`) | `src-tauri/build.rs:1-16`, `src-tauri/src/lastfm.rs:43-50`, `:807-821` | Without keys Last.fm says "not configured"; with the author's keys the auth screen and scrobble source say "Limusic" | **Register a Topify Last.fm API app**, rename the env vars, add the secrets to CI |
| D15 | User-Agent strings naming Limusic and `github.com/SimoHypers/limusic` | `src-tauri/src/lyrics.rs:947-948` (used for LRCLIB, Boidu, Unison, LyricsPlus, Netease, QQ and Limusic), `src-tauri/src/listenbrainz.rs:50-51`, `src-tauri/src/commands.rs:3099`, `crates/karaoke/src/download.rs:168`, `:297` | Third-party services attribute Topify's traffic (and any abuse) to Limusic | Topify UA with the Topify repo URL (LRCLIB asks for an identifying UA) |
| D16 | Community Discord invite `discord.gg/jWWydPV3FF` | `ui/src/lib/api.ts:439`, `ui/src/lib/components/Sidebar.svelte:187`, `ui/src/lib/components/SettingsDialog.svelte:1658` | Users land in Limusic's support server | Own invite or remove the button |
| D17 | Ko-fi `ko-fi.com/simohypers`; `.github/FUNDING.yml` (github: SimoHypers, ko_fi: simohypers) | `ui/src/lib/components/SettingsDialog.svelte:1665`, `.github/FUNDING.yml` | Donations go to the original author | Remove or replace |
| D18 | Weblate project `hosted.weblate.org/engage/limusic/` | `ui/src/lib/components/LanguagePicker.svelte:102` | "Help translate" opens Limusic's project | Own Weblate project, or remove the link |
| D19 | Bug reports `github.com/SimoHypers/limusic/issues/new?...` (prefilled with diagnostics) | `ui/src/lib/components/SettingsDialog.svelte:219` | Topify bugs get filed on Limusic's tracker | Own issue tracker URL |
| D20 | Website `limusic.app` (GitHub Pages, deployed by `.github/workflows/website.yml`) | `ui/src/routes/team/+page.svelte:131`; README | Leaderboard link only | Remove with D6 |
| D21 | Build-time: libmpv dev package hosted on the author's release `github.com/SimoHypers/limusic/releases/download/deps/libmpv-2-x86_64-20260610-git-304426c.7z` | `.github/workflows/checks.yml:153`, `.github/workflows/windows-release.yml:60` | Windows CI cannot fetch libmpv if the author deletes the asset | Re-host the same file (verify its hash) in the Topify repo, or fetch from the upstream mpv-winbuild releases |
| D22 | App identifiers that only *name* Limusic (no network): `com.limusic.desktop`, `limusicharness://`, `LIMUSIC_*` env vars, D-Bus inhibit id `limusic` | `src-tauri/tauri.conf.json:5`, `src-tauri/src/inhibit.rs:21`, `src-tauri/src/lib.rs:991` | Nothing network-related; changing the identifier moves the data directory | Rebrand separately; plan a data-dir migration if the identifier changes |

### Not the author's, but still external infrastructure the app relies on

Cipher config registries `raw.githubusercontent.com/ZemerTeam/zemer-cipher` and `.../MetrolistGroup/faraday`
(deciphering on 2025+ players depends on them, `src-tauri/src/cipher/config.rs:32-35`); lyrics providers Boidu,
Unison (Better Lyrics), LyricsPlus (binimum), LRCLIB, Netease, QQ Music, Kugou; karaoke models on
`github.com/TRvlvr/model_repo` and runtimes on `api.nuget.org` / `files.pythonhosted.org`; Last.fm and
ListenBrainz; Spotify's web endpoints for import. These keep working without the author, but the cipher
registries are a single point of failure for WEB_REMIX playback and are worth mirroring or at least caching with
conditional GETs (N15).

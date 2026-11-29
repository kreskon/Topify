# Topify: independence, optimization and bug-fix pass

Date: 2026-11-29. Branch: `feat/limusic-base`. Status: draft for approval.

## Intent

Topify is a desktop YouTube Music client for Kreskon. The user left Pear Desktop (Electron) because of
visual bugs, lag and high memory use, and chose Limusic (Tauri 2 + Rust + Svelte + libmpv, GPL-3.0) as
the base. This pass turns the imported Limusic into Topify: independent of the original author's
infrastructure, measurably lighter and faster, with the known bugs fixed. A full UI redesign comes
later as its own project; until then the UI keeps its current look.

## Goals

1. **Independence**: no runtime traffic to, and no UI pointing at, the original author's services.
2. **Memory**: lower total RAM of the whole process tree (app + WebView2 children), idle and playing,
   and near-zero cost while hidden in the tray.
3. **Smoothness**: no jank on track change, opening the player/queue, scrolling long lists, lyrics.
4. **Network**: fewer, smaller requests per track, per page and at startup.
5. **Bugs**: upstream bugs P0–P2 from `docs/audit/upstream-issues.md` fixed or verified gone.
6. **Icons**: replace `@hugeicons/svelte` with Lucide (`@lucide/svelte`); brand logos (Discord,
   Spotify, Last.fm, GitHub, YouTube) as local SVGs from Simple Icons (CC0), since Lucide has none.

## Non-goals

- The UI redesign (separate brainstorm later). Visual changes here are limited to bug fixes and
  perf-driven ones (e.g. dropping a blur).
- New features. Android/phone companion app.
- Relicensing: the project stays GPL-3.0 with the one-line `NOTICE` (GPL §5a).

## Anti-goals (a failure even if it "works")

- A change without a before/after number when it claims a perf gain.
- Breaking playback, gapless, sign-in or the local library to save memory.
- Silent feature loss: every removed feature is listed in the changelog of this pass.

## Constraints

- Windows 11 first (WebView2), Linux/macOS must keep building in CI.
- Upstream stays mergeable where cheap (`limusic` remote), but our changes win; no effort spent on
  keeping diffs small.
- TDD for logic changes (Rust unit tests, UI `*.check.ts` self-checks); every phase ends green on
  `cargo test --workspace`, `pnpm check`, `pnpm test`, `pnpm build`, `cargo tauri build`.

## Approaches considered

1. **Fix inside Electron (Pear Desktop)** — rejected: memory dominated by the YouTube Music page.
2. **Own native client from scratch under MIT** — rejected by the user in favour of speed.
3. **Limusic as base, GPL-3.0, rebrand + optimize (chosen)** — native audio via libmpv, no web
   player, existing Rust/Svelte code; we optimize what the audits found.

## Measurement

Baseline from `docs/audit/baseline.md` (pristine upstream in the `Topify-baseline` worktree,
anonymous session; a signed-in run with the user's library is added once the user signs in). The
same script measures every phase: cold start to window, total working set / private bytes of the
process tree after 30 s idle, during playback, after 60 s hidden in the tray, CPU over 30 s idle.
Results are appended to `docs/audit/measurements.md` per phase.

## Phases

Each phase is a set of independent tasks; tasks in different areas (Rust core / UI / network) run in
parallel in separate worktrees and merge one at a time after review. Audit IDs refer to
`docs/audit/rust-backend.md` (F*), `ui.md` (U*), `network.md` (N*, D*).

### Phase 0 — Independence and upstream fixes

- Remove the author's lyrics service and everything built on it: provider #0, accounts, submit,
  review, notes, team page, avatars (D5–D7). The other lyrics providers stay.
- Listen Together: no Topify server exists yet, so the feature is switched off (no default
  server, entry points hidden in the UI) and the code kept for a later self-hosted
  `crates/sync-server` (D8). Drop the old Tailscale mapping (D9).
- Device link (D10) pairs only with the author's phone app; there is no Topify phone app, so the
  whole `devicelink` feature (Devices tab, remote view) is removed. *(builder's call)*
- Discord Rich Presence: our own Discord application "Topify" (the user creates it and supplies the
  Application ID) replaces the author's `APP_ID` (D11); badge image and "Get" button from our repo
  (D12–D13). No community Discord server.
- Updater: our own minisign key pair (D1–D2); private key stays with the user, never in the repo.
- CI: the exact libmpv dev package CI already pins (SHA-256 `af708edc…6671`, verified) re-hosted in
  a `deps` pre-release of `kreskon/Topify` (D21). shinchiro keeps only ~30 builds and newer ones
  import `vulkan-1.dll` (#436), so the pinned asset is kept rather than upgraded.
- Last.fm: our own keys via `TOPIFY_LASTFM_*` (D14).
- Bug-report button: our repo's issues (D19). Issues enabled on `kreskon/Topify` (2026-11-29).
- Cherry-pick fixes already in upstream `dev` after rc.3: #788, #779, #789, #797, `f415b87`, `27f2d64`.

### Phase 1 — Memory (Rust core)

- F3: hidden windows stop receiving position/state events; WebView2 `MemoryUsageTargetLevel=Low`
  while hidden/tray; restore on show.
- F1: move signature/n-param deciphering from the hidden cipher webview into QuickJS (`rquickjs`,
  already in the tree via rustypipe; small, freed after use); remove the webview. *(builder's call)*
- F2: V8 is needed only for BotGuard/PoToken. Its ~53 MB platform cannot be freed in-process, so
  BotGuard moves into a child process (`--js-worker` mode of the same exe, IPC over stdio) that
  starts on first play and is killed after an idle timeout. Size L. *(builder's call)*
- F6/F7: throttle `time-pos` at the source; position events at 1 Hz with UI-side extrapolation.
- F9/F10/F16: size the tokio runtime, stop threads for disabled features, defer startup work.
- F4 (karaoke, opt-in, kept by the user): stream the separation instead of 6–8 full f32 copies.
- D4: Japanese romanization kept; the IPADIC dictionary (~45 MB in the binary) becomes an
  on-demand download on the first Japanese lyric, like the karaoke models.
- F8/F11: typed deserialization for hot InnerTube responses, fewer queue copies.
- Dependencies: single reqwest version, rustls only, check IPADIC/clap/extra JS engines.

### Phase 2 — UI performance

- U1/U2/U22: virtualize Library songs, Local music, History, Queue and the sidebar playlists.
- U3: load only the active locale (others on demand). U4: lazy-load dialogs, settings, theater, mini.
- U5: mini player becomes a compact layout of the main window (one webview, no reload, route and
  scroll kept) instead of a second full SPA copy in its own window. *(builder's call)*
- U6: Lucide icons (goal 6), which also removes the double imperative render.
- U7: big server lists out of deep `$state` (raw state + keyed updates).
- U8–U11, U14, U15, U17, U19: passive wheel, no blur over scrolling content, cheap artwork accent,
  enhanced-lyrics effects without per-frame filters, no 24 fps JS loop, no sync layout reads.
- U12/U13: size-bounded page cache with sweeping; downscaled local artwork.
- U21: one z-index/layering scale.

### Phase 3 — Network

- N2: one `/next` per track shared by rating, lyrics and comments; lyrics start in parallel.
- N1/N10: incremental playlist-membership index; persisted browse cache.
- N6/N11: Home without eight full artist pages; one search request per query.
- N3: rustls + HTTP/2 on every client. N4: lyrics providers raced/ordered with longer miss cache.
- N5/N9: negative cache for unplayable tracks; replays from the existing stream cache without a new
  `/player` while its playback-tracking URLs are still valid, so replays still reach YouTube
  history; otherwise fall back to `/player`. No new persistent audio cache. *(builder's call)*
- N7: thumbnails at displayed size × DPR, WebP. N8/N15: player.js cached by name, no 5-min churn.
- N12–N20 as effort allows.

### Phase 4 — Bugs

Upstream P0–P2 list (`upstream-issues.md`), after phases 0–3 since several overlap (#729 covers,
#613 clicks). #549 "Lite mode" is a new opt-in feature, so it is out; its constant-repaint causes
are fixed by default in phase 2 instead. Each bug: failing test or repro first, then the fix.
*(builder's call)*

### Phase 5 — Structure

Split `state.rs` (8.6k lines) and `commands.rs` (3.8k) by domain where the phases above already
touch them; follow the restructure proposals in `rust-backend.md`. No big-bang rewrite.

## Decisions made with the user (2026-11-29)

- GPL-3.0 + one-line `NOTICE`; rebrand to Topify, `com.kreskon.topify`, updater on `kreskon/Topify`.
- Author's lyrics service removed, other lyrics sources kept. Ko-fi/Discord/Weblate links removed.
- Discord Rich Presence on the user's own application (id `1576610171684262032`).
- Issues enabled on `kreskon/Topify` for the bug-report button.
- Karaoke kept (fix its memory). Listen Together off until there is a server.
- Icons: Lucide. UI redesign later, current look kept for now.

## Left to the builder

Exact APIs (check docs via context7: Tauri 2, WebView2, Lucide Svelte), task granularity inside a
phase, test design, measurement script details.

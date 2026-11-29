# Phase 0 — Independence and Upstream Fixes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Topify no longer talks to or points at the original author's infrastructure, and carries the six fixes upstream shipped after 1.5.0-rc.3.

**Architecture:** Mostly removals in the Tauri app (`src-tauri/src`) and the SvelteKit UI (`ui/src`), each task leaving the app building and tests green. Removed features are listed in `docs/CHANGES-TOPIFY.md` (created in Task 2, appended by later tasks).

**Tech Stack:** Rust (Tauri 2, tokio), SvelteKit + Svelte 5, pnpm, libmpv.

**Spec:** `docs/superpowers/specs/2026-11-29-topify-optimization-design.md` (section "Phase 0").

## Global Constraints

- Repo `C:\files\programing\Topify`, branch `feat/limusic-base`; commits in `type: short description` (lowercase), English.
- Windows 11 dev machine: Rust stable-msvc in `%USERPROFILE%\.cargo\bin`, `cargo tauri` installed, libmpv at `C:\dev\libmpv` (linked via `%USERPROFILE%\.cargo\config.toml`). Copy `C:\dev\libmpv\libmpv-2.dll` into `src-tauri\` before running the app (gitignored).
- Gates after every task: `cargo test --workspace` and `cargo clippy --workspace --all-targets` (no new warnings) from repo root; `pnpm check`, `pnpm test`, `pnpm build` in `ui/`.
- License stays GPL-3.0; `NOTICE` and `LICENSE` are never edited.
- Domains that must not appear in code after this phase (except `NOTICE`, `docs/audit/`, `docs/superpowers/`): `limusic.app`, `sync.limusic.app`, `lyrics.limusic.app`, `tail9c4985.ts.net`, `SimoHypers`.
- UI look stays as is; only entry points of removed features disappear.

## Review Focus

1. **Saved settings that name removed things** — a lyrics provider order containing `"topify"`, a saved Listen Together server URL, `topify_token`/`topify_handle`/`topify_anonymous` rows, a saved device-link pairing: the app starts, ignores them, and doesn't crash or show empty UI. Tests in Tasks 2, 3, 4.
2. **Lyrics still found without provider #0** — a song that only "topify" had now falls through to the next providers, and the miss is cached as before. Test in Task 2.
3. **Deep links / routes to removed pages** (`/lyrics-editor`, `/review`, `/team`) — navigating there (old bookmark, stale `goto`) lands on Home, not a blank page. Check in Task 2.
4. **Listen Together off but an invite link is opened** (`topify://` invite or pasted code) — a clear "not available" toast, no socket opened. Test in Task 4.
5. **Cherry-picks against the rebrand** — upstream strings say Limusic; after each pick no `Limusic`/`limusic` identifiers slip back in. Check in Task 1.

---

### Task 1: Cherry-pick the six upstream fixes

**Files:** whatever each commit touches (all in `src-tauri/`, `crates/player/`, `ui/src/`).

**Interfaces:** none new.

- [ ] **Step 1:** `git fetch limusic dev`, then cherry-pick in this order with `-x`:
  `0905ee4e` (autostart, #789), `4c0ad697` (replay keeps artist, #779), `090774e9` (Windows sleep stutter, #788), `c37bea2d` (album re-release, #797), `f415b876` (crossfade stall), `27f2d644` (paused-track unload).
- [ ] **Step 2:** On a conflict, keep upstream's logic, then run `perl scripts/rebrand.pl <conflicted files>` from the repo root (the script that made the rebrand commit `022fc817`; it protects the author's domains and maps Limusic→Topify, `SimoHypers/limusic`→`kreskon/Topify`, `com.limusic.desktop`→`com.kreskon.topify`) and re-check the hunk by eye.
- [ ] **Step 3:** After the last pick: `git grep -nI "Limusic\|limusic\|LIMUSIC" -- src-tauri crates ui/src` → only the protected domains listed in Global Constraints (which later tasks remove) may match.
- [ ] **Step 4:** Run the gates. The picks bring their own tests (e.g. in `crates/player`); they must pass.
- [ ] **Step 5:** Commits are the cherry-picks themselves (`-x` keeps the upstream reference); a fix-up commit `chore: rebrand cherry-picked upstream fixes` only if Step 2 changed anything.

### Task 2: Remove the author's lyrics service and the contribution features built on it

Removes provider `"topify"` (`lyrics.limusic.app`), accounts, submit/vote/report, review queue, admin, notes, the lyric editor, the review and team pages. The other eight providers (`boidu`, `unison`, `lyricsplus`, `lrclib`, `youtube`, `netease`, `qq`, `kugou`) stay.

**Files:**
- Delete: `src-tauri/src/topify.rs`; `ui/src/lib/topify.ts`, `ui/src/lib/topify.svelte.ts`, `ui/src/lib/topify.check.ts`, `ui/src/lib/components/TopifyAccountSettings.svelte`, `TopifyNotes.svelte`, `TopifyNotice.svelte`, `ui/src/lib/lyricsedit.ts`, `ui/src/lib/review.ts`, `ui/src/lib/review.check.ts`, `ui/src/routes/lyrics-editor/`, `ui/src/routes/review/`, `ui/src/routes/team/`.
- Modify: `src-tauri/src/lib.rs` (`mod topify;`, the 23 `commands::topify_*` handlers), `src-tauri/src/commands.rs:2836-3032` (topify commands; editor commands that only serve the editor), `src-tauri/src/lyrics.rs` (provider list `:71`, label `:76`, ordering `:108`, `:493-599`, `:658`, `:745`, `:805`, `:870`, `:1279-1409` service client and `topify_root`, `editor_start`/`editor_source` at `:270-310`, test at `:2880-2890`), `ui/src/lib/api.ts` (topify and editor wrappers), `ui/src/lib/components/LyricsSourcePicker.svelte`, `LyricsFileButton.svelte`, `SettingsDialog.svelte` (account section/tab), `ui/src/lib/settings-search.ts`, `ui/src/routes/+layout.svelte`.
- Create: `docs/CHANGES-TOPIFY.md` — heading `# Removed and changed features (vs. Limusic 1.5.0-rc.3)`, one bullet per removed feature.
- Delete: `website/public/googled4b184f0734de63f.html` (the author's Google Search Console token); remove the lyrics leaderboard page from `website/` (`website/lyrics/` and its links) since it reads the author's service.
- Keep: `TopifyLoader.svelte` (the app's generic loading animation), `CommunityCard.svelte` (YouTube "From the community" playlists, unrelated).

**Interfaces:**
- Produces: `lyrics::PROVIDERS` without `"topify"`; `fn normalize_order(saved: &[(String, bool)]) -> Vec<(&'static str, bool)>` (or the existing equivalent, if one exists — reuse it) drops unknown ids.

- [ ] **Step 1: Failing tests in `src-tauri/src/lyrics.rs` tests module**

```rust
#[test]
fn provider_list_has_no_author_service() {
    assert!(!PROVIDERS.contains(&"topify"));
    assert_eq!(PROVIDERS.len(), 8);
}

#[test]
fn saved_order_with_removed_provider_is_ignored() {
    // A provider order saved by an older build still names "topify".
    let order = normalize_order(&[("topify".into(), true), ("lrclib".into(), true)]);
    assert!(order.iter().all(|(id, _)| *id != "topify"));
    assert!(order.iter().any(|(id, on)| *id == "lrclib" && *on));
}
```

- [ ] **Step 2:** `cargo test -p topify-app lyrics::` → both FAIL.
- [ ] **Step 3:** Remove the Rust side (files above). Settings rows `topify_token`, `topify_handle`, `topify_anonymous` are no longer read; add a one-time cleanup that deletes them in the same place other stale settings are dropped (search `db.rs` for an existing migration/cleanup list and add the three keys there).
- [ ] **Step 4:** `cargo test --workspace` → PASS (including the two new tests; delete tests that only exercised the removed service, e.g. `topify::tests::*`, the editor test at `lyrics.rs:2880`).
- [ ] **Step 5:** Remove the UI side. A SvelteKit route that no longer exists must fall back to Home: check `ui/src/routes/+layout.svelte`/`+error.svelte` handling of unknown paths and make `goto('/lyrics-editor')`, `/review`, `/team` land on `/` (add a redirect in the error handler if there isn't one).
- [ ] **Step 6:** `pnpm check` → 0 errors; `pnpm test` → all self-checks pass (minus the deleted `topify.check.ts`, `review.check.ts`); `pnpm build` → done.
- [ ] **Step 7:** `git grep -nI "lyrics\.limusic\|limusic\.app/lyrics\|googled4b" -- . ':!docs' ':!NOTICE'` → no matches.
- [ ] **Step 8:** Write `docs/CHANGES-TOPIFY.md` bullets: lyrics provider "Topify Lyrics"; lyric editor and submitting lyrics; votes, reports, review queue, moderation; account linking (Discord/GitHub) for lyrics; notes; team/leaderboard pages.
- [ ] **Step 9: Commit** — `git commit -m "feat!: remove the original author's lyrics service and contribution features"`.

### Task 3: Remove device link (phone remote / "Continue here")

The companion is the author's phone app; Topify has none.

**Files:**
- Delete: `src-tauri/src/devicelink.rs`; `ui/src/lib/components/DevicesSettings.svelte`, `DevicePicker.svelte`, `ui/src/lib/link.svelte.ts`.
- Modify: `src-tauri/src/lib.rs` (`mod devicelink;`, `LinkSession::new` at `:1135`, handlers), `src-tauri/src/state.rs` (`:22` imports, field at `:77`, block at `:5793`+, `:6101` queue-for-linked-devices, `:8454` test helper), `src-tauri/src/commands.rs:2590`+ (device-link commands), `ui/src/lib/api.ts:1760`+, `ui/src/lib/components/SettingsDialog.svelte` (`:49`, `:932`, the Devices tab entry), `ui/src/lib/player.svelte.ts:1971`, `ui/src/lib/invite.ts` (keep the Listen Together half; drop device-only parsing).
- Modify: `docs/CHANGES-TOPIFY.md` (append "Device link: phone as remote, Continue here, Devices tab").

**Interfaces:**
- Consumes: nothing from Task 2.
- Produces: `AppState` without the link session; `invite.ts` exports only what `ListenTogether.svelte` imports.

- [ ] **Step 1: Failing test** in `src-tauri/src/db.rs` (or wherever settings cleanup lives, same place as Task 2 Step 3):

```rust
#[test]
fn stale_device_link_settings_are_dropped() {
    let db = Db::open_in_memory().unwrap();          // use the existing test constructor
    db.set_setting("link_pairing", "{}").unwrap();   // use the real key names devicelink.rs stores
    run_settings_cleanup(&db);                       // the cleanup Task 2 extended
    assert!(db.get_setting("link_pairing").unwrap().is_none());
}
```

Replace the key/constructor names with the real ones from `devicelink.rs`/`db.rs` before running.
- [ ] **Step 2:** `cargo test -p topify-app stale_device_link` → FAIL.
- [ ] **Step 3:** Remove the Rust side; add the device-link setting keys to the cleanup list.
- [ ] **Step 4:** `cargo test --workspace` → PASS.
- [ ] **Step 5:** Remove the UI side; `pnpm check`, `pnpm test`, `pnpm build` → green.
- [ ] **Step 6:** `git grep -nI "devicelink\|tail9c4985" -- src-tauri ui/src` → no matches.
- [ ] **Step 7: Commit** — `git commit -m "feat!: remove device link"`.

### Task 4: Switch Listen Together off until Topify has a server

Keep the feature code; no default server, no entry points.

**Files:**
- Modify: `src-tauri/src/listentogether/mod.rs` — `DEFAULT_SERVER` becomes `""` (`:92`); delete `OLD_DEFAULT_SERVER` and its mapping (`:97-105`) and its test (`:989`); with an empty server, `start`/`join` return an error `"listen together is not available"` before opening a socket (around `:389`).
- Modify: `ui/src/lib/components/Titlebar.svelte:205-220` (Listen Together button), `ui/src/routes/+layout.svelte:45,356` (don't mount `ListenTogether` while `FEATURES.listenTogether` is false), `ui/src/lib/components/Sidebar.svelte` (nav entry, if any), invite-link handling (where `topify://` / pasted codes are routed — show toast `t('toasts.listen_together_unavailable')`).
- Create: `ui/src/lib/features.ts` — `export const FEATURES = { listenTogether: false } as const;`
- Modify: `ui/src/lib/locales/en.json` — add `"toasts.listen_together_unavailable": "Listen Together isn't available yet"` (only `en.json`; others fall back).
- Modify: `docs/CHANGES-TOPIFY.md` (append "Listen Together: off until a Topify server exists").

**Interfaces:**
- Produces: `FEATURES.listenTogether` for the UI; Rust `listentogether::is_available() -> bool` (false when the configured server is empty).

- [ ] **Step 1: Failing tests** in `listentogether/mod.rs` tests:

```rust
#[test]
fn no_default_server() {
    assert_eq!(DEFAULT_SERVER, "");
    assert!(!is_available_with(""));
}

#[test]
fn a_saved_server_url_still_counts() {
    assert!(is_available_with("wss://example.invalid/ws"));
}
```

(`is_available_with(saved: &str) -> bool` is the pure helper behind `is_available()`.)
- [ ] **Step 2:** `cargo test -p topify-app listentogether` → FAIL.
- [ ] **Step 3:** Implement; join/start with no server returns the error before any network I/O.
- [ ] **Step 4:** `cargo test --workspace` → PASS.
- [ ] **Step 5:** UI changes; add a self-check `ui/src/lib/features.check.ts` asserting `FEATURES.listenTogether === false` and that the invite handler returns the "unavailable" result without calling the join API (follow the pattern of an existing `*.check.ts`, register it where `run-checks.mjs` finds checks).
- [ ] **Step 6:** `pnpm check`, `pnpm test`, `pnpm build` → green; `git grep -nI "sync\.limusic" -- src-tauri ui/src` → no matches.
- [ ] **Step 7: Commit** — `git commit -m "feat: switch listen together off until topify has a server"`.

### Task 5: Topify's own updater signing key

**Files:**
- Modify: `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`, line ~74).
- Create (outside the repo): `%USERPROFILE%\.tauri\topify.key`, `%USERPROFILE%\.tauri\topify.key.pub`, `%USERPROFILE%\.tauri\topify.key.password.txt`.
- Modify: `docs/BUILD-PLATFORMS.md` — a short "Release signing" section: the two GitHub secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, where the key lives locally, never commit it.

**Interfaces:** none.

- [ ] **Step 1:** Generate a random 32-char password into `topify.key.password.txt`, then `cargo tauri signer generate -w "%USERPROFILE%\.tauri\topify.key" -p "<password>" --ci`.
- [ ] **Step 2:** Put the contents of `topify.key.pub` into `pubkey` in `tauri.conf.json`.
- [ ] **Step 3: Verify:** `git grep -n "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDk0MENDMzA1" -- src-tauri` → no match (the author's key id prefix is gone); `git status --short` shows no key files; `cargo tauri build --no-bundle` still succeeds.
- [ ] **Step 4: Commit** — `git commit -m "chore: sign updates with the topify key"`.

### Task 6: Phase gate

- [ ] **Step 1:** Full gates: `cargo test --workspace`, `cargo clippy --workspace --all-targets`, `pnpm check`, `pnpm test`, `pnpm build`, `cargo tauri build` (copy `libmpv-2.dll` into `src-tauri\` first).
- [ ] **Step 2:** Independence check: `git grep -nIE "limusic\.app|tail9c4985|SimoHypers|ko-fi|discord\.gg|weblate\.org" -- . ':!docs/audit' ':!docs/superpowers' ':!NOTICE' ':!scripts/rebrand.pl'` → no matches. Then `git grep -nI "limusic" -- src-tauri crates ui/src` → no matches.
- [ ] **Step 3:** Smoke run: start `target\release\topify-app.exe`, wait for the window, play one song from Home (search "lofi" if Home is empty anonymously), open lyrics, open Settings; then close. No crash, lyrics panel shows a provider other than "Topify".
- [ ] **Step 4:** Run the memory script from `docs/audit/baseline.md` once against the new build and append the numbers to `docs/audit/measurements.md` under `## After phase 0`.
- [ ] **Step 5: Commit** — `git commit -m "docs: phase 0 measurements"`.

# Recap Port Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Topify desktop gets upstream Limusic's Recap (year-in-review story) with Topify's name, mark and icons.

**Architecture:** Cherry-pick upstream's four Recap commits with `-x`, adapting each pick in place (Lucide icons, no device link, rebrand) so every commit builds and the sync counts it as taken. Topify-only changes (share card brand, Russian strings) are separate commits guarded by one new self-check.

**Tech Stack:** Tauri 2 + Rust (`src-tauri`), Svelte 5 + TypeScript (`ui/`, pnpm), `@lucide/svelte`, node self-checks (`ui/src/lib/run-checks.mjs`).

**Spec:** `docs/superpowers/specs/2026-12-03-recap-port-design.md`

## Global Constraints

- Branch `feat/recap` off `dev` (a8f65b40 + the spec commit). Nothing is pushed by this plan.
- Every pick: `git cherry-pick -x <sha>`, then `perl scripts/rebrand.pl <files it touched>`, then amend as `PORT_AUTHOR` = `webwispxyz <287988161+webwispxyz@users.noreply.github.com>` with the line `Original author: SimoHypers (Limusic)` after the `(cherry picked from commit <40 hex>)` line, and `Upstream issue: limusic 815` where upstream wrote `#815`/`Closes #815`.
- Icons: HugeIcons name → Lucide by `ui/src/lib/icons/mapping.ts` (`ICON_MAP`); `<HugeiconsIcon icon={X} …/>` becomes `<Lucide …/>` named in markup, or `<Icon icon={…} …/>` (`$lib/icons/Icon.svelte`, type `AppIcon`) where the icon is data.
- Device link is a removed area: wherever upstream reads `link.remote` (from `$lib/link.svelte`), drop that operand and the import; keep `inRoom()` from `$lib/lt.svelte`.
- `LimusicLoader` → `TopifyLoader` (`ui/src/lib/components/TopifyLoader.svelte`).
- No `limusic` (any case) may remain in `ui/src/lib/components/Recap*.svelte`, `ui/src/lib/recap*.ts`, or the `recap` group of `en.json`/`ru.json`.
- Share card: wordmark `Topify` in Syne (`'Syne Variable'`, `@fontsource-variable/syne`), mark = `SILHOUETTE` from `LogoMark.svelte` (viewBox 270), footer `kreskon.github.io/Topify`, file `topify-recap-<year>.png`.
- Test runs that play audio: isolated build `-c '{"identifier":"com.kreskon.topify.shots","productName":"topify-shots"}'`, `set_setting volume 0` **and** `set_volume 0` before any `play`; CDP target `tauri.localhost`; delete `%APPDATA%`/`%LOCALAPPDATA%\com.kreskon.topify.shots` afterwards.

## Review Focus

- A Listen Together room joined while Recap is open: soundtrack must stop and stay off (upstream guard `inRoom()`; device-link half removed) — checked by reading `canPlay`/`sound` after Task 1/2 and live in Task 5 is impossible without a server, so the reviewer reads it.
- A profile whose first play is this year (partial year): intro says "Counted from your first play Topify kept" with the date, not "Limusic" — pinned by the Task 3 check over `en.json`/`ru.json`.
- An empty year (no plays): Recap shows the empty state with Topify's name, Home card does not appear — live in Task 5 on a fresh profile before seeding.
- Russian strings keep every `{placeholder}` of the English one (a missing `{year}`/`{count}` prints raw) — pinned by the Task 4 check.
- Share card PNG saved through the native dialog is named `topify-recap-<year>.png` and shows no upstream mark — Task 3 check (source) + Task 5 (open the saved file).

---

### Task 1: Port the Recap feature (6d6590ef)

**Files:**
- Create (from the pick): `src-tauri/src/preview.rs`, `ui/src/lib/components/Recap.svelte`, `RecapConfetti.svelte`, `RecapOdometer.svelte`, `ui/src/lib/recap.ts`, `ui/src/lib/recap.check.ts`, `ui/src/lib/recapcard.ts`
- Modify (from the pick, conflicts resolved): `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/db.rs`, `src-tauri/src/stats.rs`, `src-tauri/src/state.rs`, `src-tauri/src/http.rs`, `crates/player/src/lib.rs`, `ui/src/lib/api.ts`, `ui/src/lib/components/NewPlaylistDialog.svelte`, `ui/src/lib/locales/en.json`, `ui/src/routes/stats/+page.svelte`
- Modify: `ui/src/lib/icons/mapping.ts` (only if an icon of this pick is missing from `ICON_MAP`)

**Interfaces:**
- Produces: `api.listeningStats(since, until?, top?)`, Tauri commands from upstream (`preview_play`, `preview_stop`, …) registered in `lib.rs`; `Recap.svelte` props as upstream.

- [ ] **Step 1:** `git cherry-pick -x 6d6590ef`. Resolve `commands.rs` by keeping HEAD's side of the lyric-editor hunk (Topify has no editor) and every Recap addition; resolve `stats/+page.svelte` imports to Lucide names (`ICON_MAP`) plus `Icon`/`AppIcon` as HEAD uses.
- [ ] **Step 2: Red.** Run `cd ui && pnpm test`. Expected: FAIL in `icons/icons.check.ts` on the `@hugeicons` imports in `Recap.svelte`.
- [ ] **Step 3:** Convert every HugeIcons use in the pick's files to Lucide; replace `LimusicLoader`; drop `link.remote` and the `$lib/link.svelte` import (`canPlay = !inRoom()`); run `perl scripts/rebrand.pl` over all files the pick touched.
- [ ] **Step 4: Green.** `cd ui && pnpm test` → all self-checks pass (incl. `recap.check.ts`); `pnpm check` → 0 errors; `cargo test -p topify-app` (with `C:\dev\libmpv` on PATH) → pass.
- [ ] **Step 5:** `git add -A && git commit --amend` with the author/trailer rules of Global Constraints.

### Task 2: Port Recap's follow-ups (95bad0c9, 880f95c9, 980952ca)

**Files:**
- Create (from 880f95c9): `ui/src/lib/components/RecapPopup.svelte`
- Modify (from the picks): `Recap.svelte`, `recap.ts`, `recap.check.ts`, `stats.ts`, `routes/+page.svelte`, `routes/stats/+page.svelte`, `commands.rs`, `db.rs`, `stats.rs`, `preview.rs`, `lib.rs`, `api.ts`, `en.json`
- Modify: `ui/src/lib/icons/mapping.ts` — add `Calendar03Icon: 'Calendar'` if a pick brings it back

**Interfaces:**
- Consumes: Task 1's Recap. Produces: `recap_song_days` command, `RecapPopup` on Home.

- [ ] **Step 1:** For each sha in order: `git cherry-pick -x <sha>`; resolve (95bad0c9's `link.remote` lines → `inRoom()` only); same icon/loader/rebrand adaptation as Task 1 Step 3.
- [ ] **Step 2:** After each pick: `cd ui && pnpm test && pnpm check`; after the last, also `cargo test -p topify-app`. Expected: all pass.
- [ ] **Step 3:** Amend each pick per Global Constraints (one commit per upstream sha).

### Task 3: Topify on the share card, and a Recap brand check

**Files:**
- Create: `ui/src/lib/recap-topify.check.ts`
- Modify: `ui/src/lib/recapcard.ts`, `ui/src/lib/components/Recap.svelte` (file name)

- [ ] **Step 1: Write the failing check** `recap-topify.check.ts` (`@ts-nocheck`, node:fs like `icons/icons.check.ts`):
  - no `/limusic/i` in `components/Recap*.svelte`, `recap*.ts`, and `JSON.stringify(en.recap)`;
  - `recapcard.ts` contains `'kreskon.github.io/Topify'` and `SILHOUETTE`, and not `RIND`/`NOTE`;
  - `Recap.svelte` contains `topify-recap-`.
- [ ] **Step 2:** `node --experimental-strip-types ui/src/lib/recap-topify.check.ts` → FAIL (footer still `limusic.app`).
- [ ] **Step 3:** In `recapcard.ts`: `logo()` draws `new Path2D(SILHOUETTE)` scaled by `size / 270` in the given colour; wordmark `Topify` with `font(800, 54, "'Syne Variable'")`, awaited through the existing `document.fonts.load` list; footer `kreskon.github.io/Topify`. In `Recap.svelte`: `topify-recap-${year}.png`.
- [ ] **Step 4:** check → `ok`; `pnpm test`, `pnpm check` pass.
- [ ] **Step 5:** `git commit -m "feat(recap): Topify's mark and name on the share card"`.

### Task 4: Russian strings for Recap

**Files:**
- Modify: `ui/src/lib/locales/ru.json`, `ui/src/lib/recap-topify.check.ts`

- [ ] **Step 1: Extend the check:** every key under `en.recap` (and `home`/`stats` keys the picks added) exists in `ru.recap` with a non-empty value and the same set of `{name}` placeholders.
- [ ] **Step 2:** Run it → FAIL (ru has no `recap`).
- [ ] **Step 3:** Add the Russian group, same key order as `en.json`; tone as the rest of `ru.json`; plural forms the way existing ru keys write them.
- [ ] **Step 4:** check → `ok`; `pnpm test`, `pnpm check` pass.
- [ ] **Step 5:** `git commit -m "feat(l10n): Russian strings for Recap"`.

### Task 5: Live run, review

- [ ] **Step 1:** `pnpm build` + `cargo tauri build --no-bundle` with the shots identifier; launch with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333`; mute (both calls).
- [ ] **Step 2:** Fresh profile: open Recap from the stats page → empty state; Home shows no Recap card.
- [ ] **Step 3:** Seed the shots DB (`listens`, `listen_songs`) with ~60 real songs (song JSON from `search`) spread over 2026-01-01..today, a clear top song played on ≥ 20 days; restart.
- [ ] **Step 4:** Home card appears once; stats banner; walk every slide (screenshot each, Russian UI); save the share card and look at the PNG; "save top 50 as playlist" stays local to the shots profile.
- [ ] **Step 5:** Fresh-eyes review of `dev..feat/recap` (Opus or better), fix findings, rerun checks; delete the shots profile.

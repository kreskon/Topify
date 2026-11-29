# Lucide Icons Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace `@hugeicons/svelte` + `@hugeicons/core-free-icons` with Lucide (`@lucide/svelte`) everywhere in the app UI, with brand logos as local SVG components.

**Architecture:** One mapping table (hugeicons name → Lucide component) drives a codemod over the 86 UI files (433 `<HugeiconsIcon>` usages, 167 distinct icons). Static icons become direct Lucide components; icons passed around as data go through a tiny `Icon.svelte` wrapper typed with `AppIcon`. Brand logos (Spotify, YouTube, Discord, Last.fm) come from Simple Icons (CC0) as Svelte components with Lucide-compatible props.

**Tech Stack:** SvelteKit + Svelte 5, TypeScript, pnpm, `@lucide/svelte` (Svelte 5 package; `LucideIcon`, `LucideProps` types; per-icon path `@lucide/svelte/icons/<kebab-name>`).

**Spec:** `docs/superpowers/specs/2026-11-29-topify-optimization-design.md` — Goal 6 ("Icons") and U6.

## Global Constraints

- Work in `C:\files\programing\Topify`, branch `feat/lucide-icons`; commits `type: short description`, lowercase, English.
- Only `ui/` changes. `website/` keeps its icons (it gets redesigned separately).
- Gates after every task, in `ui/`: `pnpm check` (0 errors), `pnpm test` (all self-checks pass), `pnpm build`.
- Lucide defaults are accepted (size 24, stroke 2). Explicit `size`, `strokeWidth`, `class`, `color` on existing usages are kept as they are.
- No visual redesign in this plan: same icon in the same place, same size; only the icon set changes.
- Brand SVGs: Simple Icons (CC0 1.0), source + version noted in a comment in each file.

## Review Focus

1. **Icons stored in data** (nav arrays, settings tabs, menus typed `IconSvgElement`): they still render after the switch — covered by `pnpm check` types plus a self-check in Task 1 that every mapping target exists.
2. **Hugeicons-only props** (`altIcon`, `showAlt`, `primaryColor`, `secondaryColor`, `disableSecondaryOpacity`): any usage gets an explicit equivalent (conditional icon / color), never silently dropped — Task 2 Step 2 lists them.
3. **Toggle icons that swap on state** (play/pause, like/unlike, mute, repeat-one, pin/unpin) keep swapping — Task 2 Step 5 grep.
4. **Filled/active states via CSS** (`fill-current`, `[&_path]:fill-…`) target `<path>` inside Lucide's SVG the same way — Task 2 Step 5 grep for `fill-` near icons.
5. **Brand icons used where a `LucideIcon` is expected** (e.g. Settings tabs) type-check and render — Task 1 test.

---

### Task 1: Foundation — Lucide, brand icons, wrapper, mapping

**Files:**
- Modify: `ui/package.json`, `ui/pnpm-lock.yaml` (add `@lucide/svelte`, latest stable).
- Create: `ui/src/lib/icons/index.ts`, `ui/src/lib/icons/Icon.svelte`, `ui/src/lib/icons/brands/Spotify.svelte`, `Youtube.svelte`, `Discord.svelte`, `LastFm.svelte`, `ui/src/lib/icons/mapping.ts`, `ui/src/lib/icons/icons.check.ts`.

**Interfaces:**
- Produces: `export type AppIcon = Component<LucideProps>` and re-exports `Spotify, Youtube, Discord, LastFm` from `$lib/icons`; `Icon.svelte` with props `{ icon: AppIcon } & LucideProps` rendering `<icon {...rest} />`; `export const ICON_MAP: Record<string, string>` in `mapping.ts` — every hugeicons import name used in `ui/src` → a Lucide export name, or `'brand:Spotify'` / `'brand:Youtube'` / `'brand:Discord'` / `'brand:LastFm'`.

- [ ] **Step 1: Failing self-check `ui/src/lib/icons/icons.check.ts`** (follow the pattern of an existing `*.check.ts` so `run-checks.mjs` picks it up):
  - `every hugeicons name imported anywhere in ui/src has an ICON_MAP entry` (scan files for `from '@hugeicons/core-free-icons'` imports);
  - `every non-brand ICON_MAP target is an export of @lucide/svelte`;
  - `every brand target resolves to a component exported from $lib/icons`.
- [ ] **Step 2:** `pnpm test` → the new check FAILS (no map yet).
- [ ] **Step 3:** Add `@lucide/svelte`; write `index.ts`, `Icon.svelte`, the four brand components (props `size = 24`, `class`, `color = 'currentColor'`; `strokeWidth` accepted and ignored; `role="img"` + `aria-hidden="true"` like Lucide), and `ICON_MAP` for all 167 names. Choose each Lucide icon by meaning **in context** — open the usages of names whose meaning isn't obvious (e.g. `DashboardSquare02Icon`, `PreferenceVerticalIcon`, `Vynil02Icon`, `CursorMagicSelection04Icon`). Replace the custom `ui/src/lib/components/DiscordIcon.svelte` usages' target with `brand:Discord` (the component itself is removed in Task 2).
- [ ] **Step 4:** `pnpm test` → PASS; `pnpm check` → 0 errors; `pnpm build` → ok.
- [ ] **Step 5: Commit** — `feat: add lucide, brand icons and icon mapping`.

### Task 2: Migrate every icon usage

**Files:** the 86 files under `ui/src` that import `@hugeicons/*` (list with `git grep -l "@hugeicons" -- ui/src`); delete `ui/src/lib/components/DiscordIcon.svelte`.

**Interfaces:**
- Consumes: `ICON_MAP`, `AppIcon`, `Icon.svelte`, brand components from Task 1.

- [ ] **Step 1:** Write a one-off codemod in the session scratchpad (not committed) that, per file: rewrites `import { A, B as C } from '@hugeicons/core-free-icons'` into Lucide named imports from `@lucide/svelte` via `ICON_MAP` (keeping local aliases; brand targets import from `$lib/icons`); removes `import { HugeiconsIcon … } from '@hugeicons/svelte'`; turns `<HugeiconsIcon icon={Name} …rest />` (Name = a static import) into `<Name …rest />`; turns `<HugeiconsIcon icon={expr} …rest />` (data-driven) into `<Icon icon={expr} …rest />` importing `Icon` from `$lib/icons/Icon.svelte`; replaces the type `IconSvgElement` with `AppIcon`.
- [ ] **Step 2:** Before running it, list every usage of `altIcon`, `showAlt`, `primaryColor`, `secondaryColor`, `disableSecondaryOpacity` and convert each by hand to an explicit equivalent (conditional icon, `color`/class).
- [ ] **Step 3:** Run the codemod; replace `DiscordIcon.svelte` usages with `Discord` from `$lib/icons`; delete `DiscordIcon.svelte`.
- [ ] **Step 4:** `git grep -n "@hugeicons\|HugeiconsIcon\|IconSvgElement" -- ui/src` → no matches.
- [ ] **Step 5:** Review Focus checks: `git grep -nE "Pause|Play|Favourite|Heart|Volume|Repeat|Pin" -- ui/src` around former toggles still switch icons on state; `git grep -nE "fill-|\[&_path\]" -- ui/src` near icons still target Lucide's SVG.
- [ ] **Step 6:** `pnpm check` → 0 errors; `pnpm test` → all pass; `pnpm build` → ok.
- [ ] **Step 7: Commit** — `feat: switch the ui to lucide icons`.

### Task 3: Remove hugeicons and measure

**Files:** `ui/package.json`, `ui/pnpm-lock.yaml`, `ui/src/lib/icons/icons.check.ts`, `docs/audit/measurements.md`.

- [ ] **Step 1: Failing self-check** added to `icons.check.ts`: `no file in ui/src imports @hugeicons and package.json has no @hugeicons dependency`.
- [ ] **Step 2:** `pnpm test` → FAIL (deps still listed).
- [ ] **Step 3:** `pnpm remove @hugeicons/svelte @hugeicons/core-free-icons` in `ui/`.
- [ ] **Step 4:** `pnpm test` → PASS; `pnpm check` → 0 errors; `pnpm build` → ok.
- [ ] **Step 5:** Record `ui/build` total size and the largest JS chunks before (build of the base commit) and after in `docs/audit/measurements.md` under `## Lucide icons`.
- [ ] **Step 6: Commit** — `chore: drop hugeicons`.

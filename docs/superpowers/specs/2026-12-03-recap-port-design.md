# Recap port (desktop) — design

Date: 2026-12-03. Size: small change (a port of finished upstream work). Approved in chat ("берём").

## Intent

Upstream Limusic shipped **Recap**, a full-window "your year in music" story (Wrapped-style),
opened from the stats page in December and January and offered once on Home. It is December, so
this is the season it exists for. Topify takes it as upstream built it, so later upstream fixes to
it arrive through the sync on their own.

## Goals

- Recap in Topify desktop with all four upstream commits: `6d6590ef` (feature), `95bad0c9`
  (review fixes), `880f95c9` (Home card, song-of-the-year day grid, cover fallbacks), `980952ca`
  (grid shades).
- Topify's name and mark everywhere Recap shows a brand, the share card included.
- Russian strings for every Recap key (the user's language; upstream has none yet).

## Non-goals

- Android: upstream removed Wrapped and local stats there (`de3e7459`); nothing to port.
- Restyling the slides. Recap's poster palette (lime, cream, red, ink) is its own look, not the
  app theme; switching its accent to Topify pink is a possible follow-up, not this change.
- Other languages beyond Russian: they fall back to English until upstream's Weblate catalogs
  carry them, and `scripts/l10n-sync.mjs` merges those once the keys exist in `en.json`.

## Anti-goals

- A Recap that plays its soundtrack while Listen Together is in a room (upstream guards this; keep
  the guard).
- Any `Limusic`, `limusic.app` or upstream mark left on screen or on the saved PNG.

## Constraints and adaptations (what differs from upstream)

| Upstream | Topify |
|---|---|
| `@hugeicons/*` icons | Lucide (`@lucide/svelte`), as the rest of the app |
| `$lib/link.svelte` (device link) guard `!link.remote` | removed area: the guard is `!inRoom()` alone |
| `LimusicLoader` | `TopifyLoader` |
| "Limusic Recap", "in Limusic" strings | "Topify", via `scripts/rebrand.pl` over every touched file |
| share card: upstream mark (`RIND`/`NOTE` paths), wordmark "Limusic" in the display font, footer `limusic.app` | Topify mark (LogoMark geometry), wordmark "Topify" in Syne (`@fontsource-variable/syne`, loaded before drawing), footer `kreskon.github.io/Topify` |
| saved file `limusic-recap-<year>.png` | `topify-recap-<year>.png` |
| conflict in `commands.rs` next to the removed lyric editor commands | keep Topify's side, add only Recap's commands |
| conflict in `stats/+page.svelte` imports | Lucide imports plus whatever the banner needs |

The sync bookkeeping: each pick keeps its `(cherry picked from commit …)` trailer and an
`Original author: SimoHypers (Limusic)` line, authored as `PORT_AUTHOR`, so the sync counts them
as taken.

## Approaches

1. **Cherry-pick the four commits and adapt (chosen).** Keeps upstream's history markers, so the
   sync knows Recap is here and picks its future fixes; conflicts are two small hunks.
2. Re-implement Recap in Topify's own style. Rejected: weeks of work for a seasonal feature, and
   every upstream fix would conflict forever.
3. Skip it. Rejected by the user.

## Verification

- `pnpm check`, `pnpm test` (incl. upstream's `recap.check.ts`), `cargo test`, `pnpm build`.
- Independent review of the branch.
- Live run of an isolated test build (`com.kreskon.topify.shots`, muted, `volume` setting 0) with
  a seeded year of listens: every slide, the Home card, the stats banner, and the saved share card
  PNG, screenshots to the user.

## Left to the builder

Exact Lucide icon for each hugeicon; the Russian wording; how the play history is seeded for the
live run (test profile only).

# Contributing

Thanks for wanting to help. This is a small project, so this is short.

## Before you start

- **Bugs go to Issues, ideas to
  [Ideas](https://github.com/kreskon/Topify/discussions/categories/ideas)**, where
  people can upvote them. Phone app bugs belong in the
  [Android repo](https://github.com/kreskon/Topify-Android/issues).
- **Downloads are out of scope.** The desktop app won't get offline downloads, and a
  PR adding them will be closed.
- **Planning a big feature? Ask first.** A new page, a new integration, or anything
  that changes playback or extraction counts as big. Bug fixes don't need this, send
  them straight in.
- **The app is `native/`**, a [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui)
  window over the engine in `crates/`. [native/README.md](native/README.md) says how to
  build it and how a screen is made. The old Tauri app (`ui/`, `src-tauri/`) is gone.
- **Topify follows [Limusic](https://github.com/SimoHypers/limusic).** Its fixes arrive
  here by themselves, so a bug both apps have is best fixed there.

## What is planned

The labels are the plan, and they are kept up to date:

- [`accepted`](https://github.com/kreskon/Topify/issues?q=is%3Aopen+label%3Aaccepted):
  agreed on, will be built. Free to take if nobody is assigned.
- `p0`, `p1`, `p2`: bugs by urgency. `p0` stops people from using the app and goes
  first, `p2` is worth fixing when there is time.
- [Ideas by upvotes](https://github.com/kreskon/Topify/discussions/categories/ideas?discussions_q=is%3Aopen+category%3AIdeas+sort%3Atop):
  not promised, but what most people want is looked at first.

When a release or a beta has something you reported or asked for, you get a comment there.

## Reporting a bug well

Use the bug form: it asks for your version and system. Steps to make it happen
again, and a screen recording for anything visual, help the most.

A report with nothing to go on (no steps, no version, a one-line "it doesn't
work") is closed with a note asking for a new one through the form. That is not
a no to the bug: a new report with the details gets looked at like any other.

When we ask for something, the issue gets the `needs-info` label. Your answer
takes it off. After two weeks without one the issue is closed, and it opens again
by itself when you reply.

## Getting set up

The packages to install and the build, per system, are in
[native/README.md](native/README.md#build-it-yourself). In short:

```bash
cargo build -p topify-login   # the sign-in window, from the repo root
cd native && cargo run         # the app
```

## Formatting

Run it, don't fight it:

```bash
cargo fmt --all            # the engine
cd native && cargo fmt     # the app, its own workspace
```

`rustfmt.toml` is committed, so `cargo fmt` matches the existing style and
should produce no changes outside the code you actually touched. If it wants to
reformat files you never opened, something is wrong with the config rather than
with you, so please open an issue instead of committing the churn.

Keep formatting out of feature commits either way. A reformat of unrelated files
buries the real change and makes review much harder.

## Tests

```bash
cargo test --all                                            # the engine, no network
cd native && cargo test                                     # the app
cargo test -p topify-core --lib -- --ignored --nocapture   # hits live lyrics APIs
```

Tests that talk to the network are `#[ignore]`d so the default run works
offline. If you touch a lyrics provider, run the ignored ones: a provider whose
endpoint has changed returns "no lyrics" rather than an error, so it looks
exactly like a track that simply has none.

Live YouTube extraction checks are behind a feature flag instead, since they hit
the network:

```bash
cargo test -p innertube --features integration-tests -- --nocapture
```

Run these after changing the client list, the cipher, or anything in the resolve
path. A failure usually means YouTube changed something rather than that your
patch is wrong; `.github/workflows/stream-health.yml` runs them nightly and says
what each one means.

On macOS the test binaries link libmpv just like the app does, so they need the
same `LIBRARY_PATH` as the build or they fail to link with
`ld: library 'mpv' not found`:

```bash
export LIBRARY_PATH="$(brew --prefix)/lib:$LIBRARY_PATH"
```

See [native/README.md](native/README.md#macos-apple-silicon) for the rest of the macOS
setup.

## Pull requests

- **Target `dev`, not `master`.** Every change lands on `dev` first, and `master`
  only moves when a release is cut from it. Branch from `dev` and pick it as the
  base when you open the PR.
- **Open from a branch, not your fork's `master`.** It keeps your default branch
  clean and makes it much easier to take your changes.
- **Changing how the app looks or behaves? Open an issue first.** Describe what
  bothers you, with a screenshot, and wait until we agree on the change before
  writing code. Most of the UI is the way it is on purpose, and a PR that
  redesigns it unasked will probably be closed.
- **One change per PR.** Unrelated changes in one PR can't be reviewed or merged
  separately, so open one each.
- **Say why.** For every change, the description says what problem it fixes,
  not only what the code does.
- **Say what you tested.** "Played five tracks, checked light and dark" is worth
  more than a description of the code. A PR that was never run is closed without
  a review.
- **Own every line.** You should be able to explain any change in your PR when
  asked. A PR whose code would need rewriting to merge is closed rather than
  fixed up over rounds of review; the issue stays open for another try.
- **Used AI to write the code? Say which model.** AI-assisted PRs are welcome,
  but the description has to name the model that wrote the code (for example
  "Claude Opus 5.5" or "GPT-5"), not just "AI". If an AI agent is opening the PR
  itself, it should state its own model the same way.

## Translations

Translations live in `locales/` as nested JSON, one file per language,
with `en.json` as the source of truth.

Most strings are shared with Limusic. Translate those on
[Limusic's Weblate](https://hosted.weblate.org/projects/limusic/): the upstream sync looks
for new ones every six hours and brings them here. Strings only Topify has are
translated in the JSON, in a pull request.

Two things to know:

- Placeholders like `{count}` and `{playlist}` are substituted at runtime. Keep
  them spelled exactly as they are in the English string; you can move them
  around the sentence freely.
- A missing key is not a bug. Anything a catalog does not have falls back to
  English at runtime, so a partial translation is safe to ship.

Adding a new language: Weblate creates the JSON file, then it needs one line in
`CATALOGS` in `native/src/i18n.rs` so the picker offers it.

## House conventions

- **Icons: [Lucide](https://lucide.dev) only**, mapped and exported at stroke 2 with
  `native/icons.mjs`. The files keep their old HugeIcons names.
- **Read [native/SCREENS.md](native/SCREENS.md) before drawing anything.** It lists
  the helpers that already draw buttons, rows, cards and covers, and the rules
  every screen follows, the ones that keep it fast included.
- **The UI never talks to YouTube.** Everything YouTube-shaped lives in
  `crates/innertube` and `crates/core`, and `crates/innertube` knows nothing about
  the UI or the system.
- **Colours come from theme tokens** (`native/src/theme.css`), never hardcoded hex
  or rgb. There are light and dark themes, and a hardcoded white is invisible in
  half of them.
- **Text goes through `t("key")`**, with the English in `locales/en.json`.

## A note on scope

This talks to YouTube's private API and breaks whenever YouTube changes
something. Anything extraction-related needs to be updatable: client versions in
config rather than hardcoded, and graceful degradation when a step fails.

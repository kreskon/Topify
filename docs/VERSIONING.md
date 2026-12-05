# Versioning

Topify follows [Semantic Versioning 2.0.0](https://semver.org): `MAJOR.MINOR.PATCH`, tagged `vMAJOR.MINOR.PATCH`.

## Which number goes up

While the version is `0.y.z` (initial development, as now):

| What the release brings | Bump | Example |
|---|---|---|
| Bug fixes only (`fix:`, `perf:`, ported upstream fixes) | PATCH | 0.2.0 → 0.2.1 |
| Anything new: a feature, a setting, a new look or theme (`feat:`) | MINOR | 0.2.1 → 0.3.0 |
| Something that breaks what users had (`feat!:`, a removed feature, settings that do not carry over) | MINOR, said loudly in the notes | 0.3.0 → 0.4.0 |

From `1.0.0` on, the usual rules: a breaking change bumps MAJOR, a feature MINOR, a fix PATCH.
`1.0.0` is cut once Topify is stable enough to promise that.

Rules that always hold:

- A bump resets everything to its right: 0.2.3 → 0.3.0, never 0.3.3.
- A published version is never reused or moved. A broken release is fixed by the next one.
- The version only goes up: `scripts/release.sh` refuses one that is not above the newest published release, because installed apps are never offered a lower one.
- The commit types decide the bump: the highest one since the last release wins (`feat` over `fix`).

## Release candidates

A version with a suffix is a pre-release: `0.3.1-rc.1`, `0.3.1-rc.2`, then `0.3.1`. It is published as a prerelease, never Latest, and reaches only installs with **Beta versions** turned on.

- An RC is cut from `dev` (the `chore: release X.Y.Z-rc.N` commit goes on `dev`); the release it leads to is cut from `master` once `dev` is merged in.
- The beta channel reads `latest.json` from the permanent `beta` prerelease on GitHub. The release workflows move it to each new RC, and to a release once that is ahead, so beta installs land on the release too. The same prerelease holds `release-notes.json`, the stable releases' descriptions that Settings > About shows, which `.github/workflows/release-notes.yml` rewrites whenever a release is published, edited or deleted.
- Ported upstream fixes reach the beta channel first: they land on `dev`, ship in the next RC, and reach everyone in the release after it.

## Where the version lives

Both files, always together (`scripts/release.sh` stops if they disagree):

- `Cargo.toml` → `[workspace.package] version`, then `cargo update --workspace` for `Cargo.lock`
- `src-tauri/tauri.conf.json` → `version`, which the updater compares

The release commit is `chore: release X.Y.Z` on `master`; `dev` gets it by merging `master` back. An RC's commit, `chore: release X.Y.Z-rc.N`, is on `dev`.

# Weekly upstream release

## Why
Keeping Topify and Topify for Android level with Limusic takes the maintainer's time every few days.
Both apps should take each stable Limusic version and release it on their own, about once a week,
while spending as little of the maintainer's Claude usage as possible.

## Goals
- Every stable Limusic version arrives whole: fixes, features and translations.
- Topify's design, name and deliberate removals stay.
- Every new feature can be reached in Topify's own screens, in Topify's style.
- A green result is released without a person. A red one never is.

## Non-goals
- Limusic betas. Their testers find the bugs first.
- Redesigning new Limusic screens unasked.

## Approaches
1. Cherry-pick fixes one by one (today). No features; every pick meets the design again, and 30 are stuck.
2. A weekly Claude task does everything. Works, but costs usage every week.
3. **Picked:** a script merges the whole version, Claude is used only for what the script cannot do.
   A trial merge of one day of upstream gave 11 conflicts on desktop, 3 of them in code.

## How it works
1. Weekly, GitHub Actions looks for a stable Limusic release newer than the recorded base. None: stop.
2. It rebrands the old base and the new version, then merges three-way onto Topify's `master` tree on
   a branch. The new base is recorded in a `Limusic-Base:` trailer.
3. It settles versions, lockfiles, translations (key by key) and upstream-only documents itself.
4. Conflicts in code, or new features in the version: a scheduled Claude task finishes the branch.
   It resolves only the listed files and checks that each feature is reachable. Otherwise it exits at once.
5. The existing checks and builds run on every platform.
6. Green: bump (features: minor, fixes: patch), write notes, merge, release through the existing
   signed workflows. Red or unfinished: no release, one issue says what is wrong.

## Constraints
- Signing keys stay in GitHub secrets. No Claude credential is stored in either public repository.
- There is no rollback, so publishing stays off behind one switch until a trial run has been checked
  and the maintainer has turned it on.
- Commits keep the current authorship convention and credit to Limusic.
- `Upstream sync` is switched off only once this has replaced it.

## Left to the builder
Schedule times, branch names, how the Claude task learns there is work.

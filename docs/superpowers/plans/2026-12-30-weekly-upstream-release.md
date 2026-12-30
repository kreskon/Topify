# Weekly upstream release Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Merge each stable Limusic version whole into Topify once a week and release it when everything is green.

**Architecture:** Small Node modules in `scripts/upstream/` pick the version, build rebranded base/theirs trees, merge them three-way onto `master`, and settle mechanical conflicts. A workflow runs them and pushes one branch with a state file; a scheduled Claude task finishes only branches marked `needs-claude`. A second workflow releases a green branch, behind a repository variable.

**Tech Stack:** Node (`node --test`), git, GitHub Actions, gh, existing `rebrand.pl` and `l10n-merge.mjs`.

**Spec:** docs/superpowers/specs/2026-12-30-weekly-upstream-release-design.md

## Global Constraints
- Stable Limusic versions only: tag `vX.Y.Z`, no suffix. A manual run may name any ref, and never publishes.
- Publishing requires the repository variable `WEEKLY_RELEASE` to equal `on`. It is left unset.
- No Claude credential in the repository. Signing keys stay in GitHub secrets.
- Commit author `webwispxyz <287988161+webwispxyz@users.noreply.github.com>`; trailer `Limusic-Base: <40-hex sha>`.
- `upstream-sync.yml` stays on until this has replaced it.
- Desktop first; Android gets the same modules once the desktop trial has passed.

## Review Focus
- Topify's base is ahead of the newest stable: nothing is merged (Task 1).
- A text file with CRLF or a binary holding "limusic": bytes other than the name do not change (Task 2).
- Topify deleted a file upstream changed: it stays deleted and is listed for Claude, not silently dropped (Task 3).
- A branch from last week is still unfinished: it is continued, never overwritten (Task 4).
- `master` moved after the checks went green: the release stops and the branch is checked again (Task 5).

### Task 1: Choose the version
**Files:** Create `scripts/upstream/version.mjs`; Test `scripts/upstream/version.test.mjs`
**Interfaces:** Produces `pickVersion(tags: {name, sha}[], isAncestorOfBase: (sha) => boolean): {name, sha} | null`; `nextVersion(current: string, subjects: string[]): string`

- [ ] Write tests: `v2.0.1` with `v2.1.0-beta.2` present picks `v2.0.1`; a stable already contained in the base returns `null`; `v2.10.0` beats `v2.9.0`; `nextVersion('2.2.0', ['fix: a'])` is `2.2.1`; with `feat(x): b` it is `2.3.0`.
- [ ] Run `node --test scripts/upstream/version.test.mjs`; expect FAIL, module not found.
- [ ] Implement; run again; expect PASS. Commit `feat(ci): choose the stable Limusic version to merge`.

### Task 2: Build rebranded trees and merge
**Files:** Create `scripts/upstream/merge.mjs`; Test `scripts/upstream/merge.test.mjs`
**Interfaces:** Produces `rebrandedCommit(repo, ref, rebrandScript): sha` and `mergeVersion({repo, base, theirs, ours, rebrandScript}): {tree, conflicts: {path, kind}[]}`. Works on objects through a temporary index and directory, never the caller's working tree.

- [ ] Write tests on a throwaway repository: a change on each side merges clean; the same line changed gives one `content` conflict; upstream editing a file Topify deleted gives `modify/delete`; a binary and a CRLF file keep their other bytes; `git status` of the caller is unchanged.
- [ ] Run; expect FAIL. Implement with `git merge-tree --write-tree` over synthetic commits; run; expect PASS. Commit `feat(ci): merge a whole Limusic version onto Topify`.

### Task 3: Settle mechanical conflicts
**Files:** Create `scripts/upstream/settle.mjs`; Test `scripts/upstream/settle.test.mjs`
**Interfaces:** Consumes `conflicts` of Task 2. Produces `settle({repo, tree, conflicts, sides}): {tree, settled: string[], forClaude: {path, kind}[]}`.

- [ ] Write tests: `locales/*.json` go through `mergeLocaleText`; the workspace `version` in `Cargo.toml` stays Topify's while a dependency change is taken; two different edits of one dependency go to `forClaude`; `native/DECISIONS.md`, `PARITY.md`, `SCREENS.md` keep both sides of a conflict, Topify's first; any `.rs` and every `modify/delete` go to `forClaude`.
- [ ] Run; expect FAIL. Implement; lockfiles are regenerated with `cargo update --workspace` after the manifests; run; expect PASS. Commit `feat(ci): settle version, translation and document conflicts`.

### Task 4: The weekly workflow
**Files:** Create `scripts/upstream/weekly.mjs`, `.github/workflows/weekly-upstream.yml`; Test `scripts/upstream/weekly.test.mjs`
**Interfaces:** Consumes Tasks 1-3. Produces branch `upstream/<version>`, its pull request, and `.github/upstream-state.json` `{version, base, status: "ready"|"needs-claude", conflicts, features}`.

- [ ] Write tests for `planRun({openBranch, version})`: no version gives `stop`; an open branch gives `continue`; otherwise `start`; any `forClaude` entry or `feat` subject gives status `needs-claude`.
- [ ] Run; expect FAIL. Implement; run; expect PASS.
- [ ] Add the workflow: Saturday 03:00 UTC and `workflow_dispatch` with `ref` and `dry_run`; it dispatches `checks`, `native` and `native-macos` on the branch, since a push by a workflow starts none. Commit.

### Task 5: Release a green branch
**Files:** Create `scripts/upstream/release.mjs`, `.github/workflows/weekly-release.yml`; Test `scripts/upstream/release.test.mjs`
**Interfaces:** Consumes the state file. Produces `mayRelease({state, checks, masterSha, testedMasterSha, enabled}): {ok, reason}` and `notes(subjects): string`.

- [ ] Write tests: refused when `enabled` is not `on`, when status is not `ready`, when a check is missing, pending or red, and when `masterSha` differs from `testedMasterSha`; notes group features and fixes and carry the Updating section.
- [ ] Run; expect FAIL. Implement; run; expect PASS.
- [ ] The workflow bumps both `Cargo.toml` files, merges, dispatches `native-release.yml`, verifies the draft's 11 assets and manifests, then runs `scripts/channel.sh publish`. On failure it opens or updates one issue. Commit.

### Task 6: Trial
- [ ] Run Task 4 locally with `dry_run` against `limusic/dev`; list what is left for Claude.
- [ ] Finish that branch by hand as the Claude task would, noting its instructions in `docs/WEEKLY-UPSTREAM.md`.
- [ ] One independent review of the branch; fix; all checks green. Nothing is published.
- [ ] Report the trial. Ask the maintainer before setting `WEEKLY_RELEASE=on`, creating the scheduled Claude task, or disabling `upstream-sync.yml`.

#!/usr/bin/env bash
# The app's update channel: the permanent `native` prerelease, whose latest.json every installed copy
# of this app reads. The classic (Tauri) app asks the Latest release for its own latest.json, or the
# `beta` prerelease when it is on the beta channel: publishing a stable version moves both to it.
# beta.json holds the newest beta, read by copies with Settings > About > Beta versions on.
#
#   scripts/channel.sh                         what the channel offers now
#   scripts/channel.sh publish 2.0.0           publish the draft of that version, then offer it
#   scripts/channel.sh publish 2.1.0-beta.1    the same for a beta: only to who asked for betas
#
# Every change is public at once. TOPIFY_DRY_RUN=1 prints what would be uploaded instead.
set -euo pipefail

REPO="kreskon/Topify"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
# jq on Windows ends its lines with CR LF.
jq() { command jq "$@" | tr -d '\r'; }
die() { echo "$*" >&2; exit 1; }

show() { jq -r '"\(.version)", (.platforms | keys[] as $k | "  \($k)")' "$1"; }

current() { gh release download native --repo "$REPO" -p latest.json -O "$work/now.json" --clobber 2>/dev/null || echo '{"version":"none","platforms":{}}' > "$work/now.json"; }

# Who has betas on reads both files and takes the newer version.
show_beta() {
  gh release download native --repo "$REPO" -p beta.json -O "$work/beta-now.json" --clobber 2>/dev/null \
    && echo "betas: $(jq -r .version "$work/beta-now.json")" || echo "betas: none"
}

# upload latest.json|beta.json
upload() {
  echo "--- the channel's $1, after:"
  show "$work/$1"
  if [ -n "${TOPIFY_DRY_RUN:-}" ]; then
    echo "(dry run: nothing uploaded)"
    return
  fi
  # --clobber deletes the old file before it sends the new one, and with none there nobody is offered
  # anything and this script cannot read the channel again.
  for _ in 1 2 3; do
    gh release upload native "$work/$1" --repo "$REPO" --clobber && return
    sleep 5
  done
  local kept="$PWD/channel-kept/$1"
  mkdir -p "${kept%/*}" && cp "$work/$1" "$kept"
  die "THE CHANNEL MAY BE EMPTY. Run until it works: gh release upload native $kept --repo $REPO --clobber"
}

publish() {
  local version="$1" tag=native-v"$1" kind=(--prerelease --latest=false) stable= file=beta.json
  if [[ "$version" != *-* ]]; then
    tag=v"$version" kind=(--prerelease=false --latest) stable=1 file=latest.json
  fi
  [ "$(gh release view "$tag" --repo "$REPO" --json isDraft --jq .isDraft)" = true ] \
    || echo "note: $tag is already published; only the channel moves"
  gh release view "$tag" --repo "$REPO" --json body --jq .body | grep -q '^Replace this with the release notes' \
    && die "$tag still has the placeholder for its notes"
  gh release download "$tag" --repo "$REPO" -p native.json -O "$work/new.json"
  [ "$(jq -r .version "$work/new.json")" = "$version" ] || die "native.json is not $version's"
  if [ -n "$stable" ]; then
    # Latest's latest.json is what every classic install asks (native-release.yml).
    gh release download "$tag" --repo "$REPO" -p latest.json -O "$work/classic.json"
    [ "$(jq -r .version "$work/classic.json")" = "$version" ] || die "$tag's latest.json is not $version's"
  fi
  cp "$work/new.json" "$work/$file"
  if [ -z "${TOPIFY_DRY_RUN:-}" ]; then
    gh release edit "$tag" --repo "$REPO" --draft=false "${kind[@]}"
    # Published first: until then the manifest's links lead nowhere.
    jq -r '.platforms[].url' "$work/$file" | while read -r url; do
      curl -fsIL -o /dev/null "$url" || die "$url does not download; the channel was not moved"
    done
  fi
  upload "$file"
  [ -n "$stable" ] && [ -z "${TOPIFY_DRY_RUN:-}" ] || return 0
  mkdir -p "$work/beta" && cp "$work/classic.json" "$work/beta/latest.json"
  gh release upload beta "$work/beta/latest.json" --repo "$REPO" --clobber
  classic_check "$version"
}

# GitHub's edge can keep the old redirect for a while, hence the query and the retries.
classic_check() {
  local v=
  for _ in 1 2 3 4 5 6; do
    v="$(curl -fsSL "https://github.com/$REPO/releases/latest/download/latest.json?t=$(date +%s)" | jq -r .version)" || v=
    [ "$v" = "$1" ] && { echo "classic installs are offered $v"; return; }
    sleep 10
  done
  die "releases/latest/download/latest.json says '$v', not $1. Check the release is Latest and carries latest.json."
}

case "${1:-}" in
  "" | show) current; show "$work/now.json"; show_beta ;;
  publish) [ $# = 2 ] || die "usage: $0 publish <version>"; current; echo "--- the channel, before:"; show "$work/now.json"; publish "$2" ;;
  *) die "usage: $0 [show | publish <version>]" ;;
esac

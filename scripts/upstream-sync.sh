#!/usr/bin/env bash
# Cherry-picks upstream Limusic's bug fixes onto an `upstream/fixes-<date>` branch, merges
# upstream's translations onto it (scripts/l10n-sync.mjs), opens or updates its pull request, and
# rewrites the tracking issue. `.github/workflows/upstream-sync.yml` runs it every six hours and
# explains why; this file is how.
#
# Locally, from a clean tree at the repo root, with `gh` logged in and `git fetch origin` done:
#   DRY_RUN=true bash scripts/upstream-sync.sh
# does everything except push, open the pull request and edit the issue. It still cherry-picks and
# commits the translations, on a local `upstream/fixes-*` branch that it leaves checked out.
set -euo pipefail

REPO=${GITHUB_REPOSITORY:-kreskon/Topify}
UPSTREAM=SimoHypers/limusic
# Fixes land on dev, where a test build checks them, and reach master with a release: upstream
# often fixes on its own dev first, so a pick can be fresh and untried.
BASE=dev
# A pick is authored by Topify's maintainer and names its upstream author in an "Original author:"
# line, so upstream's authors credited there are not listed as Topify contributors.
PORT_AUTHOR='webwispxyz <287988161+webwispxyz@users.noreply.github.com>'
DRY_RUN=${DRY_RUN:-false}
SKIP_FILE=.github/upstream-skip.txt
ISSUE_TITLE='Upstream Limusic: fixes to port by hand and open bugs'
LABEL=upstream
# A bug fix is a conventional subject typed fix, perf or security; scope and `!` are optional.
FIX_RE='^(fix|perf|security)(\([^)]*\))?!?:'
# The subject of a translation merge commit, as scripts/l10n-bases.mjs knows it.
L10N_SUBJECT='chore(l10n): update translations from upstream'
SERVER=${GITHUB_SERVER_URL:-https://github.com}
RUN_URL="$SERVER/$REPO/actions/runs/${GITHUB_RUN_ID:-0}"
SUMMARY=${GITHUB_STEP_SUMMARY:-/dev/null}
# The one line of a body that changes on every rewrite. Bodies are compared without it, so a run
# that found nothing new leaves the pull request and the issue unedited.
STAMP='Last change: [run'
TMP=$(mktemp -d)

# What Topify removed (docs/CHANGES-TOPIFY.md), under upstream's paths. A fix that touches only
# these is reported as not applicable and not picked. A fix that also touches something Topify
# kept is picked as usual, and its removed half makes it conflict, so it lands in the issue. Bash
# globs, where `*` crosses `/`. Add to this when another area goes.
REMOVED_AREAS=(
	# the classic app's side of the lyrics service, and what Topify leaves out of it: the review
	# queue, votes, team pages. The service client and the editor (native) are kept.
	'src-tauri/src/limusic.rs' 'src-tauri/src/topify.rs'
	'ui/src/lib/limusic*' 'ui/src/lib/topify*' 'ui/src/lib/review*' 'ui/src/lib/lyricsedit*'
	'ui/src/routes/lyrics-editor/*' 'ui/src/routes/review/*' 'ui/src/routes/team/*'
	'ui/src/lib/components/LimusicAccountSettings.svelte' 'ui/src/lib/components/LimusicNotes.svelte'
	'ui/src/lib/components/LimusicNotice.svelte' 'ui/src/lib/components/LyricTimeline.svelte'
	'ui/src/lib/components/LyricsFileButton.svelte' 'ui/src/lib/components/SongMap.svelte'
	'native/src/ui/review*' 'native/src/ui/team*' 'native/src/ui/lyrics/footer/rate.rs'
	# upstream's website: Topify keeps its own copy in website/ and does not follow upstream's
	'website/*'
	'.github/FUNDING.yml'
)

group() { echo "::group::$*"; }
endgroup() { echo "::endgroup::"; }

# Text safe for a Markdown table cell: `|` would end the cell, and `@name` or `#123` would mention
# someone or link one of our own issues. A zero-width space after `@` and `#` stops both.
md() { sed -e 's/|/\\|/g' -e $'s/[@#]/&\xe2\x80\x8b/g' <<<"$1"; }

commit_link() { echo "[\`${1:0:8}\`](https://github.com/$UPSTREAM/commit/$1)"; }

# The upstream SHAs named by `cherry picked from commit` trailers in a message on stdin.
trailers() { sed -n 's/^(cherry picked from commit \([0-9a-f]\{40\}\))$/\1/p'; }

# A picked message with its closing keywords made harmless: upstream's "Closes #788" names
# upstream's issue, but merged here it would close Topify's #788. GitHub's keywords are close,
# fix and resolve in any tense and case, an optional colon, then the number. They become
# "Upstream issue: limusic 788": plain text with no `#` and no `owner/repo`, so GitHub links it
# nowhere, closes nothing, and puts no line on upstream's issue either. A reference already
# naming a repository ("Fixes owner/repo#9") is left alone.
upstream_refs() {
	perl -pe 's{\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?)\b:?\s*#(\d+)\b}{Upstream issue: limusic $1}gi'
}

# Fails the run before it touches anything if upstream_refs stops doing what it says.
self_test() {
	local got want
	got=$(upstream_refs <<'EOF'
Closes #788
fixes #12 and RESOLVES: #5
Fixed #7.
closes#4, prefix#3, hotfix #2
Refs #779
Fixes kreskon/Topify#9
EOF
)
	want="Upstream issue: limusic 788
Upstream issue: limusic 12 and Upstream issue: limusic 5
Upstream issue: limusic 7.
Upstream issue: limusic 4, prefix#3, hotfix #2
Refs #779
Fixes kreskon/Topify#9"
	if [ "$got" != "$want" ]; then
		echo "::error::upstream_refs self-test failed"
		diff <(echo "$want") <(echo "$got") || true
		exit 1
	fi
	echo "Self-test: upstream_refs rewrites closing keywords (6 cases) ok"
}

# The skip list, read once from the checked-out ref (master on a schedule) before any branch
# switch, so the newest decisions win over whatever an older sync branch carries. Its translation
# entries are l10n-sync.mjs's (parseSkips in l10n-merge.mjs reads the same shape); here they are
# only checked and counted, and the file goes to $TMP with the helpers.
skip_sha=() skip_sha_why=() skip_re=() skip_re_why=() skip_l10n=0
load_skips() {
	local line
	while IFS= read -r line || [ -n "$line" ]; do
		line=${line%$'\r'}
		[[ $line =~ ^[[:space:]]*(#|$) ]] && continue
		if [[ $line =~ ^[[:space:]]*([0-9a-f]{7,40})[[:space:]]+#[[:space:]]*(.+)$ ]]; then
			skip_sha+=("${BASH_REMATCH[1]}") skip_sha_why+=("${BASH_REMATCH[2]}")
		elif [[ $line =~ ^[[:space:]]*/(.+)/[[:space:]]+#[[:space:]]*(.+)$ ]]; then
			skip_re+=("${BASH_REMATCH[1]}") skip_re_why+=("${BASH_REMATCH[2]}")
		elif [[ $line =~ ^[[:space:]]*l10n[[:space:]]+([A-Za-z_]+|\*)[[:space:]]+[^[:space:]#]+[[:space:]]+#[[:space:]]*.+$ ]]; then
			skip_l10n=$((skip_l10n + 1))
		else
			echo "::error file=$SKIP_FILE::Cannot read '$line'. Want '<sha> # reason', '/regex/ # reason' or 'l10n <lang|*> <key.path> # reason'."
			exit 1
		fi
	done <"$SKIP_FILE"
	echo "Skip list: ${#skip_sha[@]} commits, ${#skip_re[@]} subject patterns, $skip_l10n translations"
}

# Prints the skip list's reason and succeeds when it names this commit.
skip_reason() {
	local sha=$1 subject=$2 i
	for i in "${!skip_sha[@]}"; do
		[[ $sha == "${skip_sha[$i]}"* ]] && { echo "${skip_sha_why[$i]}"; return 0; }
	done
	for i in "${!skip_re[@]}"; do
		[[ $subject =~ ${skip_re[$i]} ]] && { echo "${skip_re_why[$i]}"; return 0; }
	done
	return 1
}

# Succeeds when every path the commit touches is in REMOVED_AREAS.
removed_only() {
	local path pat hit
	while IFS= read -r path; do
		hit=
		for pat in "${REMOVED_AREAS[@]}"; do
			# shellcheck disable=SC2053 # the pattern is a glob on purpose
			[[ $path == $pat ]] && { hit=1; break; }
		done
		[ -n "$hit" ] || return 1
	done < <(git diff-tree --no-commit-id --name-only -r "$1")
}

# Why an upstream commit is not picked, as "<verdict>\t<detail>"; nothing when it should be.
declare -A covered=()
verdict() {
	local sha=$1 subject=$2 body=$3 id why reverted
	for id in "$sha" $(trailers <<<"$body"); do
		[ -n "${covered[$id]:-}" ] && { echo "already"; return; }
	done
	why=$(skip_reason "$sha" "$subject") && { printf 'skipped\t%s\n' "$why"; return; }
	# A revert of a fix we took is picked whatever its subject says, or we would keep the bug.
	reverted=$(sed -n 's/^This reverts commit \([0-9a-f]\{40\}\).*/\1/p' <<<"$body" | head -n1)
	if [[ ! $subject =~ $FIX_RE ]] && { [ -z "$reverted" ] || [ -z "${covered[$reverted]:-}" ]; }; then
		echo "not-fix"
		return
	fi
	removed_only "$sha" && { echo "n/a"; return; }
	if [ -n "$(git diff-tree --no-commit-id --name-only -r "$sha" -- .github/workflows)" ]; then
		printf 'manual\t%s\n' 'touches `.github/workflows/`, which the workflow token may not push'
	fi
}

# Runs rebrand.pl over the files the last pick touched and upstream_refs over its message, then
# amends the pick to PORT_AUTHOR with its upstream author named in the message.
fixup_head() {
	local added _deleted path files=() old new upstream_author
	while IFS=$'\t' read -r -d '' added _deleted path; do
		# `-` is a binary file, and a deleted file has nothing left to rebrand.
		if [ "$added" != - ] && [ -f "$path" ]; then files+=("$path"); fi
	done < <(git diff-tree -z --no-commit-id --numstat -r HEAD)
	if [ ${#files[@]} -gt 0 ]; then
		perl "$TMP/rebrand.pl" "${files[@]}"
		if ! git diff --quiet -- "${files[@]}"; then
			echo "Rebranded:"
			git diff --stat -- "${files[@]}"
			git add -- "${files[@]}"
		fi
	fi
	old=$(git log -1 --format=%B HEAD)
	new=$(upstream_refs <<<"$old")
	if [ "$new" != "$old" ]; then
		echo "Closing keywords now name upstream:"
		# diff exits 1 when the two differ, which is the case here.
		diff <(echo "$old") <(echo "$new") | sed -n 's/^> /  /p' || true
	fi
	upstream_author=$(git log -1 --format=%an HEAD)
	printf '%s\nOriginal author: %s (Limusic)\n' "$new" "$upstream_author" >"$TMP/msg"
	git commit --quiet --amend --cleanup=verbatim --author="$PORT_AUTHOR" -F "$TMP/msg"
}

# A Markdown table of upstream commits from "<sha>" lines on stdin, with a third column taken from
# the named associative array (or "Here", our commit's short SHA, when the name is `here`).
commit_table() {
	local third=$1 sha ours
	local -n cells=$2
	echo "| Upstream | Subject | $third |"
	echo "|---|---|---|"
	while read -r sha ours; do
		echo "| $(commit_link "$sha") | $(md "$(git log -1 --format=%s "$sha")") | ${ours:-${cells[$sha]:-}} |"
	done
}

na_list() {
	local sha
	[ ${#not_applicable[@]} -gt 0 ] || { echo "None."; return; }
	for sha in "${not_applicable[@]}"; do
		echo "- $(commit_link "$sha") $(md "$(git log -1 --format=%s "$sha")")"
	done
}

conflict_table() {
	[ ${#conflicts[@]} -gt 0 ] || { echo "None."; return; }
	printf '%s\n' "${conflicts[@]}" | commit_table Why conflict_why
}

# "<upstream sha> <our short sha>" for every pick on the branch, oldest first.
branch_picks() {
	local ours up
	for ours in $(git rev-list --reverse "origin/$BASE..HEAD"); do
		up=$(git log -1 --format=%B "$ours" | trailers | tail -n1)
		if [ -n "$up" ]; then echo "$up ${ours:0:8}"; fi
	done
}

# The upstream SHA a translation merge commit took them at, or nothing for any other commit. As in
# scripts/l10n-bases.mjs, only the merge's exact subject with a full-SHA Limusic-L10n-Base trailer
# counts, so neither a picked upstream message nor a commit that mentions the trailer passes.
l10n_up() {
	local subject up
	subject=$(git log -1 --format=%s "$1")
	up=$(git log -1 --format='%(trailers:key=Limusic-L10n-Base,valueonly,separator=%x20)' "$1")
	if [ "$subject" = "$L10N_SUBJECT" ] && [[ $up =~ ^[0-9a-f]{40}$ ]]; then echo "$up"; fi
}

# Every translation merge on the branch, oldest first: its short SHA, how far upstream it took
# them, and the per-language and held-back lines of its message.
l10n_list() {
	local ours up found=
	for ours in $(git rev-list --reverse "origin/$BASE..HEAD"); do
		up=$(l10n_up "$ours")
		[ -n "$up" ] || continue
		found=1
		echo "- \`${ours:0:8}\`, upstream up to $(commit_link "$up"):"
		md "$(git log -1 --format=%B "$ours" | sed -n 's/^- /  - /p')"
	done
	[ -n "$found" ] || echo "None."
}

# What the translation step did, for the run summary and the tracking issue.
l10n_state() {
	if [ -n "$l10n_failed" ]; then
		echo "failed for some or all languages, see the run's log${l10n_now:+; the rest were merged}"
	elif [ -n "$l10n_now" ]; then
		echo "merged this run"
	else
		echo "nothing new"
	fi
}

# The pull request's title says what the branch carries: fixes once it has any, translations
# until then. The branch name stays upstream/fixes-* either way, which is how runs find it again.
fix_title() { echo "fix: upstream fixes ${branch#upstream/fixes-}"; }
l10n_title() { echo "chore(l10n): upstream translations ${branch#upstream/fixes-}"; }
pr_title() { if [ -n "$(branch_picks)" ]; then fix_title; else l10n_title; fi; }

pr_body() {
	local -A none=()
	echo "<!-- upstream-sync -->"
	echo "_Opened by [upstream-sync.yml]($SERVER/$REPO/blob/$BASE/.github/workflows/upstream-sync.yml), whose runs rewrite this description. $STAMP]($RUN_URL)._"
	echo
	if [ -n "$(branch_picks)" ]; then
		echo "Bug fixes from upstream [Limusic](https://github.com/$UPSTREAM), cherry-picked with \`-x\` in upstream order, each naming its upstream author in an \`Original author:\` line. \`scripts/rebrand.pl\` went over the files each pick touched and closing keywords in the messages became plain \`Upstream issue: limusic N\`, so merging closes no Topify issue. An upstream fix can lean on code Topify changed or removed, so review and test it like any other change. Do not squash: the \`cherry picked from commit\` trailers are how the sync knows a fix is here."
	else
		echo "Translations from upstream [Limusic](https://github.com/$UPSTREAM), merged key by key (below); no upstream bug fix is on this branch yet. Later runs add fixes here as upstream lands them, cherry-picked with \`-x\`, and the title then says so. Do not squash: the \`Limusic-L10n-Base\` trailer is where the next merge starts."
	fi
	echo
	echo "Pushes by a workflow start no other workflow, so the sync dispatches \`checks.yml\` on this branch after each of its pushes; a push by a person runs the checks as usual."
	echo
	echo "### Picked ($(branch_picks | wc -l | tr -d ' '))"
	branch_picks | commit_table Here none
	echo
	echo "### Translations"
	echo "Upstream's translations are not cherry-picked but merged key by key by \`scripts/l10n-sync.mjs\`: a value comes in only where Topify's \`en.json\` has the key with upstream's English and Topify's value is one upstream once shipped, so Topify's own keys and wording stay and nothing of what Topify removed comes back. A key whose upstream English differs is held back, listed, until Topify takes the new English. Each merge's \`Limusic-L10n-Base\` trailer is where the next one starts, one more reason not to squash."
	echo
	echo "To turn a translation down, or keep Topify's own value for a key, add \`l10n <lang|*> <key.path>  # reason\` to \`$SKIP_FILE\` (\`*\` is every language) and revert the value here: the merge then never adds or updates that key."
	echo
	l10n_list
	echo
	echo "### Conflicts, not picked (${#conflicts[@]})"
	[ -n "${issue_number:-}" ] && echo "Tracked for porting by hand in #$issue_number."
	conflict_table
	echo
	echo "### Not applicable (${#not_applicable[@]})"
	echo "Fixes that touch only what Topify removed (\`REMOVED_AREAS\` in \`scripts/upstream-sync.sh\`)."
	na_list
}

issue_body() {
	local pr=none l10n_at= c
	[ -z "${pr_number:-}" ] || pr="#$pr_number"
	echo "<!-- upstream-sync -->"
	echo "_Kept by [upstream-sync.yml]($SERVER/$REPO/blob/$BASE/.github/workflows/upstream-sync.yml), whose runs rewrite this description: record decisions in \`$SKIP_FILE\`, not here. $STAMP]($RUN_URL)._"
	echo
	echo "Upstream \`dev\` is at $(commit_link "$(git rev-parse limusic/dev)"), \`master\` at $(commit_link "$(git rev-parse limusic/master)"). Open sync pull request: $pr."
	echo
	for c in $(git log -E --all-match --grep='^chore\(l10n\): update translations from upstream$' \
		--grep='^Limusic-L10n-Base: [0-9a-f]{40}$' --format=%H HEAD); do
		l10n_at=$(l10n_up "$c")
		if [ -n "$l10n_at" ]; then break; fi
	done
	echo "Translations need no porting by hand: they are merged key by key into the sync pull request (\`scripts/l10n-sync.mjs\`), $(if [ -n "$l10n_failed" ]; then echo "but the last run's merge $(l10n_state)"; elif [ -n "$l10n_at" ]; then echo "taken up to $(commit_link "$l10n_at")"; else echo "none taken yet"; fi)."
	echo
	echo "### Fixes to port by hand (${#conflicts[@]})"
	echo "These did not cherry-pick cleanly onto \`$BASE\` (or the open sync branch). Port one with \`git cherry-pick -x <sha>\`, resolve, run \`perl scripts/rebrand.pl\` over the files it touched and commit it as yourself with an \`Original author: <name> (Limusic)\` line, so its trailer marks it done; or add it to \`$SKIP_FILE\` with the reason Topify does not need it. Either way it leaves this list on the next run."
	echo
	conflict_table
	echo
	echo "### Not applicable (${#not_applicable[@]})"
	echo "Fixes that touch only what Topify removed. Nothing to do; listed so that none goes unseen."
	echo
	na_list
	echo
	echo "### Open upstream bugs ($bug_count)"
	echo "Open issues labelled \`bug\` in [$UPSTREAM](https://github.com/$UPSTREAM), newest first. Their fixes arrive through the sync once upstream lands them."
	echo
	if [ "$bug_count" -gt 0 ]; then cat "$TMP/bugs.md"; else echo "None."; fi
}

# True when the file and the current body differ at most in the STAMP line.
same_body() {
	diff -q <(grep -vF "$STAMP" "$1") <(tr -d '\r' <<<"$2" | grep -vF "$STAMP") >/dev/null
}

# --- Upstream and the skip list ---------------------------------------------------------------

group "Self-test"
self_test
endgroup

group "Fetch upstream $UPSTREAM"
git remote get-url limusic >/dev/null 2>&1 || git remote add limusic "https://github.com/$UPSTREAM.git"
git fetch --no-tags limusic '+refs/heads/master:refs/remotes/limusic/master' '+refs/heads/dev:refs/remotes/limusic/dev'
echo "limusic/dev    $(git rev-parse --short limusic/dev)"
echo "limusic/master $(git rev-parse --short limusic/master)"
# Topify shares no commits with upstream. Each import of a whole upstream version names the commit
# it was taken at in a Limusic-Base trailer: upstream's history up to the newest one is already
# here. A picked message is never an import, whatever trailer it carries.
limusic_base=
for import in $(git log --grep='^Limusic-Base: ' --format=%H "origin/$BASE"); do
	message=$(git log -1 --format=%B "$import")
	[ -z "$(trailers <<<"$message")" ] || continue
	limusic_base=$(sed -n 's/^Limusic-Base: \([0-9a-f]\{40\}\)$/\1/p' <<<"$message")
	[ -z "$limusic_base" ] || break
done
if [ -z "$limusic_base" ] || ! git cat-file -e "$limusic_base^{commit}" 2>/dev/null; then
	echo "::error::origin/$BASE has no Limusic-Base trailer naming a fetched upstream commit"
	exit 1
fi
echo "Limusic base   ${limusic_base:0:8}"
# Copied before the switch to the sync branch, which may carry other versions of them, so that the
# helpers that run are the ones this script was written with.
cp scripts/rebrand.pl scripts/l10n-sync.mjs scripts/l10n-bases.mjs scripts/l10n-merge.mjs "$SKIP_FILE" "$TMP/"
load_skips
endgroup

# --- The branch: the open sync PR's, an orphan from a run that could not open one, or a new one ---

group "Choose the branch"
pr_number= pr_url=
prs=$(gh pr list -R "$REPO" --state open --base "$BASE" --limit 100 --json number,headRefName,url)
read -r pr_number branch pr_url < <(jq -r '[.[] | select(.headRefName | startswith("upstream/fixes-"))] |
	sort_by(.number) | first | select(.) | "\(.number) \(.headRefName) \(.url)"' <<<"$prs") || true
if [ -n "$pr_number" ]; then
	echo "Adding to $branch, the branch of the open $pr_url"
else
	branch=
	for b in $(git for-each-ref --format='%(refname:lstrip=3)' 'refs/remotes/origin/upstream/fixes-*'); do
		if [ "$(gh pr list -R "$REPO" --head "$b" --state all --json number --jq length)" = 0 ]; then
			branch=$b
			echo "Reusing $b: an earlier run pushed it but opened no pull request for it"
			break
		fi
	done
	if [ -z "$branch" ]; then
		branch="upstream/fixes-$(date -u +%Y-%m-%d)"
		if git show-ref --verify --quiet "refs/remotes/origin/$branch"; then
			branch="$branch-${GITHUB_RUN_NUMBER:-$(date -u +%H%M)}"
		fi
		echo "New branch $branch from origin/$BASE"
	fi
fi
if git show-ref --verify --quiet "refs/remotes/origin/$branch"; then
	git switch --quiet -C "$branch" "origin/$branch"
else
	git switch --quiet -C "$branch" "origin/$BASE"
fi
endgroup

# --- What is already here, and what upstream has that we do not --------------------------------

group "Classify upstream commits"
# Already here: named by a trailer on master or the branch, or the same patch (`git cherry`).
for sha in $(git log --format=%B HEAD "origin/$BASE" | trailers); do covered[$sha]=1; done
for sha in $({
	git cherry HEAD limusic/dev "$limusic_base"
	git cherry HEAD limusic/master "$limusic_base"
} | sed -n 's/^- //p'); do
	covered[$sha]=1
done
mapfile -t commits < <(git rev-list --reverse --date-order --no-merges limusic/dev limusic/master \
	"^$limusic_base")
to_pick=() conflicts=() not_applicable=()
declare -A conflict_why=() tally=()
for sha in "${commits[@]}"; do
	subject=$(git log -1 --format=%s "$sha")
	body=$(git log -1 --format=%B "$sha")
	IFS=$'\t' read -r v detail <<<"$(verdict "$sha" "$subject" "$body")" || true
	v=${v:-pick}
	tally[$v]=$((${tally[$v]:-0} + 1))
	printf '%-8s %s %s%s\n' "$v" "${sha:0:8}" "$subject" "${detail:+  ($detail)}"
	case $v in
	pick)
		to_pick+=("$sha")
		# So an upstream cherry-pick of the same fix (dev to master) is not picked twice.
		for id in "$sha" $(trailers <<<"$body"); do covered[$id]=1; done
		;;
	n/a) not_applicable+=("$sha") ;;
	manual) conflicts+=("$sha") conflict_why[$sha]=$detail ;;
	esac
done
endgroup
for v in "${!tally[@]}"; do echo "$v: ${tally[$v]}"; done | sort

# --- Cherry-pick ---------------------------------------------------------------------------------

picked_now=()
for sha in "${to_pick[@]}"; do
	group "Cherry-pick ${sha:0:8} $(git log -1 --format=%s "$sha")"
	if git cherry-pick -x "$sha"; then
		fixup_head
		picked_now+=("$sha")
	else
		files=$(git diff --name-only --diff-filter=U | sed 's/.*/`&`/' | paste -sd, - | sed 's/,/, /g')
		git cherry-pick --abort
		if [ -n "$files" ]; then
			conflicts+=("$sha") conflict_why[$sha]="conflict in $files"
			echo "::warning::${sha:0:8} conflicts in $files; it goes to the tracking issue"
		else
			echo "::notice::${sha:0:8} is already in Topify (its pick is empty); add it to $SKIP_FILE"
		fi
	fi
	endgroup
done

# --- Translations --------------------------------------------------------------------------------

# Upstream's translations are not fixes, and cherry-picked they would mostly conflict, so they are
# merged key by key instead (l10n-sync.mjs says how) into one commit whose Limusic-L10n-Base
# trailer is where the next merge starts. After the picks, so a fix that adds a key to en.json
# brings its translations in the same run. A failed merge costs only the translations: the fixes
# still go out, and the run fails at the end so that somebody looks. A language that alone cannot
# be merged (exit status 2) costs only that language.
l10n_now= l10n_failed=
group "Translations from upstream"
# Restoring the catalogs after a failure, or adding them for the commit, would take along whatever
# else is changed in them, so the step runs only on clean ones.
if [ -n "$(git status --porcelain -- locales)" ]; then
	echo "::error::locales has uncommitted changes, so translations are not merged"
	git status --short -- locales
	l10n_failed=1
else
	rc=0
	node "$TMP/l10n-sync.mjs" --upstream limusic/dev --rebrand "$TMP/rebrand.pl" \
		--skip "$TMP/upstream-skip.txt" --message "$TMP/l10n-msg" --summary "$TMP/l10n-summary.md" || rc=$?
	case $rc in
	0 | 2)
		if ! git diff --quiet -- locales; then
			git add -- locales
			git commit --quiet --cleanup=verbatim --author="$PORT_AUTHOR" -F "$TMP/l10n-msg"
			l10n_now=1
			echo "Committed $(git rev-parse --short HEAD) $(git log -1 --format=%s)"
		fi
		[ "$rc" = 0 ] || l10n_failed=1
		;;
	*)
		echo "::error::Merging upstream's translations failed (see above); this run brings none"
		git checkout -- locales
		l10n_failed=1
		;;
	esac
fi
endgroup

ahead=$(git rev-list --count "origin/$BASE..HEAD")
echo "Picked ${#picked_now[@]} this run${l10n_now:+, merged translations}; $branch is $ahead commits ahead of $BASE; ${#conflicts[@]} conflicts, ${#not_applicable[@]} not applicable"

group "Open upstream bugs"
gh issue list -R "$UPSTREAM" --label bug --state open --limit 500 --json number,title,createdAt >"$TMP/bugs.json"
bug_count=$(jq length "$TMP/bugs.json")
# Bugs a pick here already addresses, though upstream keeps them open until a release: a picked
# commit's "Closes #N" or "Refs #N", or what upstream_refs writes ("Upstream issue: limusic N",
# and "Upstream: SimoHypers/limusic#N" from before), names upstream's issue N. As
# {"N": "<our short sha>"}.
fixed_here=$(git log -z --format='%h %B' HEAD "origin/$BASE" ^limusic/dev ^limusic/master |
	perl -0ne 'next unless /^\(cherry picked from commit /m; my ($h) = /^(\S+)/;
		print "$1 $h\n" while /\b(?:(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?|refs?):?\s+#|upstream:\s*[\w.-]+\/[\w.-]+#|upstream issue:\s*limusic\s+)(\d+)/gi' |
	jq -Rn '[inputs | split(" ") | {(.[0]): .[1]}] | add // {}')
# redirect.github.com rather than github.com: a github.com link from here would put a "mentioned
# this issue" line on every one of upstream's issues. GitHub keeps this host for exactly that.
jq -r --arg u "$UPSTREAM" --argjson fixed "$fixed_here" 'sort_by(.createdAt) | reverse | .[] |
	"- [#\(.number)](https://redirect.github.com/\($u)/issues/\(.number)) \(.title | gsub("[\r\n]"; " ") | gsub("(?<c>[@#])"; "\(.c)​")) (opened \(.createdAt[:10]))\($fixed[.number | tostring] // "" | if . == "" then "" else ", named by the pick \(.) here" end)"' \
	"$TMP/bugs.json" >"$TMP/bugs.md"
cat "$TMP/bugs.md"
endgroup

summary() {
	echo "## Upstream sync$([ "$DRY_RUN" = true ] && echo ' (dry run)')"
	echo
	echo "- Branch \`$branch\`: ${#picked_now[@]} fixes picked this run, $ahead commits ahead of \`$BASE\`"
	echo "- Translations: $(l10n_state)"
	[ ! -s "$TMP/l10n-summary.md" ] || cat "$TMP/l10n-summary.md"
	echo "- Conflicts: ${#conflicts[@]}; not applicable: ${#not_applicable[@]}; open upstream bugs: $bug_count"
	[ -n "${pr_url:-}" ] && echo "- Pull request: $pr_url"
	[ -n "${issue_url:-}" ] && echo "- Tracking issue: $issue_url"
	return 0
}

if [ "$DRY_RUN" = true ]; then
	pr_body >"$TMP/pr.md"
	issue_body >"$TMP/issue.md"
	group "Pull request (not sent)"; echo "Title: $(pr_title)"; echo; cat "$TMP/pr.md"; endgroup
	group "Issue body (not sent)"; cat "$TMP/issue.md"; endgroup
	{
		summary
		printf '\n<details><summary>Pull request body</summary>\n\n'; cat "$TMP/pr.md"; printf '\n</details>\n'
		printf '\n<details><summary>Issue body</summary>\n\n'; cat "$TMP/issue.md"; printf '\n</details>\n'
	} >>"$SUMMARY"
	echo "Dry run: nothing pushed, no pull request or issue touched."
	exit "${l10n_failed:-0}"
fi

# --- Publish -------------------------------------------------------------------------------------

status=${l10n_failed:-0}

group "Label and tracking issue"
labels=$(gh label list -R "$REPO" --limit 500 --json name --jq '.[].name')
if ! grep -qx "$LABEL" <<<"$labels"; then
	gh label create "$LABEL" -R "$REPO" --color 5319e7 --description "From upstream Limusic, kept by upstream-sync.yml"
fi
issues=$(gh issue list -R "$REPO" --state all --limit 1000 --json number,title,state)
read -r issue_number issue_state < <(jq -r --arg t "$ISSUE_TITLE" '[.[] | select(.title == $t)] |
	sort_by(.state != "OPEN", .number) | first | select(.) | "\(.number) \(.state)"' <<<"$issues") || true
if [ -z "${issue_number:-}" ]; then
	issue_url=$(gh issue create -R "$REPO" --title "$ISSUE_TITLE" --label "$LABEL" --body "Filled in by upstream-sync.yml in a moment.")
	issue_number=${issue_url##*/} issue_state=OPEN
	echo "Opened $issue_url"
else
	issue_url="$SERVER/$REPO/issues/$issue_number"
	echo "Found $issue_url ($issue_state)"
fi
endgroup

pushed=
# A run that only merged translations pushes too, and opens the pull request below if none is open.
if [ ${#picked_now[@]} -gt 0 ] || [ -n "$l10n_now" ]; then
	group "Push $branch"
	git push origin "HEAD:refs/heads/$branch"
	pushed=1
	endgroup
fi

if [ "$ahead" -gt 0 ]; then
	group "Pull request"
	pr_body >"$TMP/pr.md"
	if [ -n "$pr_number" ]; then
		pr_now=$(gh pr view "$pr_number" -R "$REPO" --json title,body)
		edit=(--body-file "$TMP/pr.md")
		# A pull request opened for translations alone takes the fixes' title once fixes join it.
		# Only that title of the sync's own is changed; one a person chose stays.
		if [ "$(jq -r .title <<<"$pr_now")" = "$(l10n_title)" ] && [ "$(pr_title)" != "$(l10n_title)" ]; then
			edit+=(--title "$(pr_title)")
		fi
		if [ ${#edit[@]} = 2 ] && same_body "$TMP/pr.md" "$(jq -r .body <<<"$pr_now")"; then
			echo "$pr_url is up to date"
		else
			gh pr edit "$pr_number" -R "$REPO" "${edit[@]}" >/dev/null
			echo "Updated $pr_url"
		fi
	elif out=$(gh pr create -R "$REPO" --base "$BASE" --head "$branch" --title "$(pr_title)" \
		--label "$LABEL" --body-file "$TMP/pr.md" 2>&1); then
		pr_url=$(grep -o 'https://[^ ]*/pull/[0-9]*' <<<"$out" | tail -n1)
		pr_number=${pr_url##*/}
		echo "Opened $pr_url"
	else
		echo "$out"
		echo "::error::Could not open the pull request for $branch. If GitHub says Actions may not create pull requests, turn on Settings > Actions > General > 'Allow GitHub Actions to create and approve pull requests', or open it by hand: $SERVER/$REPO/compare/$BASE...$branch"
		status=1
	fi
	endgroup
fi

group "Update the tracking issue"
issue_body >"$TMP/issue.md"
if same_body "$TMP/issue.md" "$(gh issue view "$issue_number" -R "$REPO" --json body --jq .body)"; then
	echo "$issue_url is up to date"
else
	gh issue edit "$issue_number" -R "$REPO" --add-label "$LABEL" --body-file "$TMP/issue.md" >/dev/null
	echo "Updated $issue_url"
fi
# Closing it does not silence it for good: a new fix to port by hand opens it again.
if [ "$issue_state" != OPEN ] && [ ${#conflicts[@]} -gt 0 ]; then
	gh issue reopen "$issue_number" -R "$REPO"
fi
endgroup

if [ -n "$pushed" ]; then
	group "Dispatch checks on $branch"
	gh workflow run checks.yml -R "$REPO" --ref "$branch"
	echo "Dispatched checks.yml: $SERVER/$REPO/actions/workflows/checks.yml?query=branch%3A$branch"
	endgroup
fi

summary >>"$SUMMARY"
exit "$status"

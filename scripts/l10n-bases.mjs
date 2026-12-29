// Where a translation merge starts: which upstream commits Topify's catalog values may have come
// from. scripts/l10n-sync.mjs reads it; ui/src/lib/l10n-bases.check.mjs tests it on a throwaway
// repository. Takes a `git(...args)` that returns git's output, so it never assumes a directory.

export const SUBJECT = 'chore(l10n): update translations from upstream';
const SHA = /^[0-9a-f]{40}$/;

/**
 * Reads the history reachable from `head` and returns:
 *
 *   current   the upstream commit the last merge took translations at: the newest
 *             `Limusic-L10n-Base` trailer on a commit whose subject is exactly SUBJECT, or the
 *             `Limusic-Base` of the import, the root commit, before there is one. Only a real merge
 *             commit and the root count, so a picked upstream message or a commit that merely
 *             mentions a trailer moves nothing.
 *   past      every upstream commit whose catalogs Topify's values may still equal: every merge's
 *             base, the import's, and the upstream commits that picks touching the catalogs name
 *             in `(cherry picked from commit ...)` trailers, since a fix can bring a value too.
 *   warnings  what the caller should show, such as a base that upstream's history lost.
 *
 * A base that is not here (upstream force-pushed it away) is left out, and when it is the newest
 * the previous one takes its place, with a warning, rather than failing every run from then on.
 */
export function findBases(git, head = 'HEAD') {
	const exists = (sha) => {
		try {
			git('rev-parse', '-q', '--verify', `${sha}^{commit}`);
			return true;
		} catch {
			return false;
		}
	};
	const merges = git(
		'log', '-E', '--all-match',
		'--grep=^chore\\(l10n\\): update translations from upstream$',
		'--grep=^Limusic-L10n-Base: [0-9a-f]{40}$',
		'--format=%H%x09%s%x09%(trailers:key=Limusic-L10n-Base,valueonly,separator=%x20)',
		head
	)
		.split('\n')
		.map((line) => line.split('\t'))
		.filter(([, subject, up]) => subject === SUBJECT && SHA.test(up ?? ''))
		.map(([commit, , up]) => ({ commit, up }));
	// The import is Topify's root commit. Only a root counts, so a picked upstream message that
	// happens to carry a Limusic-Base trailer cannot replace it.
	const limusicBase = git(
		'log', '--max-parents=0', '-E', '--grep=^Limusic-Base: [0-9a-f]{40}$',
		'--format=%(trailers:key=Limusic-Base,valueonly,separator=%x20)',
		head
	)
		.split('\n')
		.find((value) => SHA.test(value));
	if (!limusicBase || !exists(limusicBase)) {
		throw new Error(`${head} has no Limusic-Base trailer naming a fetched upstream commit; run git fetch limusic`);
	}

	const reachable = merges.filter(({ up }) => exists(up));
	const warnings = [];
	if (merges.length > 0 && reachable[0] !== merges[0]) {
		const instead = reachable[0] ? reachable[0].up : `the import's Limusic-Base ${limusicBase}`;
		warnings.push(
			`Limusic-L10n-Base ${merges[0].up} on ${merges[0].commit.slice(0, 8)} is not in upstream's history ` +
				`any more (a force-push?), so translations start from ${instead}; see scripts/l10n-sync.mjs on recovering`
		);
	}
	const picked = [...git('log', '--full-history', '--format=%B', head, '--', 'locales/', 'ui/src/lib/locales/')
		.matchAll(/^\(cherry picked from commit ([0-9a-f]{40})\)$/gm)].map((m) => m[1]);
	return {
		current: reachable[0]?.up ?? limusicBase,
		past: [...new Set([limusicBase, ...reachable.map(({ up }) => up), ...picked.filter(exists)])],
		warnings
	};
}

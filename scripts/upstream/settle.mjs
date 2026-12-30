// Settles the merge conflicts that need no judgement: version numbers, lockfiles, translations and
// decision logs, in both apps. Everything else, code above all, is left with its markers for Claude.
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { mergeLocaleText, skipsFor } from '../l10n-merge.mjs';
import { runner } from './merge.mjs';

const CONFLICT = /^<{7} .*\n([\s\S]*?)^={7}\n([\s\S]*?)^>{7} .*\n?/gm;
const VERSION_LINE = /^version(-name)? *= *"[^"]+"\n$/;
const MANIFEST = /^(Cargo|libs\.versions)\.toml$/;
const STRINGS = /\/values(-[^/]+)?\/strings\.xml$/;
const STRING_LINE = /^\s*<string name="([^"]+)"[^>]*>.*<\/string>\s*$/;
const ENGLISH = 'locales/en.json';
/** Topify's own workflows and bots. A workflow's token may not push changes to them either. */
const OURS = '.github';

const isLocale = (path) => /^locales\/[^/]+\.json$/.test(path) && path !== ENGLISH;

/** The settled text of one conflicted file, or null when it takes judgement. */
export function settleText(path, { merged, base, theirs, ours, en, upEn, skip }) {
	if (basename(path) === 'Cargo.lock') return ours;
	if (STRINGS.test(path)) return settleStrings(merged);
	if (MANIFEST.test(basename(path))) {
		const hunks = [...merged.matchAll(CONFLICT)];
		const onlyVersions = hunks.every(([, a, b]) => VERSION_LINE.test(a) && VERSION_LINE.test(b));
		return onlyVersions ? merged.replace(CONFLICT, (_, a) => a) : null;
	}
	if (/^native\/[A-Z]+\.md$/.test(path)) return merged.replace(CONFLICT, (_, a, b) => `${a}\n${b}`);
	if (isLocale(path)) return mergeLocaleText({ en, upEn, bases: [base], up: theirs, ours, skip }).text;
	return null;
}

/** Topify's strings, plus upstream's that Topify has under no such name. One line, one string. */
function settleStrings(merged) {
	const hunks = [...merged.matchAll(CONFLICT)];
	const lines = (text) => text.split('\n').filter(Boolean);
	if (!hunks.every(([, a, b]) => [...lines(a), ...lines(b)].every((line) => STRING_LINE.test(line)))) return null;
	const nameOf = (line) => STRING_LINE.exec(line)?.[1];
	const outside = merged.replace(CONFLICT, (_, a) => a);
	const taken = new Set(outside.split('\n').map(nameOf).filter(Boolean));
	return merged.replace(CONFLICT, (_, a, b) => {
		const added = lines(b).filter((line) => !taken.has(nameOf(line)));
		added.forEach((line) => taken.add(nameOf(line)));
		return a + added.map((line) => `${line}\n`).join('');
	});
}

/** The merged tree with the settled files in it, and what is left. */
export function settle({ repo, tree, conflicts, sides, skips = [] }) {
	const work = mkdtempSync(join(tmpdir(), 'settle-'));
	try {
		const git = runner(repo, { GIT_INDEX_FILE: join(work, 'index') });
		const show = (ref, path) => git(['show', `${ref}:${path}`]);
		git(['read-tree', tree]);
		const settled = [];
		const forClaude = [];
		if (git(['ls-files', OURS])) git(['rm', '-rqf', '--cached', OURS]);
		if (git(['ls-tree', sides.ours, OURS])) git(['read-tree', `--prefix=${OURS}/`, `${sides.ours}:${OURS}`]);
		for (const conflict of conflicts.filter(({ path }) => !path.startsWith(`${OURS}/`))) {
			const { path, kind } = conflict;
			// A language Topify does not ship stays out, however upstream changed it.
			if (kind === 'modify/delete' && STRINGS.test(path) && !git(['ls-tree', '--name-only', sides.ours, path])) {
				git(['update-index', '--force-remove', path]);
				settled.push(path);
				continue;
			}
			const text = kind === 'content' ? settleText(path, contents(show, tree, sides, path, skips)) : null;
			if (text === null) {
				forClaude.push(conflict);
				continue;
			}
			const blob = git(['hash-object', '-w', '--stdin'], { input: text }).trim();
			git(['update-index', '--cacheinfo', `100644,${blob},${path}`]);
			settled.push(path);
		}
		return { tree: git(['write-tree']).trim(), settled, forClaude };
	} finally {
		rmSync(work, { recursive: true, force: true, maxRetries: 5 });
	}
}

function contents(show, tree, sides, path, skips) {
	const files = { merged: show(tree, path), ours: show(sides.ours, path) };
	if (!isLocale(path)) return files;
	return {
		...files,
		base: show(sides.base, path),
		theirs: show(sides.theirs, path),
		en: show(tree, ENGLISH),
		upEn: show(sides.theirs, ENGLISH),
		skip: skipsFor(skips, basename(path, '.json'))
	};
}

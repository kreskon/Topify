// Settles the merge conflicts that need no judgement: version numbers, lockfiles, translations and
// decision logs. Everything else, code above all, is left with its markers for Claude.
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { mergeLocaleText, skipsFor } from '../l10n-merge.mjs';
import { runner } from './merge.mjs';

const CONFLICT = /^<{7} .*\n([\s\S]*?)^={7}\n([\s\S]*?)^>{7} .*\n?/gm;
const VERSION_LINE = /^version = "[^"]+"\n$/;
const ENGLISH = 'locales/en.json';

const isLocale = (path) => /^locales\/[^/]+\.json$/.test(path) && path !== ENGLISH;

/** The settled text of one conflicted file, or null when it takes judgement. */
export function settleText(path, { merged, base, theirs, ours, en, upEn, skip }) {
	if (basename(path) === 'Cargo.lock') return ours;
	if (basename(path) === 'Cargo.toml') {
		const hunks = [...merged.matchAll(CONFLICT)];
		const onlyVersions = hunks.every(([, a, b]) => VERSION_LINE.test(a) && VERSION_LINE.test(b));
		return onlyVersions ? merged.replace(CONFLICT, (_, a) => a) : null;
	}
	if (/^native\/[A-Z]+\.md$/.test(path)) return merged.replace(CONFLICT, (_, a, b) => `${a}\n${b}`);
	if (isLocale(path)) return mergeLocaleText({ en, upEn, bases: [base], up: theirs, ours, skip }).text;
	return null;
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
		for (const conflict of conflicts) {
			const { path, kind } = conflict;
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

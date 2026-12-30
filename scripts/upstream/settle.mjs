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
const STRING_ELEMENT = /^[ \t]*<(string|plurals|string-array) [^>]*>[\s\S]*?<\/\1>[ \t]*\n/gm;
const COMMENT = /<!--[\s\S]*?-->/g;
const IMPORT = /^import [\w.*` ]+$/;
const LANGUAGES = /^\s*localeFilters \+= .*\n$/;
const TEST_FOLDER = /(^|\/)(tests?|\w+Test)\//;
const ENGLISH = 'locales/en.json';
/** Topify's own workflows and bots. A workflow's token may not push changes to them either. */
const OURS = '.github';

const isLocale = (path) => /^locales\/[^/]+\.json$/.test(path) && path !== ENGLISH;

/** The settled text of one conflicted file, or null when it takes judgement. */
export function settleText(path, { merged, base, theirs, ours, en, upEn, skip }) {
	if (basename(path) === 'Cargo.lock') return ours;
	if (STRINGS.test(path)) return settleStrings(merged, ours);
	if (path.endsWith('.kt')) return settleImports(merged);
	// The languages are the ones Topify has.
	if (basename(path) === 'locale_config.xml') return ours;
	if (basename(path) === 'build.gradle.kts') {
		const onlyLanguages = [...merged.matchAll(CONFLICT)].every(([, a, b]) => LANGUAGES.test(a) && LANGUAGES.test(b));
		return onlyLanguages ? merged.replace(CONFLICT, (_, a) => a) : null;
	}
	if (MANIFEST.test(basename(path))) {
		const hunks = [...merged.matchAll(CONFLICT)];
		const onlyVersions = hunks.every(([, a, b]) => VERSION_LINE.test(a) && VERSION_LINE.test(b));
		return onlyVersions ? merged.replace(CONFLICT, (_, a) => a) : null;
	}
	if (/^native\/[A-Z]+\.md$/.test(path)) return merged.replace(CONFLICT, (_, a, b) => `${a}\n${b}`);
	if (isLocale(path)) return mergeLocaleText({ en, upEn, bases: [base], up: theirs, ours, skip }).text;
	return null;
}

const nameOf = (element) => /name="([^"]+)"/.exec(element)?.[1];

/** Topify's strings and plurals, plus upstream's that Topify has under no such name. */
function settleStrings(merged, ours = '') {
	const hunks = [...merged.matchAll(CONFLICT)];
	if (!hunks.every(([, a, b]) => [a, b].every((side) => !side.replace(STRING_ELEMENT, '').replace(COMMENT, '').trim()))) return null;
	const elements = (text) => text.match(STRING_ELEMENT) ?? [];
	const taken = new Set(elements(merged.replace(CONFLICT, (_, a) => a)).map(nameOf));
	const joined = merged.replace(CONFLICT, (_, a, b) => {
		const added = elements(b).filter((element) => !taken.has(nameOf(element)));
		added.forEach((element) => taken.add(nameOf(element)));
		return a + added.join('');
	});
	// A name twice does not build: the copy that is not Topify's goes.
	const own = new Set(elements(ours));
	const counts = Map.groupBy(elements(joined), nameOf);
	const seen = new Set();
	return joined.replace(STRING_ELEMENT, (element) => {
		const copies = counts.get(nameOf(element));
		if (copies.length === 1) return element;
		const keep = copies.find((copy) => own.has(copy)) ?? copies[0];
		if (element !== keep || seen.has(nameOf(element))) return '';
		seen.add(nameOf(element));
		return element;
	});
}

/** Both sides' imports. One of upstream's whose class nothing here uses may be of something Topify removed. */
function settleImports(merged) {
	const lines = (text) => text.split('\n').filter((line) => line.trim());
	const hunks = [...merged.matchAll(CONFLICT)];
	if (!hunks.every(([, a, b]) => [...lines(a), ...lines(b)].every((line) => IMPORT.test(line)))) return null;
	const outside = lines(merged.replace(CONFLICT, (_, a) => a));
	const taken = new Set(outside);
	const body = outside.filter((line) => !IMPORT.test(line)).join('\n');
	const isUsed = (line) => {
		const name = /(\w+)\s*$/.exec(line)?.[1] ?? '';
		return !/^[A-Z]/.test(name) || new RegExp(`\\b${name}\\b`).test(body);
	};
	return merged.replace(CONFLICT, (_, a, b) => {
		const added = lines(b).filter((line) => !taken.has(line) && isUsed(line));
		added.forEach((line) => taken.add(line));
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
			// A language Topify does not ship stays out, however upstream changed it. So does a test it removed.
			if (kind === 'modify/delete' && (STRINGS.test(path) || TEST_FOLDER.test(path)) && !git(['ls-tree', '--name-only', sides.ours, path])) {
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

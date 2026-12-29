// Brings upstream Limusic's translations into Topify's catalogs, key by key. upstream-sync.sh runs
// it on the sync branch after the fix picks and commits what it changed. By hand, from the repo
// root on a clean tree, after `git fetch limusic`:
//
//     node scripts/l10n-sync.mjs [--upstream limusic/dev] [--rebrand scripts/rebrand.pl]
//         [--skip .github/upstream-skip.txt] [--message <file>] [--summary <file>]
//
// WHY NOT CHERRY-PICK: upstream's translations arrive as `chore(l10n): update <Language>
// translation` commits from Weblate, and most of them conflict here: Topify's catalogs were
// rebranded, lost the strings of what Topify removed, and have keys and wording of their own. So
// every catalog but en.json that both sides have is merged by l10n-merge.mjs (its header has the
// rules) from upstream's catalog at --upstream, upstream's en.json there, the catalog at every past
// base (l10n-bases.mjs says which) and the working tree's. Upstream's all go through rebrand.pl
// first, as a fix pick's files do, so that "Limusic" in a translation compares equal to "Topify"
// in ours; each distinct version of a file is read and rebranded once, however many bases share
// it. en.json is never written: it says which keys exist, and a key comes in once a port adds it.
//
// THE MOVING BASE: the commit carrying a merge has the subject in l10n-bases.mjs and ends with a
// `Limusic-L10n-Base: <upstream sha>` trailer (the --message file has both). Later runs read every
// such trailer reachable from HEAD: all of them are past bases, and the newest is where the commit
// message's range starts. HEAD rather than dev, so a second run on an open sync branch counts the
// first one's merge.
//
// KEEPING A TRANSLATION OUT: an `l10n <lang|*> <key.path>  # reason` line in the skip list (--skip,
// .github/upstream-skip.txt by default) makes the merge leave that key, or group, alone in that
// language, or in every one for `*`. It is how a maintainer turns down an upstream translation,
// keeps Topify's wording where it once matched upstream's, or keeps "" to show English: the merge
// cannot tell those from values nobody touched, and would put upstream's back on every run.
//
// FOLLOW-UP, NOT DONE: past bases only grow, one per merge, and each distinct catalog version
// among them is read and rebranded on every run. At around 400 bases that is some 38 s and
// 238 MB. When it starts to matter, bound it: for instance keep only the distinct values per key
// across past bases, cached in a file keyed by the newest base.
//
// IF UPSTREAM REWRITES ITS HISTORY and a base is no longer in it, the run warns and goes on from
// the previous base, so the sync keeps working; values taken at the lost base may then be held as
// Topify's own. To recover, find the commit in upstream's new history whose catalogs match and
// commit an empty marker on dev, which makes it a reachable base and stops the warning:
//
//     git commit --allow-empty -m "chore(l10n): update translations from upstream" \
//         -m "Limusic-L10n-Base: <that commit's full sha>"
//
// OUTPUT: writes only the catalogs that change and prints a line per language; --message gets the
// commit message when anything changed, --summary a Markdown list for the run's summary. A
// language whose catalog cannot be merged (broken JSON, a byte order mark, a layout rewriting would
// change) is skipped and named while the others go through, and the exit status is 2. Any other
// failure writes nothing and exits 1.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { SUBJECT, findBases } from './l10n-bases.mjs';
import { mergeLocaleText, parseSkips, skipsFor } from './l10n-merge.mjs';

const LOCALES = 'locales';
// Where the catalogs lay before Limusic 2.1; the past bases still have them there.
const OLD_LOCALES = 'ui/src/lib/locales';
const SOURCE = 'en.json';
// Weblate's language codes (es, pt_BR, zh_Hans). A name read from upstream's tree goes into paths
// and messages, so anything else is not taken for a catalog.
const CATALOG = /^[A-Za-z_]+\.json$/;

const { values: opts } = parseArgs({
	options: {
		upstream: { type: 'string', default: 'limusic/dev' },
		rebrand: { type: 'string', default: 'scripts/rebrand.pl' },
		skip: { type: 'string', default: '.github/upstream-skip.txt' },
		message: { type: 'string' },
		summary: { type: 'string' }
	}
});
const rebrand = resolve(opts.rebrand);
const git = (...args) => execFileSync('git', args, { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 });
const short = (sha) => sha.slice(0, 8);
/** On one line, so that nothing read from a file can start a workflow command in the log. */
const oneLine = (text) => String(text).replace(/\s+/g, ' ');
/** A translator's name as Weblate gave it, cut to what cannot be Markdown or HTML. */
const safeName = (name) => name.replace(/[^\p{L}\p{M}\p{N} ._'-]/gu, '').replace(/\s+/g, ' ').trim();

/** The catalogs at `rev` as file name -> blob SHA, and the `.json` names that are not catalogs. */
function catalogsAt(rev) {
	const at = [LOCALES, OLD_LOCALES].find((dir) => git('ls-tree', rev, '--', `${dir}/`) !== '') ?? LOCALES;
	const blobs = new Map();
	const odd = [];
	for (const line of git('ls-tree', rev, '--', `${at}/`).split('\n')) {
		const m = /^\d+ blob ([0-9a-f]{40})\t(.*)$/.exec(line);
		if (!m || !m[2].endsWith('.json')) continue;
		const name = m[2].slice(at.length + 1);
		if (CATALOG.test(name)) blobs.set(name, m[1]);
		else odd.push(name);
	}
	return { blobs, odd };
}

/** The rebranded text of every blob in `sets` (maps of file name -> blob), each read once. */
function rebranded(sets) {
	const texts = new Map();
	const scratch = mkdtempSync(join(tmpdir(), 'l10n-sync-'));
	try {
		sets.forEach((blobs, i) => {
			const fresh = [...blobs].filter(([, blob]) => !texts.has(blob));
			if (fresh.length === 0) return;
			const dir = join(scratch, String(i));
			const paths = fresh.map(([name]) => `${LOCALES}/${name}`);
			mkdirSync(join(dir, LOCALES), { recursive: true });
			fresh.forEach(([, blob], k) => writeFileSync(join(dir, paths[k]), git('cat-file', 'blob', blob)));
			// The same repo-relative paths fixup_head hands it: rebrand.pl tells app code by its path.
			execFileSync('perl', [rebrand, ...paths], { cwd: dir, stdio: 'inherit' });
			fresh.forEach(([, blob], k) => texts.set(blob, readFileSync(join(dir, paths[k]), 'utf8')));
		});
	} finally {
		rmSync(scratch, { recursive: true, force: true });
	}
	return texts;
}

/** Who changed `file` upstream between the two commits, newest first, each once. */
function authors(file, from, to) {
	const names = git('log', '--format=%an', `${from}..${to}`, '--', `${LOCALES}/${file}`, `${OLD_LOCALES}/${file}`).split('\n');
	return [...new Set(names.map(safeName).filter(Boolean))];
}

/** "`key` (es, it)" for every key held back in some language, in the order first met. */
function heldBackLines(results) {
	const byKey = new Map();
	for (const { lang, heldBack } of results) {
		for (const key of heldBack) byKey.set(key, [...(byKey.get(key) ?? []), lang]);
	}
	return [...byKey].map(([key, langs]) => `\`${key}\` (${langs.join(', ')})`);
}

const counts = ({ lang, added, updated }) => `${lang}: ${added.length} added, ${updated.length} updated`;

function commitMessage(base, up, changes, heldBack) {
	return [
		SUBJECT,
		'',
		`Upstream Limusic's catalogs from ${short(base)} to ${short(up)}, merged key by`,
		'key by scripts/l10n-sync.mjs rather than cherry-picked: a value came in',
		"where Topify's en.json has the key with upstream's English and Topify's",
		"value was one upstream had shipped, so Topify's own keys and wording",
		'stay. Per language, the keys added and updated and who changed that',
		'catalog upstream in the range, named rather than credited as co-authors,',
		"as a pick's Original author line does; then the keys held back:",
		'',
		...changes.map((change) => {
			const by = authors(`${change.lang}.json`, base, up);
			return `- ${counts(change)}${by.length > 0 ? ` (${by.join(', ')})` : ''}`;
		}),
		...heldBack.map((line) => `- held back, upstream English differs: ${line}`),
		'',
		`Limusic-L10n-Base: ${up}`,
		''
	].join('\n');
}

/** Lines to go under the run summary's "Translations" item. */
function summary(changes, heldBack, failed) {
	return [
		...changes.map((change) => `  - ${counts(change)}`),
		...heldBack.map((line) => `  - held back, upstream English differs: ${line}`),
		...(failed.length > 0 ? [`  - not merged, see the log: ${failed.map(({ lang }) => lang).join(', ')}`] : [])
	]
		.map((line) => `${line}\n`)
		.join('');
}

function main() {
	const root = git('rev-parse', '--show-toplevel').trim();
	const { current, past, warnings } = findBases(git);
	for (const warning of warnings) console.log(`::warning::${oneLine(warning)}`);
	const up = git('rev-parse', '--verify', `${opts.upstream}^{commit}`).trim();
	const upstream = catalogsAt(up);
	for (const name of upstream.odd) console.log(`Skipping ${JSON.stringify(name)} upstream: not a catalog name`);
	if (!upstream.blobs.has(SOURCE)) throw new Error(`${opts.upstream} has no ${LOCALES}/${SOURCE}`);
	const pasts = past.map((rev) => catalogsAt(rev).blobs);
	const texts = rebranded([upstream.blobs, ...pasts]);
	console.log(`Translations from upstream ${short(current)}..${short(up)} (${opts.upstream}), ` +
		`${past.length} past bases, ${texts.size} catalog versions`);

	const skips = parseSkips(readFileSync(resolve(opts.skip), 'utf8'));
	if (skips.length > 0) console.log(`${skips.length} translations kept out by ${opts.skip}`);
	const en = readFileSync(join(root, LOCALES, SOURCE), 'utf8');
	const upEn = texts.get(upstream.blobs.get(SOURCE));
	const files = [...upstream.blobs.keys()]
		.filter((file) => file !== SOURCE && existsSync(join(root, LOCALES, file)))
		.sort();
	// Every catalog is merged before any is written: one that fails is left out, not half done.
	const results = files.map((file) => {
		const lang = file.replace(/\.json$/, '');
		const path = join(root, LOCALES, file);
		try {
			const ours = readFileSync(path, 'utf8');
			const bases = [...new Set(pasts.map((blobs) => blobs.get(file)).filter(Boolean))].map((blob) => texts.get(blob));
			const theirs = texts.get(upstream.blobs.get(file));
			const merged = mergeLocaleText({ en, upEn, bases, up: theirs, ours, skip: skipsFor(skips, lang) });
			return { lang, path, changed: merged.text !== ours, ...merged };
		} catch (e) {
			return { lang, error: oneLine(e.message) };
		}
	});
	const failed = results.filter((result) => result.error !== undefined);
	const merged = results.filter((result) => result.error === undefined);
	const changes = merged.filter((result) => result.changed);
	const heldBack = heldBackLines(merged);

	for (const change of changes) {
		writeFileSync(change.path, change.text);
		console.log(counts(change));
	}
	for (const line of heldBack) console.log(`Held back, upstream English differs: ${line}`);
	for (const { lang, error } of failed) console.log(`::error file=${LOCALES}/${lang}.json::${lang} not merged: ${error}`);
	console.log(changes.length > 0
		? `${changes.length} of ${files.length} catalogs changed`
		: `No translation changes in ${files.length} catalogs`);
	if (opts.summary) writeFileSync(resolve(opts.summary), summary(changes, heldBack, failed));
	if (opts.message && changes.length > 0) writeFileSync(resolve(opts.message), commitMessage(current, up, changes, heldBack));
	if (failed.length > 0) process.exitCode = 2;
}

try {
	main();
} catch (e) {
	console.error(`l10n-sync: ${oneLine(e.message)}`);
	process.exitCode = 1;
}

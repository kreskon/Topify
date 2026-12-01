// Brings upstream Limusic's translations into Topify's catalogs, key by key. upstream-sync.sh runs
// it on the sync branch after the fix picks and commits what it changed. By hand, from the repo
// root on a clean tree, after `git fetch limusic`:
//
//     node scripts/l10n-sync.mjs [--upstream limusic/dev] [--rebrand scripts/rebrand.pl] [--message <file>]
//
// WHY NOT CHERRY-PICK: upstream's translations arrive as `chore(l10n): update <Language>
// translation` commits from Weblate, and most of them conflict here: Topify's catalogs were
// rebranded, lost the strings of what Topify removed, and have keys and wording of their own. So
// every catalog but en.json that both sides have is merged by l10n-merge.mjs (its header has the
// rules) from upstream's version at the base, upstream's version at --upstream, and the working
// tree's. Upstream's two go through rebrand.pl first, as a fix pick's files do, so that "Limusic"
// in a translation compares equal to "Topify" in ours. en.json is never written: it says which
// keys exist, and a key comes in once a port adds it there.
//
// THE MOVING BASE: the commit carrying a merge ends with a `Limusic-L10n-Base: <upstream sha>`
// trailer (the --message file has it), and the next run starts from the newest such trailer
// reachable from HEAD, or from the import commit's `Limusic-Base` before there is one. HEAD rather
// than dev, so a second run on an open sync branch starts where the first left off. Without a
// moving base, a value updated once would differ from the import's forever, look like Topify's
// own wording, and never be updated again.
//
// Writes only the catalogs that change, all or none, and prints one line per language. With
// --message <file>, the commit message goes there when anything changed.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { mergeLocaleText } from './l10n-merge.mjs';

const LOCALES = 'ui/src/lib/locales';
const SOURCE = 'en.json';

const { values: opts } = parseArgs({
	options: {
		upstream: { type: 'string', default: 'limusic/dev' },
		rebrand: { type: 'string', default: 'scripts/rebrand.pl' },
		message: { type: 'string' }
	}
});
const rebrand = resolve(opts.rebrand);
const git = (...args) => execFileSync('git', args, { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 });
const root = git('rev-parse', '--show-toplevel').trim();

/** The upstream commit named by the newest `<key>: <sha>` trailer reachable from HEAD. */
function newestTrailer(key) {
	const message = git('log', '-n1', `--grep=^${key}: `, '--format=%B', 'HEAD');
	return [...message.matchAll(new RegExp(`^${key}: ([0-9a-f]{40})$`, 'gm'))].at(-1)?.[1];
}

/** The catalogs' file names in `rev`. */
function catalogsAt(rev) {
	return git('ls-tree', '--name-only', rev, '--', `${LOCALES}/`)
		.split('\n')
		.filter((path) => path.endsWith('.json'))
		.map((path) => path.slice(LOCALES.length + 1));
}

/** Upstream's catalogs `files` at `rev`, rebranded, by file name. */
function rebranded(rev, files, scratch) {
	const dir = join(scratch, rev);
	mkdirSync(join(dir, LOCALES), { recursive: true });
	const paths = files.map((file) => `${LOCALES}/${file}`);
	for (const path of paths) writeFileSync(join(dir, path), git('show', `${rev}:${path}`));
	// The same repo-relative paths fixup_head hands it: rebrand.pl tells app code by its path.
	if (paths.length > 0) execFileSync('perl', [rebrand, ...paths], { cwd: dir, stdio: 'inherit' });
	return new Map(files.map((file) => [file, readFileSync(join(dir, LOCALES, file), 'utf8')]));
}

/** Who changed `file` upstream between the two commits, newest first, each once. */
function authors(file, from, to) {
	const names = git('log', '--format=%an', `${from}..${to}`, '--', `${LOCALES}/${file}`).split('\n');
	return [...new Set(names.filter(Boolean))];
}

function commitMessage(base, up, changes) {
	const lines = changes.map(({ lang, added, updated, by }) =>
		`- ${lang}: ${added} added, ${updated} updated${by.length ? ` (${by.join(', ')})` : ''}`);
	return [
		'chore(l10n): update translations from upstream',
		'',
		`Upstream Limusic's catalogs from ${base.slice(0, 8)} to ${up.slice(0, 8)}, merged key by`,
		'key by scripts/l10n-sync.mjs rather than cherry-picked: a value came in',
		'where Topify\'s en.json has the key and Topify\'s value was still',
		'upstream\'s from last time, so Topify\'s own keys and wording stay. Per',
		'language, the keys added and updated and who changed that catalog',
		'upstream in the range, named rather than credited as co-authors, as a',
		'pick\'s Original author line does:',
		'',
		...lines,
		'',
		`Limusic-L10n-Base: ${up}`,
		''
	].join('\n');
}

function main() {
	const base = newestTrailer('Limusic-L10n-Base') ?? newestTrailer('Limusic-Base');
	if (!base) throw new Error('HEAD has neither a Limusic-L10n-Base nor a Limusic-Base trailer');
	try {
		git('cat-file', '-e', `${base}^{commit}`);
	} catch {
		throw new Error(`the base ${base} is not here; run git fetch limusic`);
	}
	const up = git('rev-parse', '--verify', `${opts.upstream}^{commit}`).trim();
	console.log(`Translations from upstream ${base.slice(0, 8)}..${up.slice(0, 8)} (${opts.upstream})`);

	const files = catalogsAt(up).filter((file) => file !== SOURCE && existsSync(join(root, LOCALES, file)));
	const atBase = new Set(catalogsAt(base));
	const scratch = mkdtempSync(join(tmpdir(), 'l10n-sync-'));
	let theirs, was;
	try {
		was = rebranded(base, files.filter((file) => atBase.has(file)), scratch);
		theirs = rebranded(up, files, scratch);
	} finally {
		rmSync(scratch, { recursive: true, force: true });
	}

	const en = readFileSync(join(root, LOCALES, SOURCE), 'utf8');
	// Every catalog is merged before any is written, so a failure leaves the tree as it was.
	const changes = files.flatMap((file) => {
		const path = join(root, LOCALES, file);
		const ours = readFileSync(path, 'utf8');
		let merged;
		try {
			merged = mergeLocaleText({ en, base: was.get(file), up: theirs.get(file), ours });
		} catch (e) {
			throw new Error(`${LOCALES}/${file}: ${e.message}`);
		}
		if (merged.text === ours) return [];
		const lang = file.replace(/\.json$/, '');
		return [{ path, text: merged.text, lang, added: merged.added.length, updated: merged.updated.length,
			by: authors(file, base, up) }];
	});
	for (const { path, text, lang, added, updated } of changes) {
		writeFileSync(path, text);
		console.log(`${lang}: ${added} added, ${updated} updated`);
	}
	if (changes.length === 0) {
		console.log(`No translation changes in ${files.length} catalogs`);
		return;
	}
	console.log(`${changes.length} of ${files.length} catalogs changed`);
	if (opts.message) writeFileSync(resolve(opts.message), commitMessage(base, up, changes));
}

try {
	main();
} catch (e) {
	console.error(`l10n-sync: ${e.message}`);
	process.exitCode = 1;
}

// Self-check (see run-checks.mjs) for where scripts/l10n-sync.mjs starts a translation merge
// (scripts/l10n-bases.mjs), on a throwaway git repository. The newest `Limusic-L10n-Base` trailer of a real merge commit is the
// base; every earlier one, the import's `Limusic-Base` and the upstream commits named by picks
// that touched the catalogs are past bases, whose values still count as upstream's. A picked
// message or a commit that merely mentions the trailer must not move the base, and a base gone
// from upstream's history (a force-push) must not stop the sync.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { SUBJECT, findBases } from '../../../scripts/l10n-bases.mjs';

const CATALOG = 'ui/src/lib/locales/es.json';

const dir = mkdtempSync(join(tmpdir(), 'l10n-bases-'));
const repo = join(dir, 'repo');
// As when run from a git hook, where git exports GIT_DIR and the like for the real repository:
// the fixture must not follow them. This one would be created if it did.
const callersGitDir = join(dir, 'callers.git');
process.env.GIT_DIR = callersGitDir;
// The fixture's commits are made with no global or system git configuration, so a developer's
// hooks, signing or line-ending settings cannot change what they are, and with none of the
// caller's GIT_* variables, which from a hook would point git at the real repository.
writeFileSync(join(dir, 'empty.gitconfig'), '');
const callersEnv = Object.fromEntries(Object.entries(process.env).filter(([name]) => !/^GIT_/i.test(name)));
let clock = 1_700_000_000;
function git(...args) {
	const at = `${clock++} +0000`;
	return execFileSync('git', args, {
		cwd: repo,
		encoding: 'utf8',
		env: {
			...callersEnv,
			GIT_CONFIG_GLOBAL: join(dir, 'empty.gitconfig'),
			GIT_CONFIG_NOSYSTEM: '1',
			GIT_AUTHOR_NAME: 'Fixture',
			GIT_AUTHOR_EMAIL: 'fixture@example.invalid',
			GIT_COMMITTER_NAME: 'Fixture',
			GIT_COMMITTER_EMAIL: 'fixture@example.invalid',
			GIT_AUTHOR_DATE: at,
			GIT_COMMITTER_DATE: at
		}
	});
}
/** Commits `message`, touching `file` if given, and returns the new commit's SHA. */
function commit(message, file) {
	if (file) {
		mkdirSync(dirname(join(repo, file)), { recursive: true });
		writeFileSync(join(repo, file), `${clock}\n`);
		git('add', file);
	}
	git('commit', '-q', '--allow-empty', '-m', message);
	return git('rev-parse', 'HEAD').trim();
}
const sorted = (list) => [...list].sort();

const failures = [];
function check(behaviour, fn) {
	try {
		fn();
	} catch (e) {
		failures.push(behaviour);
		console.error(`FAIL: ${behaviour}\n  ${String(e?.message ?? e).split('\n').join('\n  ')}`);
	}
}

try {
	mkdirSync(repo);
	git('init', '-q', '-b', 'upstream');
	const u0 = commit('upstream: import point', CATALOG);
	const u1 = commit('upstream: translations', CATALOG);
	const u2 = commit('upstream: a fix touching a catalog', CATALOG);
	const u3 = commit('upstream: a fix elsewhere', 'src/other.txt');
	const u4 = commit('upstream: more translations', CATALOG);
	git('switch', '-q', '--orphan', 'import');
	commit(`chore: import Limusic\n\nLimusic-Base: ${u0}`, 'README');
	git('switch', '-q', '-c', 'main');
	commit(`${SUBJECT}\n\n- es: 1 added, 0 updated\n\nLimusic-L10n-Base: ${u1}`, CATALOG);
	commit(`fix: picked\n\n(cherry picked from commit ${u2})`, CATALOG);
	commit(`fix: picked elsewhere\n\n(cherry picked from commit ${u3})`, 'src/other.txt');
	commit(`${SUBJECT}\n\n- es: 0 added, 1 updated\n\nLimusic-L10n-Base: ${u4}`, CATALOG);
	commit(`feat: a picked message carrying the trailer\n\nLimusic-L10n-Base: ${u3}`);
	commit(`fix: a message quoting the subject\n\n${SUBJECT}\n\nLimusic-L10n-Base: ${u3}`);
	commit(`${SUBJECT}\n\nLimusic-L10n-Base: ${u3}\n\nwhich this paragraph only mentions`);
	commit(`${SUBJECT}\n\nLimusic-L10n-Base: ${u3.slice(0, 12)}`);
	git('switch', '-q', '-c', 'lost');
	commit(`${SUBJECT}\n\nLimusic-L10n-Base: ${'f'.repeat(40)}`, CATALOG);
	git('switch', '-q', '-c', 'lost-only', 'import');
	commit(`${SUBJECT}\n\nLimusic-L10n-Base: ${'e'.repeat(40)}`, CATALOG);
	git('switch', '-q', '-c', 'stray-base', 'import');
	commit(`fix: a picked message that carries the trailer\n\nLimusic-Base: ${u3}`, CATALOG);

	check('the newest real merge is the base; earlier ones, the import and catalog picks are past bases', () => {
		const { current, past, warnings } = findBases(git, 'main');

		assert.equal(current, u4);
		assert.deepEqual(sorted(past), sorted([u0, u1, u2, u4]));
		assert.deepEqual(warnings, []);
	});

	check('before any merge the import Limusic-Base is the base', () => {
		const { current, past, warnings } = findBases(git, 'import');

		assert.deepEqual([current, past, warnings], [u0, [u0], []]);
	});

	check('the caller git variables, such as a hook GIT_DIR, do not reach the fixture', () => {
		assert.equal(existsSync(callersGitDir), false, 'nothing was written to the caller GIT_DIR');
		assert.equal(existsSync(join(repo, '.git')), true, 'the fixture has its own repository');
	});

	check('Limusic-Base comes from the root commit only, not a later one carrying the trailer', () => {
		const { current, past } = findBases(git, 'stray-base');

		assert.deepEqual([current, past], [u0, [u0]]);
	});

	check('a base gone from upstream history falls back to the previous one, with a warning', () => {
		const { current, past, warnings } = findBases(git, 'lost');

		assert.equal(current, u4);
		assert.deepEqual(sorted(past), sorted([u0, u1, u2, u4]));
		assert.equal(warnings.length, 1);
		assert.match(warnings[0], /ffffffff/);
	});

	check('with every merge base gone, the import Limusic-Base is the base, with a warning', () => {
		const { current, warnings } = findBases(git, 'lost-only');

		assert.equal(current, u0);
		assert.equal(warnings.length, 1);
		assert.match(warnings[0], /eeeeeeee/);
	});
} finally {
	rmSync(dir, { recursive: true, force: true });
}

if (failures.length > 0) throw new Error(`${failures.length} l10n base checks failed`);
console.log('ok');

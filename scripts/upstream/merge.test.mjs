import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';
import { test } from 'node:test';
import { mergeVersion, rebrandedCommit } from './merge.mjs';

const rebrandScript = resolve(import.meta.dirname, '../rebrand.pl');

/** A repository with one commit per map of path to content; null deletes the path. */
function repository(t, ...versions) {
	const repo = mkdtempSync(join(tmpdir(), 'merge-test-'));
	t.after(() => rmSync(repo, { recursive: true, force: true, maxRetries: 5 }));
	const git = (...args) => execFileSync('git', ['-C', repo, ...args], { encoding: 'buffer' });
	git('init', '-q');
	for (const [key, value] of [['user.name', 't'], ['user.email', 't@example.invalid'], ['core.autocrlf', 'false']])
		git('config', key, value);
	const commits = versions.map((files) => {
		for (const [path, content] of Object.entries(files)) {
			const file = join(repo, path);
			mkdirSync(dirname(file), { recursive: true });
			if (content === null) rmSync(file);
			else writeFileSync(file, content);
		}
		git('add', '-A');
		git('commit', '-qm', 'version');
		return git('rev-parse', 'HEAD').toString().trim();
	});
	return { repo, git, commits };
}

const LINES = 'one\ntwo\nthree\nfour\nfive\nsix\nseven\n';

test('merges changes to different places without a conflict', (t) => {
	const { repo, git, commits } = repository(
		t,
		{ 'a.rs': `// Limusic\n${LINES}` },
		{ 'a.rs': `// Limusic\n${LINES}eight\n` },
		{ 'a.rs': `// Topify\nONE\n${LINES.slice(4)}` }
	);
	const [base, theirs, ours] = commits;
	const { tree, conflicts } = mergeVersion({ repo, base, theirs, ours, rebrandScript });
	assert.deepEqual(conflicts, []);
	assert.equal(git('show', `${tree}:a.rs`).toString(), `// Topify\nONE\n${LINES.slice(4)}eight\n`);
});

test('reports the same line changed on both sides', (t) => {
	const { repo, commits } = repository(t, { 'a.rs': 'x\n' }, { 'a.rs': 'theirs\n' }, { 'a.rs': 'ours\n' });
	const [base, theirs, ours] = commits;
	const { conflicts } = mergeVersion({ repo, base, theirs, ours, rebrandScript });
	assert.deepEqual(conflicts, [{ path: 'a.rs', kind: 'content' }]);
});

test('reports a file Topify deleted and upstream changed', (t) => {
	const { repo, commits } = repository(
		t,
		{ 'gone.rs': LINES, 'keep.rs': 'k\n' },
		{ 'gone.rs': `${LINES}more\n` },
		{ 'gone.rs': null }
	);
	const [base, theirs, ours] = commits;
	const { conflicts } = mergeVersion({ repo, base, theirs, ours, rebrandScript });
	assert.deepEqual(conflicts, [{ path: 'gone.rs', kind: 'modify/delete' }]);
});

test('rebranding changes the name and no other byte', (t) => {
	const binary = Buffer.from([0, 1, 13, 10, ...Buffer.from('limusic'), 255]);
	const { repo, git, commits } = repository(t, { 'crlf.txt': 'Limusic\r\nb\r\n', 'b.bin': binary, 'é.txt': 'limusic\n' });
	const commit = rebrandedCommit(repo, commits[0], rebrandScript);
	assert.equal(git('show', `${commit}:crlf.txt`).toString(), 'Topify\r\nb\r\n');
	assert.deepEqual(git('show', `${commit}:b.bin`), binary);
	assert.equal(git('show', `${commit}:é.txt`).toString(), 'topify\n');
});

test('leaves the working tree, index and branches alone', (t) => {
	const { repo, git, commits } = repository(t, { 'a.rs': 'limusic\n' }, { 'a.rs': 'limusic 2\n' });
	writeFileSync(join(repo, 'a.rs'), 'unsaved work\n');
	const before = [git('status', '--porcelain'), git('for-each-ref')].map(String);
	mergeVersion({ repo, base: commits[0], theirs: commits[1], ours: commits[0], rebrandScript });
	assert.deepEqual([git('status', '--porcelain'), git('for-each-ref')].map(String), before);
});

test('takes the rebrand script by a relative path', (t) => {
	const { repo, git, commits } = repository(t, { 'a.txt': 'limusic\n' });
	const commit = rebrandedCommit(repo, commits[0], relative(process.cwd(), rebrandScript));
	assert.equal(git('show', `${commit}:a.txt`).toString(), 'topify\n');
});

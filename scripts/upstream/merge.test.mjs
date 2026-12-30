import assert from 'node:assert/strict';
import { writeFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { test } from 'node:test';
import { mergeVersion, rebrandedCommit } from './merge.mjs';
import { repository } from './test-repository.mjs';

const rebrandScript = resolve(import.meta.dirname, '../rebrand.pl');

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

test('a hotfix cut beside the base adds its fix and undoes nothing', (t) => {
	const { repo, git, commits } = repository(t, { 'a.rs': LINES }, { 'a.rs': `${LINES}beta feature\n` });
	const [stable, beta] = commits;
	git('checkout', '-q', stable);
	writeFileSync(join(repo, 'a.rs'), `hotfix\n${LINES}`);
	git('commit', '-qam', 'hotfix');
	const hotfix = git('rev-parse', 'HEAD').toString().trim();
	const { tree, conflicts } = mergeVersion({ repo, base: beta, theirs: hotfix, ours: beta, rebrandScript });
	assert.deepEqual(conflicts, []);
	assert.equal(git('show', `${tree}:a.rs`).toString(), `hotfix\n${LINES}beta feature\n`);
});

test('moves files to Topify\'s paths, so an upstream change finds them', (t) => {
	const { repo, git, commits } = repository(
		t,
		{ 'com/simohypers/limusic/A.kt': LINES },
		{ 'com/simohypers/limusic/A.kt': `${LINES}eight\n`, 'com/simohypers/limusic/New.kt': 'new\n' },
		{ 'com/simohypers/limusic/A.kt': null, 'com/simohypers/limusic/New.kt': null, 'com/kreskon/topify/A.kt': `zero\n${LINES}` }
	);
	const [base, theirs, ours] = commits;
	const renamePath = (path) => path.replace('com/simohypers/limusic', 'com/kreskon/topify');
	const { tree, conflicts } = mergeVersion({ repo, base, theirs, ours, rebrandScript, renamePath });
	assert.deepEqual(conflicts, []);
	assert.equal(git('show', `${tree}:com/kreskon/topify/A.kt`).toString(), `zero\n${LINES}eight\n`);
	assert.equal(git('ls-tree', '-r', '--name-only', tree).toString(), 'com/kreskon/topify/A.kt\ncom/kreskon/topify/New.kt\n');
});

test('keeps the old name where Topify kept it, in lines and in identifiers', (t) => {
	const { repo, git, commits } = repository(
		t,
		{ 'a.rs': `let s = "limusic";\n// Limusic app\n${LINES}limusic_root();\n`, 'b.rs': 'x\n' },
		{ 'a.rs': `let s = "limusic";\n// Limusic app\n${LINES}limusic_root(1);\n`, 'b.rs': 'x\nlimusic_root(2); // Limusic\n' },
		{ 'a.rs': `let s = "limusic";\n// Topify app\n${LINES}limusic_root();\n`, 'b.rs': 'x\n' }
	);
	const [base, theirs, ours] = commits;
	const { tree, conflicts } = mergeVersion({ repo, base, theirs, ours, rebrandScript });
	assert.deepEqual(conflicts, []);
	assert.equal(git('show', `${tree}:a.rs`).toString(), `let s = "limusic";\n// Topify app\n${LINES}limusic_root(1);\n`);
	assert.equal(git('show', `${tree}:b.rs`).toString(), 'x\nlimusic_root(2); // Topify\n');
});

import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { test } from 'node:test';
import { mergeVersion } from './merge.mjs';
import { settle, settleText } from './settle.mjs';
import { repository } from './test-repository.mjs';

const conflict = (ours, theirs) => `<<<<<<< a\n${ours}=======\n${theirs}>>>>>>> b\n`;

test('keeps Topify\'s version number in a manifest', () => {
	const merged = `[package]\n${conflict('version = "2.2.0"\n', 'version = "2.1.0"\n')}edition = "2024"\n`;
	assert.equal(settleText('native/Cargo.toml', { merged }), '[package]\nversion = "2.2.0"\nedition = "2024"\n');
});

test('leaves two different edits of a dependency for Claude', () => {
	const merged = conflict('serde = "1.1"\n', 'serde = "1.2"\n');
	assert.equal(settleText('Cargo.toml', { merged }), null);
});

test('leaves a manifest for Claude when only one of its conflicts is the version', () => {
	const merged = conflict('version = "2.2.0"\n', 'version = "2.1.0"\n') + conflict('a = "1"\n', 'a = "2"\n');
	assert.equal(settleText('Cargo.toml', { merged }), null);
});

test('keeps Topify\'s lockfile, which cargo then brings up to date', () => {
	assert.equal(settleText('native/Cargo.lock', { merged: conflict('a\n', 'b\n'), ours: 'our lock\n' }), 'our lock\n');
});

test('keeps both sides of a decision log, Topify\'s first', () => {
	const merged = `# Log\n${conflict('### T1\n', '### D207\n')}`;
	assert.equal(settleText('native/DECISIONS.md', { merged }), '# Log\n### T1\n\n### D207\n');
});

test('merges a translation key by key', () => {
	const json = (value) => `${JSON.stringify(value, null, '\t')}\n`;
	const text = settleText('locales/es.json', {
		merged: 'unused',
		base: json({ a: 'A viejo' }),
		theirs: json({ a: 'A nuevo', b: 'B' }),
		ours: json({ a: 'A viejo', c: 'C nuestro' }),
		en: json({ a: 'A', b: 'B', c: 'C' }),
		upEn: json({ a: 'A', b: 'B' })
	});
	assert.deepEqual(JSON.parse(text), { a: 'A nuevo', b: 'B', c: 'C nuestro' });
});

test('leaves the English catalog and code for Claude', () => {
	const merged = conflict('a\n', 'b\n');
	assert.equal(settleText('locales/en.json', { merged }), null);
	assert.equal(settleText('native/src/ui/mod.rs', { merged }), null);
});

test('settles what it can in the tree and lists the rest, deletions included', (t) => {
	const { repo, git, commits } = repository(
		t,
		{ 'Cargo.toml': 'version = "1.0.0"\n', 'a.rs': 'x\n', 'gone.rs': 'g\n' },
		{ 'Cargo.toml': 'version = "1.1.0"\n', 'a.rs': 'theirs\n', 'gone.rs': 'g2\n' },
		{ 'Cargo.toml': 'version = "2.0.0"\n', 'a.rs': 'ours\n', 'gone.rs': null }
	);
	const [base, theirs, ours] = commits;
	const rebrandScript = resolve(import.meta.dirname, '../rebrand.pl');
	const merged = mergeVersion({ repo, base, theirs, ours, rebrandScript });
	const { tree, settled, forClaude } = settle({ repo, ...merged });
	assert.deepEqual(settled, ['Cargo.toml']);
	assert.deepEqual(forClaude, [
		{ path: 'a.rs', kind: 'content' },
		{ path: 'gone.rs', kind: 'modify/delete' }
	]);
	assert.equal(git('show', `${tree}:Cargo.toml`).toString(), 'version = "2.0.0"\n');
	assert.match(git('show', `${tree}:a.rs`).toString(), /<<<<<<</);
});

test('adds upstream\'s new Android strings and keeps Topify\'s wording', () => {
	const string = (name, text) => `    <string name="${name}">${text}</string>\n`;
	const merged = `<resources>\n${conflict(string('a', 'ours'), string('a', 'theirs') + string('b', 'new') + string('z', 'dup'))}${string('z', 'kept')}</resources>\n`;
	assert.equal(
		settleText('x/values-fr/strings.xml', { merged }),
		`<resources>\n${string('a', 'ours')}${string('b', 'new')}${string('z', 'kept')}</resources>\n`
	);
});

test('leaves Android strings for Claude when a conflict holds anything else', () => {
	assert.equal(settleText('x/values/strings.xml', { merged: conflict('<plurals name="a">\n', '<plurals name="b">\n') }), null);
});

test('keeps Topify\'s version name in the Gradle catalog', () => {
	const merged = conflict('version-name = "1.2.0"\n', 'version-name = "1.3.0"\n');
	assert.equal(settleText('gradle/libs.versions.toml', { merged }), 'version-name = "1.2.0"\n');
});

test('keeps a language Topify does not ship deleted', (t) => {
	const path = 'app/values-de/strings.xml';
	const { repo, git, commits } = repository(t, { [path]: 'a\n', 'k.txt': 'k\n' }, { [path]: 'b\n' }, { [path]: null });
	const [base, theirs, ours] = commits;
	const merged = mergeVersion({ repo, base, theirs, ours, rebrandScript: resolve(import.meta.dirname, '../rebrand.pl') });
	const { tree, settled, forClaude } = settle({ repo, ...merged });
	assert.deepEqual([settled, forClaude], [[path], []]);
	assert.equal(git('ls-tree', '-r', '--name-only', tree).toString(), 'k.txt\n');
});

test('keeps .github as Topify has it, conflicts and new files included', (t) => {
	const { repo, git, commits } = repository(
		t,
		{ '.github/a.yml': 'x\n', 'k.txt': 'k\n' },
		{ '.github/a.yml': 'theirs\n', '.github/new.yml': 'n\n', 'k.txt': 'k2\n' },
		{ '.github/a.yml': 'ours\n', '.github/new.yml': null, 'k.txt': 'k\n' }
	);
	const [base, theirs, ours] = commits;
	const merged = mergeVersion({ repo, base, theirs, ours, rebrandScript: resolve(import.meta.dirname, '../rebrand.pl') });
	const { tree, forClaude } = settle({ repo, ...merged });
	assert.deepEqual(forClaude, []);
	assert.equal(git('ls-tree', '-r', '--name-only', tree).toString(), '.github/a.yml\nk.txt\n');
	assert.equal(git('show', `${tree}:.github/a.yml`).toString(), 'ours\n');
	assert.equal(git('show', `${tree}:k.txt`).toString(), 'k2\n');
});

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { nextVersion, pickVersion } from './version.mjs';

const tags = (...names) => names.map((name) => ({ name, sha: `sha-${name}` }));
const none = () => false;

test('picks the newest stable tag and passes over betas', () => {
	const picked = pickVersion(tags('v2.0.0', 'v2.0.1', 'v2.1.0-beta.2', 'native-v2.1.0-beta.2'), none);
	assert.deepEqual(picked, { name: 'v2.0.1', sha: 'sha-v2.0.1' });
});

test('returns null when the base already holds the newest stable', () => {
	assert.equal(pickVersion(tags('v2.0.0', 'v2.0.1'), (sha) => sha === 'sha-v2.0.1'), null);
});

test('compares numbers, not text', () => {
	assert.equal(pickVersion(tags('v2.10.0', 'v2.9.0'), none).name, 'v2.10.0');
});

test('returns null when there is no stable tag', () => {
	assert.equal(pickVersion(tags('v2.1.0-rc.1'), none), null);
});

test('fixes alone raise the patch number', () => {
	assert.equal(nextVersion('2.2.0', ['fix: a', 'perf(ui): b']), '2.2.1');
});

test('a feature raises the minor number', () => {
	assert.equal(nextVersion('2.2.3', ['fix: a', 'feat(x): b']), '2.3.0');
});

test('refuses a current version that is not X.Y.Z', () => {
	assert.throws(() => nextVersion('2.2.0-rc.1', ['fix: a']), /not a stable version/);
});

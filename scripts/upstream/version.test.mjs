import assert from 'node:assert/strict';
import { test } from 'node:test';
import { nextVersion, pickVersion, planWeek } from './version.mjs';

const tags = (...names) => names.map((name) => ({ name, sha: `sha-${name}` }));
const none = () => false;

test('picks the newest version, betas included, by numbers', () => {
	assert.equal(pickVersion(tags('v2.0.1', 'native-v2.1.0-beta.2', 'native-v2.1.0-beta.10'), none).name, 'v2.1.0-beta.10');
	assert.equal(pickVersion(tags('v2.10.0', 'v2.9.0', 'v2.10.0-rc.3'), none).name, 'v2.10.0');
	assert.equal(pickVersion(tags('native', 'beta', 'v1'), none), null);
});

test('returns null when the base already holds the newest', () => {
	assert.equal(pickVersion(tags('v2.0.0', 'v2.0.1'), (sha) => sha === 'sha-v2.0.1'), null);
});

test('a stable version follows semantic versioning', () => {
	assert.equal(nextVersion('2.2.0', ['fix: a', 'perf(ui): b'], 'stable'), '2.2.1');
	assert.equal(nextVersion('2.2.3', ['fix: a', 'feat(x): b'], 'stable'), '2.3.0');
});

test('a beta counts up to the stable version it becomes', () => {
	assert.equal(nextVersion('2.2.3', ['feat: b'], 'beta', 'beta'), '2.3.0-beta.1');
	assert.equal(nextVersion('2.3.0-beta.1', ['fix: b'], 'beta', 'beta'), '2.3.0-beta.2');
	assert.equal(nextVersion('2.3.0-beta.2', ['feat: b'], 'stable', 'beta'), '2.3.0');
	assert.equal(nextVersion('1.3.0', ['fix: b'], 'beta', 'rc'), '1.3.1-rc.1');
});

test('refuses a current version that is no version', () => {
	assert.throws(() => nextVersion('2.2', ['fix: a'], 'stable'), /not a version/);
});

const newest = { name: 'v2.2.0-beta.1', sha: 'new' };
const week = { current: '2.3.0', base: 'old', newest, subjects: ['feat: a'], betaDays: 7 };

test('after a stable week comes a beta with the newest Limusic', () => {
	assert.deepEqual(planWeek(week), { ...newest, channel: 'beta' });
	assert.equal(planWeek({ ...week, newest: null }), null);
});

test('after a beta week the beta itself becomes stable, new features wait', () => {
	const promoted = { name: 'v2.4.0-stable', sha: 'old', channel: 'stable', promote: true };
	assert.deepEqual(planWeek({ ...week, current: '2.4.0-beta.1' }), promoted);
	assert.deepEqual(planWeek({ ...week, current: '2.4.0-beta.1', newest: null, subjects: [] }), promoted);
});

test('fixes Limusic made during the beta week go into the stable version', () => {
	assert.deepEqual(planWeek({ ...week, current: '2.4.0-beta.1', subjects: ['fix: a'] }), { ...newest, channel: 'stable' });
});

test('a beta younger than five days is not made stable', () => {
	assert.equal(planWeek({ ...week, current: '2.4.0-beta.1', betaDays: 2 }), null);
});

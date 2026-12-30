import assert from 'node:assert/strict';
import { test } from 'node:test';
import { REQUIRED_WORKFLOWS, UPDATING } from './config.mjs';
import { afterRedChecks, afterStall, bumpManifest, conclusions, labelFor, draftProblems, mayRelease, notes } from './release.mjs';

const green = Object.fromEntries(REQUIRED_WORKFLOWS.map((name) => [name, 'success']));
const good = { state: { status: 'testing' }, checks: green, masterSha: 'm', testedMasterSha: 'm', markers: [], enabled: 'on' };

test('releases a tested branch when it is switched on', () => {
	assert.deepEqual(mayRelease(good), { ok: true, reason: '' });
});

for (const [name, change, reason] of [
	['the switch is unset', { enabled: '' }, /switched off/],
	['the switch says anything but on', { enabled: 'true' }, /switched off/],
	['Claude has not finished', { state: { status: 'needs-claude' } }, /needs-claude/],
	['conflict markers are left', { markers: ['a.rs'] }, /a\.rs/],
	['master moved after the checks', { masterSha: 'n' }, /master has moved/],
	['a workflow is red', { checks: { ...green, Checks: 'failure' } }, /Checks: failure/],
	['a workflow is still running', { checks: { ...green, Checks: '' } }, /Checks: not finished/],
	['a workflow never ran', { checks: {} }, /not finished/]
])
	test(`refuses when ${name}`, () => {
		const result = mayRelease({ ...good, ...change });
		assert.equal(result.ok, false);
		assert.match(result.reason, reason);
	});

test('notes list features and fixes, leave chores out and say how to update', () => {
	const text = notes({ version: '2.3.0', upstream: 'v2.1.0', subjects: ['feat(lyrics): sing along', 'fix: no crash', 'chore: x'] });
	assert.match(text, /^Everything from Limusic 2\.1\.0\./);
	assert.match(text, /New \(from Limusic\)\n- Sing along\n/);
	assert.match(text, /Fixes \(from Limusic\)\n- No crash\n/);
	assert.doesNotMatch(text, /chore|- X/);
	assert.ok(text.endsWith(UPDATING));
});

test('bumps only the package version of a manifest', () => {
	const manifest = '[package]\nversion = "2.2.0"\n[dependencies.a]\nversion = "2.2.0"\n';
	assert.equal(bumpManifest(manifest, '2.3.0'), '[package]\nversion = "2.3.0"\n[dependencies.a]\nversion = "2.2.0"\n');
	assert.equal(bumpManifest('version-name = "1.2.0"\n', '1.3.0'), 'version-name = "1.3.0"\n');
	assert.throws(() => bumpManifest('[package]\n', '2.3.0'), /no version/);
});

const platforms = (...keys) => Object.fromEntries(keys.map((key) => [key, { url: `https://x/v2.3.0/${key}`, signature: 's' }]));
const draft = () => ({
	version: '2.3.0',
	assets: [
		'latest.json', 'native.json', 'topify-2.3.0-1.x86_64.rpm', 'topify_2.3.0_aarch64.app.tar.gz',
		'topify_2.3.0_aarch64.app.tar.gz.sig', 'topify_2.3.0_aarch64.dmg', 'topify_2.3.0_amd64.AppImage',
		'topify_2.3.0_amd64.AppImage.sig', 'topify_2.3.0_amd64.deb', 'topify_2.3.0_x64-setup.exe', 'topify_2.3.0_x64-setup.exe.sig'
	],
	latest: { version: '2.3.0', platforms: platforms('linux-x86_64', 'windows-x86_64', 'darwin-aarch64') },
	native: { version: '2.3.0', platforms: platforms('linux-x86_64-appimage', 'windows-x86_64-nsis', 'darwin-aarch64-app') }
});

test('a whole draft has no problems', () => assert.deepEqual(draftProblems(draft()), []));

test('names what a draft lacks', () => {
	const broken = draft();
	broken.assets.pop();
	broken.latest.version = '2.2.0';
	delete broken.native.platforms['darwin-aarch64-app'];
	broken.latest.platforms['linux-x86_64'].signature = '';
	assert.deepEqual(draftProblems(broken), [
		'missing file topify_2.3.0_x64-setup.exe.sig',
		'latest.json is for 2.2.0',
		'latest.json: linux-x86_64 is missing or unsigned',
		'native.json: darwin-aarch64-app is missing or unsigned'
	]);
});

test('hands red checks to Claude four times and then to a person', () => {
	const checks = { ...green, Checks: 'failure' };
	let state = { status: 'testing' };
	for (const attempts of [1, 2, 3, 4]) {
		state = afterRedChecks({ ...state, status: 'testing' }, checks);
		assert.deepEqual(state, { status: 'needs-claude', attempts, failed: ['Checks'] });
	}
	assert.equal(afterRedChecks({ ...state, status: 'testing' }, checks).status, 'needs-person');
});

test('leaves the state alone while checks run or when all are green', () => {
	const state = { status: 'testing' };
	assert.equal(afterRedChecks(state, green), state);
	assert.equal(afterRedChecks(state, { ...green, Checks: '' }), state);
});

test('a run nobody approved or that was cancelled is no verdict', () => {
	const run = (workflowName, conclusion) => ({ workflowName, conclusion });
	const newestFirst = [run('Checks', 'action_required'), run('Checks', 'success'), run('Checks', 'failure'), run('Native app', 'cancelled')];
	assert.deepEqual(conclusions(newestFirst), { Checks: 'success' });
});

test('a first red build wakes the cheap model, everything harder the strong one', () => {
	assert.equal(labelFor({ attempts: 1, failed: ['Checks'] }), 'needs-claude');
	assert.equal(labelFor({ attempts: 2, failed: ['Checks'] }), 'needs-sonnet');
	assert.equal(labelFor({ conflicts: [{ path: 'a.rs' }] }), 'needs-sonnet');
});

test('a branch nobody finished is tried again, but not for ever', () => {
	assert.deepEqual(afterStall({ status: 'needs-claude', attempts: 1 }), { status: 'needs-claude', attempts: 2 });
	assert.equal(afterStall({ status: 'needs-claude', attempts: 4 }).status, 'needs-person');
});

test('a beta needs no manifest for the old app', () => {
	const text = JSON.stringify(draft()).replaceAll('2.3.0', '2.3.0-beta.1').replaceAll('/v2.3.0', '/native-v2.3.0');
	const beta = JSON.parse(text);
	beta.assets = beta.assets.filter((name) => name !== 'latest.json');
	assert.deepEqual(draftProblems({ ...beta, latest: null }), []);
});

test('notes do not point at issues of this repository by Limusic\'s numbers', () => {
	const text = notes({ upstream: 'v2.1.0', subjects: ['fix: a (#12)', 'fix: b, see #7'] });
	assert.doesNotMatch(text, /#\d/);
	assert.match(text, /- A\n- B, see 7\n/);
});

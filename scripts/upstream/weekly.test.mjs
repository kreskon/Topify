import assert from 'node:assert/strict';
import { test } from 'node:test';
import { branchState, commitMessage, currentBase, planRun } from './weekly.mjs';

const version = { name: 'v2.1.0', sha: 'a'.repeat(40) };

test('stops when there is no new version', () => {
	assert.deepEqual(planRun({ openBranch: null, version: null }), { action: 'stop' });
});

test('leaves the open branch of the same version alone', () => {
	const openBranch = 'claude/upstream-v2.1.0';
	assert.deepEqual(planRun({ openBranch, version }), { action: 'continue', branch: openBranch });
	assert.deepEqual(planRun({ openBranch, version: null }), { action: 'continue', branch: openBranch });
});

test('a newer version replaces a branch that never got finished', () => {
	assert.deepEqual(planRun({ openBranch: 'claude/upstream-v2.0.1', version }), {
		action: 'start',
		branch: 'claude/upstream-v2.1.0',
		replaces: 'claude/upstream-v2.0.1'
	});
});

test('starts a branch named after the version', () => {
	assert.deepEqual(planRun({ openBranch: null, version }), { action: 'start', branch: 'claude/upstream-v2.1.0' });
});

test('a clean merge of fixes needs nobody', () => {
	const state = branchState({ version, forClaude: [], subjects: ['fix: a', 'chore: b'] });
	assert.deepEqual(state, { version: 'v2.1.0', base: version.sha, status: 'ready', conflicts: [], features: [] });
});

test('a conflict needs Claude', () => {
	const conflict = { path: 'a.rs', kind: 'content' };
	const state = branchState({ version, forClaude: [conflict], subjects: ['fix: a'] });
	assert.equal(state.status, 'needs-claude');
	assert.deepEqual(state.conflicts, [conflict]);
});

test('a new feature that merged clean needs nobody and is listed', () => {
	const state = branchState({ version, forClaude: [], subjects: ['feat(lyrics): sing along', 'fix: a'] });
	assert.equal(state.status, 'ready');
	assert.deepEqual(state.features, ['feat(lyrics): sing along']);
});

test('the base is the newest full sha recorded in a trailer', () => {
	assert.equal(currentBase(`\nf9adc8947\n${'b'.repeat(40)}\n${'c'.repeat(40)}\n`), 'b'.repeat(40));
	assert.throws(() => currentBase('\nf9adc8947\n'), /no Limusic-Base/);
});

test('the commit records the new base', () => {
	assert.match(commitMessage(version), new RegExp(`\\n\\nLimusic-Base: ${version.sha}\\n$`));
});

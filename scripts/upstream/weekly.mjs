// The weekly run: one week a beta with the newest Limusic, the next week that beta as the stable
// version (planWeek in version.mjs). Either way on a branch of its own off master.
//
//     node scripts/upstream/weekly.mjs [--ref <limusic ref>] [--dry-run]
//
// Needs the `limusic` remote. It commits and names the branch, and never pushes: the workflow does.
// .github/upstream-state.json on that branch says whether Claude has to finish it.
import { appendFileSync, readFileSync, writeFileSync } from 'node:fs';
import { parseArgs } from 'node:util';
import { pathToFileURL } from 'node:url';
import { parseSkips } from '../l10n-merge.mjs';
import { MANIFESTS, RENAME_PATH, UPSTREAM } from './config.mjs';
import { mergeVersion, runner } from './merge.mjs';
import { settle } from './settle.mjs';
import { pickVersion, planWeek } from './version.mjs';

export const STATE_FILE = '.github/upstream-state.json';
// A cloud Claude task may push to `claude/` branches only.
const BRANCH_PREFIX = 'claude/upstream-';
const PORT_AUTHOR = ['webwispxyz', '287988161+webwispxyz@users.noreply.github.com'];
const FEATURE = /^feat(\([^)]*\))?!?:/;

export function planRun({ openBranch, version }) {
	const branch = version && BRANCH_PREFIX + version.name;
	if (openBranch && (!branch || branch === openBranch)) return { action: 'continue', branch: openBranch };
	if (!branch) return { action: 'stop' };
	return { action: 'start', branch, ...(openBranch && { replaces: openBranch }) };
}

export function branchState({ version, forClaude, subjects }) {
	const features = subjects.filter((subject) => FEATURE.test(subject));
	const status = forClaude.length ? 'needs-claude' : 'ready';
	return { version: version.name, base: version.sha, status, conflicts: forClaude, features, ...(version.channel && { channel: version.channel }) };
}

/** The newest Limusic commit Topify already holds, from `git log`'s Limusic-Base trailers. */
export function currentBase(trailers) {
	const base = trailers.split('\n').find((line) => /^[0-9a-f]{40}$/.test(line));
	if (!base) throw new Error('no Limusic-Base trailer with a full sha');
	return base;
}

export const commitMessage = ({ name, sha, promote }) =>
	promote ? `chore: make the beta ${name.replace(/^v|-stable$/g, '')}\n\nLimusic-Base: ${sha}\n` : `feat: bring in Limusic ${name.replace(/^v/, '')}\n\nMerged whole from ${UPSTREAM} by scripts/upstream/weekly.mjs.\n\nLimusic-Base: ${sha}\n`;

function versionTags(git) {
	const lines = git(['ls-remote', '--tags', 'limusic', 'v*', 'native-v*']).split('\n').filter(Boolean);
	const shas = new Map();
	// An annotated tag is listed twice; the ^{} line, which comes second, is its commit.
	for (const line of lines) {
		const [sha, ref] = line.split('\t');
		shas.set(ref.replace('refs/tags/', '').replace('^{}', ''), sha);
	}
	return [...shas].map(([name, sha]) => ({ name, sha }));
}

function chooseVersion(git, base, ref) {
	if (ref) {
		const sha = git(['rev-parse', `${ref}^{commit}`]).trim();
		return { name: `v0-trial-${sha.slice(0, 8)}`, sha };
	}
	const tags = versionTags(git);
	git(['fetch', '-q', '--no-tags', 'limusic', ...new Set(tags.map(({ sha }) => sha))]);
	const newest = pickVersion(tags, (sha) => git(['merge-base', sha, base], { okStatuses: [0, 1] }).trim() === sha);
	const manifest = git(['show', `origin/master:${MANIFESTS[0]}`]);
	const current = /^version(?:-name)? *= *"([^"]*)"/m.exec(manifest)[1];
	// The bump to the beta is the last change of the manifest's version line.
	const bumped = Number(git(['log', '-1', '--format=%ct', '-G', '^version(-name)? *=', 'origin/master', '--', MANIFESTS[0]]));
	const subjects = newest ? subjectsBetween(git, base, newest.sha) : [];
	return planWeek({ current, base, newest, subjects, betaDays: (Date.now() / 1000 - bumped) / 86400 });
}

const subjectsBetween = (git, from, to) => git(['log', '--no-merges', '--format=%s', `${from}..${to}`]).split('\n').filter(Boolean);

/** The new tree and what is left to do in it. A beta that becomes stable changes nothing but its version. */
function treeFor(git, base, version) {
	if (version.promote) return { tree: git(['rev-parse', 'origin/master^{tree}']).trim(), settled: [], forClaude: [] };
	const merged = mergeVersion({ repo: '.', base, theirs: version.sha, ours: 'origin/master', rebrandScript: 'scripts/rebrand.pl', renamePath: RENAME_PATH });
	return settle({ repo: '.', ...merged, skips: parseSkips(readFileSync('.github/upstream-skip.txt', 'utf8')) });
}

function commitBranch(git, branch, tree, state, version) {
	git(['switch', '-q', '-c', branch, 'origin/master']);
	git(['read-tree', '-u', '--reset', tree]);
	writeFileSync(STATE_FILE, `${JSON.stringify(state, null, '\t')}\n`);
	git(['add', STATE_FILE]);
	const [name, email] = PORT_AUTHOR;
	git(['commit', '-q', `--author=${name} <${email}>`, '-F', '-'], { input: commitMessage(version) });
}

function main() {
	const { values } = parseArgs({ options: { ref: { type: 'string' }, 'dry-run': { type: 'boolean' } } });
	const git = runner('.');
	const report = (key, value) => {
		console.log(`${key}=${value}`);
		if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `${key}=${value}\n`);
	};
	const base = currentBase(git(['log', 'origin/master', '--format=%(trailers:key=Limusic-Base,valueonly)']));
	const open = git(['ls-remote', '--heads', 'origin', `${BRANCH_PREFIX}*`])
		.split('\n')
		.find((line) => line && !line.includes('-v0-trial-'));
	const version = chooseVersion(git, base, values.ref);
	const plan = planRun({ openBranch: open?.split('refs/heads/')[1] ?? null, version });
	report('action', plan.action);
	if (plan.branch) report('branch', plan.branch);
	if (plan.replaces) report('replaces', plan.replaces);
	if (plan.action !== 'start') return;

	const { tree, settled, forClaude } = treeFor(git, base, version);
	const subjects = subjectsBetween(git, base, version.sha);
	const state = branchState({ version, forClaude, subjects });
	console.log(JSON.stringify({ settled, ...state }, null, 2));
	report('status', state.status);
	if (!values['dry-run']) commitBranch(git, plan.branch, tree, state, version);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) main();

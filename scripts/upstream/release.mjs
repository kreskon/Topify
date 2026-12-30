// What the weekly release decides before anything becomes public. weekly-release.yml calls the
// commands at the end; the decisions are plain functions so that they can be tested.
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { BETA_KIND, MANIFESTS, REQUIRED_WORKFLOWS, UPDATING } from './config.mjs';
import { nextVersion } from './version.mjs';
import { STATE_FILE } from './weekly.mjs';

const VERSION = /^(version(?:-name)? *= *)"([^"]*)"/m;
const PLATFORMS = {
	latest: ['linux-x86_64', 'windows-x86_64', 'darwin-aarch64'],
	native: ['linux-x86_64-appimage', 'windows-x86_64-nsis', 'darwin-aarch64-app']
};
export function mayRelease({ state, checks, masterSha, testedMasterSha, markers, enabled }) {
	const refuse = (reason) => ({ ok: false, reason });
	if (enabled !== 'on') return refuse('publishing is switched off (repository variable WEEKLY_RELEASE)');
	if (state.status !== 'testing') return refuse(`the branch is ${state.status}`);
	if (markers.length) return refuse(`conflict markers in ${markers.join(', ')}`);
	if (masterSha !== testedMasterSha) return refuse('master has moved since the branch was tested');
	const red = REQUIRED_WORKFLOWS.filter((name) => checks[name] !== 'success');
	if (red.length) return refuse(red.map((name) => `${name}: ${checks[name] || 'not finished'}`).join(', '));
	return { ok: true, reason: '' };
}

const MAX_ATTEMPTS = 4;

/** The state once the checks are over: red ones go to Claude, but not for ever. */
export function afterRedChecks(state, checks) {
	const failed = REQUIRED_WORKFLOWS.filter((name) => checks[name] && checks[name] !== 'success');
	if (!failed.length) return state;
	const attempts = (state.attempts ?? 0) + 1;
	return { ...state, status: attempts > MAX_ATTEMPTS ? 'needs-person' : 'needs-claude', attempts, failed };
}

/** The state of a branch that was handed over and that nobody finished. */
export function afterStall(state) {
	const attempts = (state.attempts ?? 0) + 1;
	return { ...state, status: attempts > MAX_ATTEMPTS ? 'needs-person' : 'needs-claude', attempts };
}

/** Who is woken: Haiku for a first red build, whose errors say what to do, and Sonnet for all that takes judgement. */
export const labelFor = ({ attempts, failed }) => (failed?.length && attempts === 1 ? 'needs-claude' : 'needs-sonnet');

/** Each workflow's latest verdict, from runs listed newest first. */
export function conclusions(runs) {
	const verdicts = runs.filter(({ conclusion }) => !['action_required', 'cancelled'].includes(conclusion));
	return Object.fromEntries(verdicts.reverse().map(({ workflowName, conclusion }) => [workflowName, conclusion]));
}

export function notes({ upstream, subjects }) {
	const list = (type) =>
		subjects
			.map((subject) => new RegExp(`^(?:${type})(?:\\([^)]*\\))?!?: (.+)$`).exec(subject)?.[1])
			.filter(Boolean)
			// Limusic's issue numbers would link to other issues here.
			.map((text) => text.replace(/\s*\((#\d+,?\s*)+\)/g, '').replace(/#(?=\d)/g, ''))
			.map((text) => `- ${text[0].toUpperCase()}${text.slice(1)}`);
	const section = (title, lines) => (lines.length ? [`${title}\n${lines.join('\n')}\n`] : []);
	return [
		...(/-stable$/.test(upstream) ? [] : [`Everything from Limusic ${upstream.replace(/^v/, '')}.\n`]),
		...section('New (from Limusic)', list('feat')),
		...section('Fixes (from Limusic)', list('fix|perf')),
		...(UPDATING ? [UPDATING] : [])
	].join('\n');
}

export function bumpManifest(text, version) {
	if (!VERSION.test(text)) throw new Error('the manifest has no version');
	return text.replace(VERSION, `$1"${version}"`);
}

const isStable = (version) => !version.includes('-');

export function draftProblems({ version, assets, latest, native }) {
	const signed = [`topify_${version}_aarch64.app.tar.gz`, `topify_${version}_amd64.AppImage`, `topify_${version}_x64-setup.exe`];
	const expected = [
		...(isStable(version) ? ['latest.json'] : []),
		'native.json',
		`topify-${version}-1.x86_64.rpm`,
		`topify_${version}_aarch64.dmg`,
		`topify_${version}_amd64.deb`,
		...signed.flatMap((name) => [name, `${name}.sig`])
	];
	const manifest = (name, content) => [
		...(content.version === version ? [] : [`${name}.json is for ${content.version}`]),
		...PLATFORMS[name]
			.filter((key) => !content.platforms[key]?.signature || !content.platforms[key].url.includes(`v${version}/`))
			.map((key) => `${name}.json: ${key} is missing or unsigned`)
	];
	return [
		...expected.filter((name) => !assets.includes(name)).map((name) => `missing file ${name}`),
		...(isStable(version) ? manifest('latest', latest) : []),
		...manifest('native', native)
	];
}

const run = (command, args) => execFileSync(command, args, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 }).trim();
const readState = () => JSON.parse(readFileSync(STATE_FILE, 'utf8'));
const appVersion = (ref) => VERSION.exec(run('git', ['show', `${ref}:${MANIFESTS[0]}`]))[2];

function subjectsOf(state) {
	// A stable version's notes also tell what its betas brought.
	const [lastStable] = run('git', ['tag', '--merged', 'origin/master', '--sort=-v:refname', '--list', 'v*'])
		.split('\n')
		.filter((tag) => /^v\d+\.\d+\.\d+$/.test(tag));
	const since = state.channel === 'stable' && lastStable ? lastStable : 'origin/master';
	const before = run('git', ['log', since, '--format=%(trailers:key=Limusic-Base,valueonly)'])
		.split('\n')
		.find((line) => /^[0-9a-f]{40}$/.test(line));
	const upstream = run('git', ['log', '--no-merges', '--format=%s', `${before}..${state.base}`]).split('\n').filter(Boolean);
	// The monthly look repairs things of Topify's own, on a branch without a new version.
	return [...upstream, ...(state.fixes ?? [])];
}

function conflictMarkers() {
	try {
		return run('git', ['grep', '-lE', '^(<{7}|>{7}) ', '--', ':!*.md', ':!native/vendor']).split('\n').filter(Boolean);
	} catch (error) {
		if (error.status === 1) return [];
		throw error;
	}
}

const writeState = (state) => writeFileSync(STATE_FILE, `${JSON.stringify(state, null, '\t')}\n`);

function checksOfHead() {
	const head = run('git', ['rev-parse', 'HEAD']);
	const runs = JSON.parse(run('gh', ['run', 'list', '--commit', head, '-L', '50', '--json', 'workflowName,conclusion']));
	return conclusions(runs);
}

const commands = {
	label: () => console.log(labelFor(readState())),
	stall: () => writeState(afterStall(readState())),
	/** Turns a `ready` branch into a release candidate for the checks: version bumped, `testing`. */
	prepare() {
		const state = readState();
		const markers = conflictMarkers();
		if (markers.length) throw new Error(`conflict markers in ${markers.join(', ')}`);
		const current = appVersion('origin/master');
		const channel = state.channel ?? (isStable(current) ? 'stable' : 'beta');
		const version = nextVersion(current, subjectsOf(state), channel, BETA_KIND);
		for (const path of MANIFESTS) writeFileSync(path, bumpManifest(readFileSync(path, 'utf8'), version));
		writeState({ ...state, status: 'testing', release: version });
		console.log(version);
	},
	/** Exits 1 with the reason unless HEAD may be released. Red checks change the state file. */
	gate() {
		const state = readState();
		const checks = checksOfHead();
		const masterSha = run('git', ['rev-parse', 'origin/master']);
		const testedMasterSha = run('git', ['merge-base', 'origin/master', 'HEAD']);
		const enabled = process.env.WEEKLY_RELEASE ?? '';
		const { ok, reason } = mayRelease({ state, checks, masterSha, testedMasterSha, markers: conflictMarkers(), enabled });
		console.log(ok ? 'may be released' : reason);
		if (!ok) process.exitCode = 1;
		const next = afterRedChecks(state, checks);
		if (next !== state) writeState(next);
	},
	notes() {
		const state = readState();
		process.stdout.write(notes({ upstream: state.version, subjects: subjectsOf(state) }));
	},
	/** Exits 1 unless the draft in `directory` is whole. */
	draft(directory, version) {
		const assets = JSON.parse(run('gh', ['release', 'view', `${isStable(version) ? '' : 'native-'}v${version}`, '--json', 'assets'])).assets.map(({ name }) => name);
		const read = (name) => JSON.parse(readFileSync(`${directory}/${name}.json`, 'utf8'));
		const problems = draftProblems({ version, assets, latest: isStable(version) ? read('latest') : null, native: read('native') });
		console.log(problems.join('\n') || 'the draft is whole');
		if (problems.length) process.exitCode = 1;
	}
};

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
	const [command, ...args] = process.argv.slice(2);
	if (!commands[command]) throw new Error(`usage: release.mjs ${Object.keys(commands).join('|')}`);
	commands[command](...args);
}

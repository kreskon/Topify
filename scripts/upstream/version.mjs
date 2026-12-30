// Which Limusic version the weekly run takes, and which version Topify then becomes (semver.org).

const TAG = /^(?:native-)?(v(\d+)\.(\d+)\.(\d+)(?:-(?:alpha|beta|rc)\.(\d+))?)$/;
const FEATURE = /^feat(\([^)]*\))?!?:/;
const BETA_DAYS = 5;

const isFeature = (subject) => FEATURE.test(subject);

/** `pre` is the beta's number; a stable version ranks above all of its betas. */
function parse(name) {
	const match = TAG.exec(name);
	return match && { name: match[1], order: [...match.slice(2, 5), match[5] ?? Infinity].map(Number) };
}

function compare(a, b) {
	const i = a.findIndex((value, at) => value !== b[at]);
	return i < 0 ? 0 : a[i] - b[i];
}

/** The newest version, a beta or not, or null when there is none or the base already holds it. */
export function pickVersion(tags, isAncestorOfBase) {
	const [newest] = tags
		.map(({ name, sha }) => ({ sha, ...parse(name) }))
		.filter(({ order }) => order)
		.sort((a, b) => compare(b.order, a.order));
	return newest && !isAncestorOfBase(newest.sha) ? { name: newest.name, sha: newest.sha } : null;
}

/** Topify's next version: a feature raises the minor number, anything else the patch; a beta counts up to it. */
export function nextVersion(current, subjects, channel, kind) {
	const version = parse(`v${current}`);
	if (!version) throw new Error(`not a version: ${current}`);
	const [major, minor, patch, pre] = version.order;
	const isBeta = pre !== Infinity;
	const raised = subjects.some(isFeature) ? [major, minor + 1, 0] : [major, minor, patch + 1];
	const core = (isBeta ? [major, minor, patch] : raised).join('.');
	return channel === 'stable' ? core : `${core}-${kind}.${isBeta ? pre + 1 : 1}`;
}

/**
 * One week a beta with the newest Limusic, the next week that beta as the stable version, with what
 * Limusic fixed meanwhile. Features that came meanwhile wait for the next beta. Null: nothing to do.
 */
export function planWeek({ current, base, newest, subjects, betaDays }) {
	if (!current.includes('-')) return newest && { ...newest, channel: 'beta' };
	if (betaDays < BETA_DAYS) return null;
	if (newest && !subjects.some(isFeature)) return { ...newest, channel: 'stable' };
	return { name: `v${current.split('-')[0]}-stable`, sha: base, channel: 'stable', promote: true };
}

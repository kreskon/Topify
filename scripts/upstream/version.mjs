// Which Limusic version the weekly run merges, and which version Topify then becomes.

const STABLE_TAG = /^v(\d+)\.(\d+)\.(\d+)$/;
const FEATURE = /^feat(\([^)]*\))?!?:/;

const numbers = (match) => match.slice(1, 4).map(Number);
const compare = (a, b) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2];

/** The newest stable tag, or null when there is none or the base already holds it. */
export function pickVersion(tags, isAncestorOfBase) {
	const [newest] = tags
		.map((tag) => ({ tag, match: STABLE_TAG.exec(tag.name) }))
		.filter(({ match }) => match)
		.sort((a, b) => compare(numbers(b.match), numbers(a.match)));
	return newest && !isAncestorOfBase(newest.tag.sha) ? newest.tag : null;
}

/** Topify's next version: a feature raises the minor number, anything else the patch number. */
export function nextVersion(current, subjects) {
	const match = STABLE_TAG.exec(`v${current}`);
	if (!match) throw new Error(`not a stable version: ${current}`);
	const [major, minor, patch] = numbers(match);
	return subjects.some((subject) => FEATURE.test(subject))
		? `${major}.${minor + 1}.0`
		: `${major}.${minor}.${patch + 1}`;
}

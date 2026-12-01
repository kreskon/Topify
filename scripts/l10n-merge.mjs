// The key-level merge behind scripts/l10n-sync.mjs, kept apart from git and the files so that
// ui/src/lib/l10n-merge.check.mjs can test it.
//
// For one language it takes Topify's catalog (ours), upstream's catalog now (up), the catalog at
// every past base (upstream's versions that Topify's values may have come from: every earlier
// merge, the import, the commits that fix picks brought), upstream's en.json now (upEn), all of
// upstream's already rebranded, and Topify's en.json, the authority on what keys exist. Key by
// key, over en.json's keys only, so the strings of features Topify removed never come back:
//
//   - ours lacks the key and up has it: up's value comes in, right after the key before it in
//     en.json, which is how the catalogs are ordered;
//   - ours is a value some past base had, or empty, and up has another: up's comes in. Ours is
//     then just something upstream once shipped, so taking the newer one loses nothing of
//     Topify's. Any past base, not only the last: a value kept back on one run (upstream had it
//     empty, say) must not turn into "Topify's own" because the base moved on for other keys;
//   - anything else keeps ours: a value Topify reworded, a translation Topify wrote for a key
//     upstream did not have, a key upstream deleted.
//
// Either way, a value comes in only if upstream's English for the key is Topify's: a translation
// of English Topify does not show would be wrong here. Such a key is held back and reported, and
// it comes in on a later run once Topify takes the new English, since ours is still a past base's.
//
// Groups (nested objects) are merged the same way inside. An empty upstream value is Weblate's
// "not translated yet" and t() falls back to English for it, so it neither adds a key nor
// replaces a translation. Only a catalog's own keys count, so `constructor` is never inherited.
//
// The rule "ours is a value upstream once shipped" cannot tell a value Topify restored on purpose
// (an older translation it prefers, its own wording that once matched upstream's, "" to show
// English) from one it never touched, and would put upstream's back on every run. So a maintainer
// keeps a key out with an `l10n <lang|*> <key.path>  # reason` line in .github/upstream-skip.txt:
// the merge never adds or updates it, or anything in it when the path names a group.

const isGroup = (value) => typeof value === 'object' && value !== null && !Array.isArray(value);

/** `group[key]` when `group` is an object that has `key` itself, else undefined. */
const own = (group, key) => (isGroup(group) && Object.hasOwn(group, key) ? group[key] : undefined);

// A skip list line for translations; the shell's parser in upstream-sync.sh takes the same shape.
const SKIP_LINE = /^\s*l10n\s+([A-Za-z_]+|\*)\s+([^\s#]+)\s+#\s*(.+)$/;

/**
 * The `l10n <lang|*> <key.path>  # reason` entries of .github/upstream-skip.txt's text, as
 * { lang, key }. Its other lines are upstream-sync.sh's to read; an `l10n` line without a key or
 * a reason is refused, as the shell refuses a commit entry without one.
 */
export function parseSkips(text) {
	return text.split('\n').flatMap((raw) => {
		const line = raw.replace(/\r$/, '');
		if (!/^\s*l10n\b/.test(line)) return [];
		const m = SKIP_LINE.exec(line);
		if (!m) throw new Error(`cannot read skip entry '${line}'; want 'l10n <lang|*> <key.path>  # reason'`);
		return [{ lang: m[1], key: m[2] }];
	});
}

/** The key paths kept out of one language: its own entries and those for every language (`*`). */
export const skipsFor = (skips, lang) =>
	new Set(skips.filter((skip) => skip.lang === '*' || skip.lang === lang).map((skip) => skip.key));

/**
 * Merges upstream's changes into `ours` without modifying any input, leaving the key paths in
 * `skip` alone. Returns the merged catalog (`ours` itself when nothing came in) and the dotted
 * paths of the keys added, updated and held back because upstream's English differs from Topify's.
 */
export function mergeCatalog({ en, upEn, bases, up, ours, skip = new Set() }) {
	const report = { added: [], updated: [], heldBack: [] };
	const catalog = mergeGroup({ en, upEn, bases, up, ours }, '', skip, report);
	return { catalog, ...report };
}

function mergeGroup({ en, upEn, bases, up, ours }, prefix, skip, report) {
	const order = Object.keys(en);
	const entries = Object.entries(ours);
	let changed = false;
	order.forEach((key, i) => {
		const path = prefix + key;
		if (skip.has(path)) return;
		const theirs = own(up, key);
		const at = entries.findIndex(([k]) => k === key);
		const mine = at >= 0 ? entries[at][1] : undefined;
		let value;
		if (isGroup(en[key])) {
			if (!isGroup(theirs) || (at >= 0 && !isGroup(mine))) return;
			const inner = {
				en: en[key],
				upEn: own(upEn, key),
				bases: bases.map((base) => own(base, key)),
				up: theirs,
				ours: mine ?? {}
			};
			value = mergeGroup(inner, `${path}.`, skip, report);
			if (value === inner.ours) return;
		} else {
			if (typeof theirs !== 'string' || theirs === '' || theirs === mine) return;
			const upstreams = at < 0 || mine === '' || bases.some((base) => own(base, key) === mine);
			if (!upstreams) return;
			if (own(upEn, key) !== en[key]) {
				report.heldBack.push(path);
				return;
			}
			(at < 0 ? report.added : report.updated).push(path);
			value = theirs;
		}
		changed = true;
		if (at >= 0) entries[at] = [key, value];
		else entries.splice(insertionPoint(entries, order.slice(0, i)), 0, [key, value]);
	});
	return changed ? Object.fromEntries(entries) : ours;
}

/** Right after the nearest key before it in en.json that the group has, or first if none. */
function insertionPoint(entries, before) {
	for (let j = before.length - 1; j >= 0; j--) {
		const at = entries.findIndex(([k]) => k === before[j]);
		if (at >= 0) return at + 1;
	}
	return 0;
}

/** Parses one version of a catalog, saying which one in what it throws. */
function parse(text, what) {
	if (text.charCodeAt(0) === 0xfeff) throw new Error(`${what} starts with a byte order mark`);
	try {
		return JSON.parse(text);
	} catch (e) {
		throw new Error(`${what} is not valid JSON: ${e.message}`);
	}
}

/**
 * mergeCatalog over the files' text. When nothing comes in, `ours` is returned as it was, byte
 * for byte. Otherwise it is written the way every catalog is laid out, JSON.stringify with tabs,
 * in the file's own line endings and with a final newline only if it had one: a Windows checkout
 * has CRLF, CI has LF.
 */
export function mergeLocaleText({ en, upEn, bases, up, ours, skip }) {
	const eol = ours.includes('\r\n') ? '\r\n' : '\n';
	const layout = (catalog) =>
		JSON.stringify(catalog, null, '\t').replace(/\n/g, eol) + (ours.endsWith('\n') ? eol : '');
	const mine = parse(ours, 'ours');
	const { catalog, ...report } = mergeCatalog({
		en: parse(en, "Topify's en.json"),
		upEn: parse(upEn, "upstream's en.json"),
		bases: bases.map((base) => parse(base, 'a past base')),
		up: parse(up, 'upstream'),
		ours: mine,
		skip
	});
	if (catalog === mine) return { text: ours, ...report };
	// Laying the file out afresh keeps every untouched line only if it was laid out that way to
	// begin with. A file that was not would come back reformatted top to bottom, so refuse it.
	if (layout(mine) !== ours) {
		throw new Error('ours is not laid out as JSON.stringify(catalog, null, "\\t") lays it out; rewriting it would reformat every line');
	}
	return { text: layout(catalog), ...report };
}

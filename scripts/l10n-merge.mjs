// The key-level three-way merge behind scripts/l10n-sync.mjs, kept apart from git and the files
// so that ui/src/lib/l10n-merge.check.mjs can test it.
//
// For one language it takes three versions of the catalog, both of upstream's already rebranded:
//
//   base  upstream's catalog at the commit Topify last took translations from
//   up    upstream's catalog now
//   ours  Topify's catalog
//
// and Topify's en.json, which is the authority on what keys exist. Key by key, over en.json's keys
// only, so the strings of features Topify removed never come back:
//
//   - ours lacks the key and up has it: up's value comes in, right after the key before it in
//     en.json, which is how the catalogs are ordered;
//   - ours still has base's value and up has another: up's comes in. Ours is just upstream's
//     value from last time, so taking the new one loses nothing of Topify's;
//   - anything else keeps ours: a value Topify reworded, a translation Topify wrote for a key
//     upstream did not have, a key upstream deleted.
//
// Groups (nested objects) are merged the same way inside. An empty upstream value is Weblate's
// "not translated yet" and t() falls back to English for it, so it neither adds a key nor
// replaces a translation.

const isGroup = (value) => typeof value === 'object' && value !== null && !Array.isArray(value);

/** `group[key]` when `group` is an object that has `key` itself, so `constructor` is not a key. */
const own = (group, key) => (isGroup(group) && Object.hasOwn(group, key) ? group[key] : undefined);

/**
 * Merges upstream's changes into `ours` without modifying any input. Returns the merged catalog
 * (`ours` itself when nothing came in) and the dotted paths of the keys added and updated.
 */
export function mergeCatalog(en, base, up, ours) {
	const added = [];
	const updated = [];
	const catalog = mergeGroup(en, base, up, ours, '', added, updated);
	return { catalog, added, updated };
}

function mergeGroup(en, base, up, ours, prefix, added, updated) {
	const order = Object.keys(en);
	const entries = Object.entries(ours);
	let changed = false;
	order.forEach((key, i) => {
		const path = prefix + key;
		const theirs = own(up, key);
		const at = entries.findIndex(([k]) => k === key);
		let value;
		if (isGroup(en[key])) {
			const mine = at >= 0 ? entries[at][1] : {};
			if (!isGroup(theirs) || !isGroup(mine)) return;
			value = mergeGroup(en[key], own(base, key), theirs, mine, `${path}.`, added, updated);
			if (value === mine) return;
		} else {
			if (typeof theirs !== 'string' || theirs === '') return;
			if (at < 0) added.push(path);
			else if (entries[at][1] === own(base, key) && theirs !== entries[at][1]) updated.push(path);
			else return;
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

/**
 * mergeCatalog over the files' text; `base` is undefined when upstream had no such file then.
 * When nothing comes in, `ours` is returned as it was, byte for byte. Otherwise it is written the
 * way every catalog is laid out, JSON.stringify with tabs, in the file's own line endings and with
 * a final newline only if it had one: a Windows checkout has CRLF, CI has LF.
 */
export function mergeLocaleText({ en, base, up, ours }) {
	const eol = ours.includes('\r\n') ? '\r\n' : '\n';
	const layout = (catalog) =>
		JSON.stringify(catalog, null, '\t').replace(/\n/g, eol) + (ours.endsWith('\n') ? eol : '');
	const mine = JSON.parse(ours);
	const { catalog, added, updated } = mergeCatalog(
		JSON.parse(en),
		base === undefined ? {} : JSON.parse(base),
		JSON.parse(up),
		mine
	);
	if (catalog === mine) return { text: ours, added, updated };
	// Laying the file out afresh keeps every untouched line only if it was laid out that way to
	// begin with. A file that was not would come back reformatted top to bottom, so refuse it.
	if (layout(mine) !== ours) {
		throw new Error('not laid out as JSON.stringify(catalog, null, "\\t") lays it out; rewriting it would reformat every line');
	}
	return { text: layout(catalog), added, updated };
}

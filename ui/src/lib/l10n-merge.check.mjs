// Self-check (see run-checks.mjs) for the key-level merge that brings upstream Limusic's
// translations into Topify's catalogs (scripts/l10n-merge.mjs, run by scripts/l10n-sync.mjs).
// Cherry-picking upstream's Weblate commits conflicts, because Topify's catalogs are rebranded,
// lack what Topify removed and carry Topify's own keys and wording. What this guards is the deal
// that replaces it: upstream's value comes in only where Topify's en.json has the key and Topify's
// value is still upstream's from last time, and an untouched file stays byte for byte as it was.
import assert from 'node:assert/strict';
import { mergeCatalog, mergeLocaleText } from '../../../scripts/l10n-merge.mjs';

const failures = [];
function check(behaviour, fn) {
	try {
		fn();
	} catch (e) {
		failures.push(behaviour);
		console.error(`FAIL: ${behaviour}\n  ${String(e?.message ?? e).split('\n').join('\n  ')}`);
	}
}

/** A catalog as the files hold it: tab-indented, with the given line ending and a final one. */
const json = (catalog, eol = '\n') => JSON.stringify(catalog, null, '\t').replace(/\n/g, eol) + eol;

check('a key ours lacks comes in right after its predecessor in en.json', () => {
	const en = { a: 'A', b: 'B', c: 'C' };
	const base = { a: 'a0', c: 'c0' };
	const up = { a: 'a0', b: 'b1', c: 'c0' };
	const ours = { a: 'a0', c: 'c0' };

	const { catalog, added, updated } = mergeCatalog(en, base, up, ours);

	assert.deepEqual(Object.keys(catalog), ['a', 'b', 'c']);
	assert.equal(catalog.b, 'b1');
	assert.deepEqual(added, ['b']);
	assert.deepEqual(updated, []);
});

check('keys with no predecessor in ours go first, still in en.json order', () => {
	const en = { a: 'A', b: 'B', c: 'C' };
	const up = { a: 'a1', b: 'b1', c: 'c1' };
	const ours = { c: 'mine' };

	const { catalog, added } = mergeCatalog(en, {}, up, ours);

	assert.deepEqual(Object.entries(catalog), [['a', 'a1'], ['b', 'b1'], ['c', 'mine']]);
	assert.deepEqual(added, ['a', 'b']);
});

check('a value Topify never changed takes upstream update', () => {
	const en = { a: 'A' };

	const { catalog, added, updated } = mergeCatalog(en, { a: 'old' }, { a: 'new' }, { a: 'old' });

	assert.equal(catalog.a, 'new');
	assert.deepEqual(added, []);
	assert.deepEqual(updated, ['a']);
});

check('a value Topify customised stays', () => {
	const en = { a: 'A' };

	const { catalog, updated } = mergeCatalog(en, { a: 'old' }, { a: 'new' }, { a: 'mine' });

	assert.equal(catalog.a, 'mine');
	assert.deepEqual(updated, []);
});

check('a Topify-only value stays when base lacks the key', () => {
	const en = { a: 'A' };
	const ours = json({ a: 'mine' });

	const { text, added, updated } = mergeLocaleText({ en: json(en), base: undefined, up: json({ a: 'theirs' }), ours });

	assert.equal(text, ours);
	assert.deepEqual([added, updated], [[], []]);
});

check('keys not in en.json neither come in nor change', () => {
	const en = { a: 'A' };
	const base = { a: 'x', legacy: 'l0' };
	const up = { a: 'x', legacy: 'l1', removedFeature: 'r1' };
	const ours = { a: 'x', legacy: 'l0' };

	const { catalog, added, updated } = mergeCatalog(en, base, up, ours);

	assert.deepEqual(catalog, { a: 'x', legacy: 'l0' });
	assert.deepEqual([added, updated], [[], []]);
});

check('a key upstream deleted stays in ours', () => {
	const en = { a: 'A', b: 'B' };

	const { catalog } = mergeCatalog(en, { a: 'x', b: 'y' }, { a: 'x' }, { a: 'x', b: 'y' });

	assert.deepEqual(catalog, { a: 'x', b: 'y' });
});

check('an empty upstream value is no translation: it neither adds nor replaces', () => {
	const en = { a: 'A', b: 'B' };

	const { catalog, added, updated } = mergeCatalog(en, { a: 'x' }, { a: '', b: '' }, { a: 'x' });

	assert.deepEqual(catalog, { a: 'x' });
	assert.deepEqual([added, updated], [[], []]);
});

check('nested objects merge key by key, and a missing group comes in with only en.json keys', () => {
	const en = { g: { a: 'A', b: 'B' }, h: { c: 'C' }, i: 'I' };
	const base = { g: { a: 'a0' }, i: 'i0' };
	const up = { g: { a: 'a1', b: 'b1' }, h: { c: 'c1', stale: 's1' }, i: 'i0' };
	const ours = { g: { a: 'a0' }, i: 'i0' };
	const before = structuredClone(ours);

	const { catalog, added, updated } = mergeCatalog(en, base, up, ours);

	assert.deepEqual(Object.keys(catalog), ['g', 'h', 'i']);
	assert.deepEqual(catalog.g, { a: 'a1', b: 'b1' });
	assert.deepEqual(catalog.h, { c: 'c1' });
	assert.deepEqual(added, ['g.b', 'h.c']);
	assert.deepEqual(updated, ['g.a']);
	assert.deepEqual(ours, before, 'the inputs are not modified');
});

check('nothing to take leaves the text byte-identical', () => {
	const en = json({ a: 'A', g: { b: 'B' } });
	const ours = json({ g: { b: 'mine' }, a: 'x', legacy: 'l' }, '\r\n');

	const { text, added, updated } = mergeLocaleText({
		en,
		base: json({ a: 'x', g: { b: 'b0' } }),
		up: json({ a: 'x', g: { b: 'b1' } }),
		ours
	});

	assert.equal(text, ours);
	assert.deepEqual([added, updated], [[], []]);
});

check('a change is written with the file\'s CRLF line endings, tabs and final newline', () => {
	const en = json({ a: 'A', g: { b: 'B', c: 'C' } });
	const ours = '{\r\n\t"a": "x",\r\n\t"g": {\r\n\t\t"b": "b0"\r\n\t}\r\n}\r\n';

	const { text } = mergeLocaleText({
		en,
		base: json({ a: 'x', g: { b: 'b0' } }),
		up: json({ a: 'x', g: { b: 'b1', c: 'c1' } }),
		ours
	});

	assert.equal(text, '{\r\n\t"a": "x",\r\n\t"g": {\r\n\t\t"b": "b1",\r\n\t\t"c": "c1"\r\n\t}\r\n}\r\n');
});

check('a file without a final newline stays without one', () => {
	const ours = '{\n\t"a": "x"\n}';

	const { text } = mergeLocaleText({ en: json({ a: 'A' }), base: json({ a: 'x' }), up: json({ a: 'y' }), ours });

	assert.equal(text, '{\n\t"a": "y"\n}');
});

check('a file not laid out as the catalogs are is refused rather than reformatted', () => {
	const ours = '{ "a": "x" }\n';

	assert.throws(
		() => mergeLocaleText({ en: json({ a: 'A' }), base: json({ a: 'x' }), up: json({ a: 'y' }), ours }),
		/laid out/
	);
});

if (failures.length > 0) throw new Error(`${failures.length} l10n merge checks failed`);
console.log('ok');

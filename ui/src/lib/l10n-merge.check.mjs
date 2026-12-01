// Self-check (see run-checks.mjs) for the key-level merge that brings upstream Limusic's
// translations into Topify's catalogs (scripts/l10n-merge.mjs, run by scripts/l10n-sync.mjs).
// Cherry-picking upstream's Weblate commits conflicts, because Topify's catalogs are rebranded,
// lack what Topify removed and carry Topify's own keys and wording. What this guards is the deal
// that replaces it: upstream's value comes in only where Topify's en.json has the key, upstream's
// English for it is Topify's, Topify's value is still one upstream once had, and the skip list
// does not keep the key out; and an untouched file stays byte for byte as it was.
import assert from 'node:assert/strict';
import { mergeCatalog, mergeLocaleText, parseSkips, skipsFor } from '../../../scripts/l10n-merge.mjs';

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

/** mergeCatalog where upstream's English is Topify's unless a test says otherwise. */
const merge = ({ en, upEn = en, bases = [], up, ours, skip }) => mergeCatalog({ en, upEn, bases, up, ours, skip });

/** mergeLocaleText over catalogs given as objects, `ours` as text. */
const mergeText = ({ en, upEn = en, bases = [], up, ours, skip }) =>
	mergeLocaleText({ en: json(en), upEn: json(upEn), bases: bases.map((b) => json(b)), up: json(up), ours, skip });

check('a key ours lacks comes in right after its predecessor in en.json', () => {
	const en = { a: 'A', b: 'B', c: 'C' };

	const { catalog, added, updated } = merge({ en, bases: [{ a: 'a0', c: 'c0' }], up: { a: 'a0', b: 'b1', c: 'c0' }, ours: { a: 'a0', c: 'c0' } });

	assert.deepEqual(Object.entries(catalog), [['a', 'a0'], ['b', 'b1'], ['c', 'c0']]);
	assert.deepEqual([added, updated], [['b'], []]);
});

check('keys with no predecessor in ours go first, still in en.json order', () => {
	const en = { a: 'A', b: 'B', c: 'C' };

	const { catalog, added } = merge({ en, up: { a: 'a1', b: 'b1', c: 'c1' }, ours: { c: 'mine' } });

	assert.deepEqual(Object.entries(catalog), [['a', 'a1'], ['b', 'b1'], ['c', 'mine']]);
	assert.deepEqual(added, ['a', 'b']);
});

check('several missing keys in a row come in together, in en.json order, in the middle', () => {
	const en = { a: 'A', b: 'B', c: 'C', d: 'D', e: 'E' };

	const { catalog, added } = merge({ en, up: { a: 'a1', b: 'b1', c: 'c1', d: 'd1', e: 'e1' }, ours: { a: 'a0', e: 'e0' } });

	assert.deepEqual(Object.keys(catalog), ['a', 'b', 'c', 'd', 'e']);
	assert.deepEqual(added, ['b', 'c', 'd']);
});

check('a value Topify never changed takes upstream update', () => {
	const { catalog, updated } = merge({ en: { a: 'A' }, bases: [{ a: 'old' }], up: { a: 'new' }, ours: { a: 'old' } });

	assert.equal(catalog.a, 'new');
	assert.deepEqual(updated, ['a']);
});

check('a value equal to any past base still counts as upstream, not only the newest', () => {
	const en = { a: 'A' };

	const { catalog, updated } = merge({ en, bases: [{ a: 'import' }, { a: 'later' }], up: { a: 'new' }, ours: { a: 'import' } });

	assert.equal(catalog.a, 'new');
	assert.deepEqual(updated, ['a']);
});

check('a value kept while upstream had it empty takes upstream next value after the base moved', () => {
	const en = { a: 'A', b: 'B' };
	const importBase = { a: 'old', b: 'b0' };
	const up1 = { a: '', b: 'b1' };
	const up2 = { a: 'new', b: 'b1' };

	const run1 = merge({ en, bases: [importBase], up: up1, ours: { a: 'old', b: 'b0' } });
	const run2 = merge({ en, bases: [importBase, up1], up: up2, ours: run1.catalog });

	assert.deepEqual(run1.catalog, { a: 'old', b: 'b1' }, 'run 1 keeps a, takes b and so moves the base');
	assert.deepEqual(run2.catalog, { a: 'new', b: 'b1' }, 'run 2 still sees a as upstream');
	assert.deepEqual(run2.updated, ['a']);
});

check('an empty value in ours is untranslated and takes upstream value', () => {
	const { catalog, updated } = merge({ en: { a: 'A' }, bases: [{ a: 'other' }], up: { a: 'new' }, ours: { a: '' } });

	assert.equal(catalog.a, 'new');
	assert.deepEqual(updated, ['a']);
});

check('a value Topify customised stays', () => {
	const { catalog, updated } = merge({ en: { a: 'A' }, bases: [{ a: 'old' }], up: { a: 'new' }, ours: { a: 'mine' } });

	assert.equal(catalog.a, 'mine');
	assert.deepEqual(updated, []);
});

check('a Topify-only value stays when no base has the key', () => {
	const ours = json({ a: 'mine' });

	const { text, added, updated } = mergeText({ en: { a: 'A' }, bases: [{}], up: { a: 'theirs' }, ours });

	assert.equal(text, ours);
	assert.deepEqual([added, updated], [[], []]);
});

check('a key whose upstream English differs is held back, then taken once the English matches', () => {
	const en = { a: 'A', g: { b: 'B' } };
	const upEn = { a: 'A, reworded', g: { b: 'B, reworded' } };
	const up = { a: 'a1', g: { b: 'b1' } };
	const ours = { a: 'a0' };

	const held = merge({ en, upEn, bases: [{ a: 'a0' }], up, ours });
	const later = merge({ en: upEn, bases: [{ a: 'a0' }, up], up, ours: held.catalog });

	assert.equal(held.catalog, ours, 'nothing changes while the English differs');
	assert.deepEqual([held.added, held.updated, held.heldBack], [[], [], ['a', 'g.b']]);
	assert.deepEqual(later.catalog, { a: 'a1', g: { b: 'b1' } });
	assert.deepEqual([later.added, later.updated, later.heldBack], [['g.b'], ['a'], []]);
});

check('keys not in en.json neither come in nor change', () => {
	const { catalog, added, updated } = merge({
		en: { a: 'A' },
		bases: [{ a: 'x', legacy: 'l0' }],
		up: { a: 'x', legacy: 'l1', removedFeature: 'r1' },
		ours: { a: 'x', legacy: 'l0' }
	});

	assert.deepEqual(catalog, { a: 'x', legacy: 'l0' });
	assert.deepEqual([added, updated], [[], []]);
});

check('a key upstream deleted stays in ours', () => {
	const { catalog } = merge({ en: { a: 'A', b: 'B' }, bases: [{ a: 'x', b: 'y' }], up: { a: 'x' }, ours: { a: 'x', b: 'y' } });

	assert.deepEqual(catalog, { a: 'x', b: 'y' });
});

check('an empty upstream value is no translation: it neither adds nor replaces', () => {
	const { catalog, added, updated } = merge({ en: { a: 'A', b: 'B' }, bases: [{ a: 'x' }], up: { a: '', b: '' }, ours: { a: 'x' } });

	assert.deepEqual(catalog, { a: 'x' });
	assert.deepEqual([added, updated], [[], []]);
});

check('upstream values that are not strings are ignored', () => {
	const en = { a: 'A', b: 'B', c: 'C', d: 'D' };
	const ours = { d: 'd0' };

	const { catalog } = merge({ en, bases: [{ d: 'd0' }], up: { a: 5, b: null, c: ['c1'], d: true }, ours });

	assert.equal(catalog, ours);
});

check('a string where en.json has a group, or a group where it has a string, is left alone', () => {
	const en = { g: { a: 'A' }, s: 'S' };

	const upWrong = merge({ en, up: { g: 'g1', s: { a: 's1' } }, ours: {} });
	const oursWrong = merge({ en, bases: [{ s: { a: 'x' } }], up: { g: { a: 'a1' }, s: 's1' }, ours: { g: 'mine', s: { a: 'x' } } });

	assert.deepEqual(upWrong.catalog, {}, 'upstream of the wrong shape brings nothing');
	assert.deepEqual(oursWrong.catalog, { g: 'mine', s: { a: 'x' } }, 'ours of the wrong shape is kept as it is');
	assert.deepEqual([oursWrong.added, oursWrong.updated], [[], []]);
});

check('keys named __proto__ and constructor are ordinary keys', () => {
	const en = JSON.parse('{"__proto__": "P", "constructor": {"name": "N"}}');
	const up = JSON.parse('{"__proto__": "p1", "constructor": {"name": "n1"}}');

	const { catalog, added } = merge({ en, up, ours: {} });

	assert.equal(Object.getPrototypeOf(catalog), Object.prototype);
	assert.equal(JSON.stringify(catalog), '{"__proto__":"p1","constructor":{"name":"n1"}}');
	assert.deepEqual(added, ['__proto__', 'constructor.name']);
});

check('only a catalog own keys count, never inherited ones', () => {
	const up = Object.create({ a: 'inherited' });

	const { catalog, added } = merge({ en: { a: 'A' }, up, ours: {} });

	assert.deepEqual([catalog, added], [{}, []]);
});

check('nested objects merge key by key, and a missing group comes in with only en.json keys', () => {
	const en = { g: { a: 'A', b: 'B' }, h: { c: 'C' }, i: 'I' };
	const ours = { g: { a: 'a0' }, i: 'i0' };
	const before = structuredClone(ours);

	const { catalog, added, updated } = merge({
		en,
		bases: [{ g: { a: 'a0' }, i: 'i0' }],
		up: { g: { a: 'a1', b: 'b1' }, h: { c: 'c1', stale: 's1' }, i: 'i0' },
		ours
	});

	assert.deepEqual(Object.keys(catalog), ['g', 'h', 'i']);
	assert.deepEqual(catalog.g, { a: 'a1', b: 'b1' });
	assert.deepEqual(catalog.h, { c: 'c1' });
	assert.deepEqual([added, updated], [['g.b', 'h.c'], ['g.a']]);
	assert.deepEqual(ours, before, 'the inputs are not modified');
});

check('a group upstream has nothing usable in is neither added empty nor rewritten', () => {
	const en = { g: { a: 'A' } };
	const ours = { h: 'x' };
	const oddlyLaidOut = '{ "h": "x" }\n';

	const { catalog } = merge({ en, up: { g: { a: '', z: 'z1' } }, ours });
	const { text } = mergeText({ en, up: { g: { a: '', z: 'z1' } }, ours: oddlyLaidOut });

	assert.equal(catalog, ours);
	assert.equal(text, oddlyLaidOut);
});

check('nothing to take leaves the text byte-identical', () => {
	const ours = json({ g: { b: 'mine' }, a: 'x', legacy: 'l' }, '\r\n');

	const { text, added, updated } = mergeText({
		en: { a: 'A', g: { b: 'B' } },
		bases: [{ a: 'x', g: { b: 'b0' } }],
		up: { a: 'x', g: { b: 'b1' } },
		ours
	});

	assert.equal(text, ours);
	assert.deepEqual([added, updated], [[], []]);
});

check('a change is written with the file\'s CRLF line endings, tabs and final newline', () => {
	const ours = '{\r\n\t"a": "x",\r\n\t"g": {\r\n\t\t"b": "b0"\r\n\t}\r\n}\r\n';

	const { text } = mergeText({
		en: { a: 'A', g: { b: 'B', c: 'C' } },
		bases: [{ a: 'x', g: { b: 'b0' } }],
		up: { a: 'x', g: { b: 'b1', c: 'c1' } },
		ours
	});

	assert.equal(text, '{\r\n\t"a": "x",\r\n\t"g": {\r\n\t\t"b": "b1",\r\n\t\t"c": "c1"\r\n\t}\r\n}\r\n');
});

check('a file without a final newline stays without one', () => {
	const { text } = mergeText({ en: { a: 'A' }, bases: [{ a: 'x' }], up: { a: 'y' }, ours: '{\n\t"a": "x"\n}' });

	assert.equal(text, '{\n\t"a": "y"\n}');
});

check('a file not laid out as the catalogs are is refused rather than reformatted', () => {
	assert.throws(() => mergeText({ en: { a: 'A' }, bases: [{ a: 'x' }], up: { a: 'y' }, ours: '{ "a": "x" }\n' }), /laid out/);
});

check('a byte order mark or broken JSON is refused, naming the version', () => {
	assert.throws(() => mergeText({ en: { a: 'A' }, up: { a: 'y' }, ours: `${String.fromCharCode(0xfeff)}{\n\t"a": "x"\n}\n` }), /ours.*byte order mark/);
	assert.throws(
		() => mergeLocaleText({ en: json({ a: 'A' }), upEn: json({ a: 'A' }), bases: [], up: '{"a": ', ours: '{}' }),
		/upstream.*not valid JSON/
	);
});

check('an excluded key is not added, nor anything in an excluded group', () => {
	const en = { a: 'A', b: 'B', g: { c: 'C' } };

	const { catalog, added } = merge({ en, up: { a: 'a1', b: 'b1', g: { c: 'c1' } }, ours: {}, skip: new Set(['b', 'g']) });

	assert.deepEqual([catalog, added], [{ a: 'a1' }, ['a']]);
});

check('an excluded key is not updated', () => {
	const ours = { a: 'old' };

	const { catalog, updated } = merge({ en: { a: 'A' }, bases: [{ a: 'old' }], up: { a: 'new' }, ours, skip: new Set(['a']) });

	assert.equal(catalog, ours);
	assert.deepEqual(updated, []);
});

check('a value restored on purpose, or emptied to show English, holds once excluded', () => {
	const en = { a: 'A', e: 'E' };
	const bases = [{ a: 'good', e: 'e0' }, { a: 'bad', e: 'e0' }];
	const up = { a: 'bad', e: 'e0' };
	const ours = { a: 'good', e: '' };

	const unguarded = merge({ en, bases, up, ours });
	const guarded = merge({ en, bases, up, ours, skip: new Set(['a', 'e']) });

	assert.deepEqual(unguarded.catalog, { a: 'bad', e: 'e0' }, 'without the entry both come back');
	assert.equal(guarded.catalog, ours);
});

check('skip entries name a language or * for all, and the other lines are left to upstream-sync.sh', () => {
	const skips = parseSkips([
		'# a comment',
		'8e3659d499a8  # a commit',
		'/^chore: bump/  # a subject',
		'l10n * settings.a  # everywhere',
		'l10n es dialogs.b\t# Spanish only\r',
		''
	].join('\n'));

	assert.deepEqual([...skipsFor(skips, 'es')].sort(), ['dialogs.b', 'settings.a']);
	assert.deepEqual([...skipsFor(skips, 'pt_BR')], ['settings.a']);
});

check('a skip entry without a key or a reason is refused', () => {
	assert.throws(() => parseSkips('l10n es  # no key'), /l10n es/);
	assert.throws(() => parseSkips('l10n es dialogs.b'), /l10n es dialogs\.b/);
});

if (failures.length > 0) throw new Error(`${failures.length} l10n merge checks failed`);
console.log('ok');

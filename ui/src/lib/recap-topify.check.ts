// Self-check: the Recap, ported from upstream Limusic, wears Topify's name and mark, run by
// `pnpm test`:
//
//     node --experimental-strip-types ui/src/lib/recap-topify.check.ts
//
// What it guards: the Recap's slides and its share card are upstream's, and every upstream fix to
// them is cherry-picked in. `scripts/rebrand.pl` renames "Limusic" but keeps `limusic.app` in app
// code, and a pick can bring upstream's logo paths back, so a saved card could leave the app
// saying Limusic. The card draws Topify's mark, names Topify in its brand face and points at
// Topify's site.
//
// @ts-nocheck: it reads the sources with node:fs, and ui/ has no Node types for svelte-check.
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

function ok(cond: boolean, what: string): void {
	if (!cond) throw new Error(`FAIL: ${what}`);
}

const lib = dirname(fileURLToPath(import.meta.url));
const read = (...p: string[]) => readFileSync(join(lib, ...p), 'utf8');

const sources = [
	...readdirSync(join(lib, 'components'))
		.filter((f) => /^Recap.*\.svelte$/.test(f))
		.map((f) => ['components', f]),
	...readdirSync(lib)
		.filter((f) => /^recap.*\.ts$/.test(f) && !f.endsWith('.check.ts'))
		.map((f) => [f])
];
ok(sources.length >= 6, `the Recap's files are where this looks (found ${sources.length})`);
for (const p of sources) ok(!/limusic/i.test(read(...p)), `no "Limusic" in ${p.join('/')}`);

const en = JSON.parse(read('locales', 'en.json'));
ok(!/limusic/i.test(JSON.stringify(en.recap)), 'no "Limusic" in en.json\'s recap strings');

const card = read('recapcard.ts');
ok(card.includes("'kreskon.github.io/Topify'"), "the card's footer points at Topify's site");
ok(/\bSILHOUETTE\b/.test(card) && !/\b(RIND|NOTE)\b/.test(card), "the card draws Topify's mark");
ok(/fillText\('Topify'/.test(card) && card.includes("'Syne Variable'"), 'the wordmark is Topify in Syne');
ok(read('components', 'Recap.svelte').includes('topify-recap-${year}.png'), 'the saved file is topify-recap-<year>.png');

// Russian is Topify's own translation (upstream has none for the Recap yet): every English key,
// with the same `{placeholders}`, or a slide would print a raw `{year}` or fall back mid-story.
const ru = JSON.parse(read('locales', 'ru.json'));
const flat = (o, p = '') =>
	Object.entries(o ?? {}).flatMap(([k, v]) => (typeof v === 'object' ? flat(v, `${p}${k}.`) : [[`${p}${k}`, v]]));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join();
const ruRecap = new Map(flat(ru.recap));
for (const [key, value] of flat(en.recap)) {
	const mine = ruRecap.get(key);
	ok(typeof mine === 'string' && mine.trim() !== '', `ru.json has recap.${key}`);
	ok(holes(mine) === holes(value), `ru recap.${key} keeps {${holes(value)}}`);
	// A Russian long date already ends in "г." ("1 января 2026 г."): a full stop after it doubles.
	ok(!/\{date\}\./.test(mine), `ru recap.${key} puts no full stop after {date}`);
}
// Words set beside a bare number that Intl formats: Russian declines a noun by the number's last
// digits, so these must read right for 1, 2 and 5 alike. The card's caption sits under the minute
// count, so no full "минут(а/ы)"; the time slide's lead runs into "9 031 минута" in the nominative,
// so it ends where a nominative follows ("— это").
ok(!/минут/i.test(ru.recap.card_minutes), 'ru recap.card_minutes agrees with any minute count');
ok(/(—|это)$/.test(ru.recap.time_lead.trim()), 'ru recap.time_lead runs into a nominative count');

console.log('ok');

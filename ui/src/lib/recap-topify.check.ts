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

console.log('ok');

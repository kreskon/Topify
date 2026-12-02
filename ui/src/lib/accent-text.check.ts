// Self-check: text drawn on the solid accent (`bg-primary`) uses the accent's own foreground,
// run by `pnpm test`:
//
//     node --experimental-strip-types ui/src/lib/accent-text.check.ts
//
// What it guards: theme.svelte.ts picks `--primary-foreground` for legibility on whatever accent
// the theme or the user sets. A hand-rolled button that paints `bg-primary` with `text-foreground`
// (or plain white or black) instead reads fine on one accent and vanishes on another: the album
// page's Play button was white on white with a light accent. Tints (`bg-primary/10`) and
// state variants (`hover:bg-primary`) are left alone.
//
// @ts-nocheck: it reads the sources with node:fs, and ui/ has no Node types for svelte-check.
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

function ok(cond: boolean, what: string): void {
	if (!cond) throw new Error(`FAIL: ${what}`);
}

// A class token on its own: start of string or whitespace/quote before, whitespace/quote after.
const token = (name: string) => new RegExp(`(?:^|[\\s"'\`{])${name}(?=$|[\\s"'\`}])`);
const SOLID_ACCENT = token('bg-primary');
const WRONG_TEXT = token('text-(?:foreground|white|black)');

/** The class lists in a line that put fixed text colours on the solid accent. */
export function offending(line: string): boolean {
	return SOLID_ACCENT.test(line) && WRONG_TEXT.test(line);
}

ok(offending('class="rounded-full text-foreground bg-primary px-6"'), 'catches text-foreground on bg-primary');
ok(offending('class="bg-primary text-white"'), 'catches text-white on bg-primary');
ok(!offending('class="bg-primary text-primary-foreground"'), 'passes the accent foreground');
ok(!offending('class="bg-primary/10 text-foreground"'), 'passes a tint');
ok(!offending('class="hover:bg-primary text-foreground"'), 'passes a state variant');
ok(!offending('class="bg-primary-foreground text-foreground"'), 'passes bg-primary-foreground');

const src = join(dirname(fileURLToPath(import.meta.url)), '..');
const hits: string[] = [];
for (const f of readdirSync(src, { recursive: true })) {
	if (!f.endsWith('.svelte')) continue;
	readFileSync(join(src, f), 'utf8')
		.split('\n')
		.forEach((line, i) => {
			if (offending(line)) hits.push(`${f}:${i + 1}`);
		});
}
ok(hits.length === 0, `text on bg-primary must use text-primary-foreground:\n  ${hits.join('\n  ')}`);
console.log('ok');

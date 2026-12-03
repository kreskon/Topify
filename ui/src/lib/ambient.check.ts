// Self-check for the ambient light's blur kernel in `ambient.ts`:
//
//     node --experimental-strip-types ui/src/lib/ambient.check.ts
//
// The glow is blended into itself every frame, so a kernel whose weights don't sum to one brightens
// or darkens it on every pass. Prints "ok" and exits 0, or throws on the first broken invariant.
//
// @ts-nocheck: it reads layout.css with node:fs, and ui/ has no Node types for svelte-check.
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { kernel, pictureRadius, PICTURE_RADIUS_SCALE } from './ambient.ts';

function ok(cond: boolean, what: string): void {
	if (!cond) throw new Error(`FAIL: ${what}`);
}

const k = kernel(3);
ok(k.offs.length === 5 && k.wts.length === 5, "sigma 3 fits the shader's five paired taps");
const sum = k.w0 + 2 * k.wts.reduce((a, b) => a + b, 0);
ok(Math.abs(sum - 1) < 1e-9, `weights sum to one (got ${sum})`);
ok(
	k.offs.every((o, i) => o > 2 * i + 1 - 1e-9 && o < 2 * i + 2 + 1e-9),
	'each paired tap lands between its two texels'
);
ok(
	k.wts.every((w, i) => i === 0 || w < k.wts[i - 1]),
	'weights fall away from the centre'
);
// The glow's cut-out follows the picture's rounded corners at every Roundness (upstream #411): the
// picture is `rounded-2xl`, which layout.css sizes off the theme's --radius, so a fixed 1rem cut
// left dark wedges between the two curves on a rounder theme.
ok(Math.abs(pictureRadius(0.45, 16) - 12.96) < 1e-9, 'the default 0.45rem theme cuts 12.96px corners');
ok(Math.abs(pictureRadius(1.5, 16) - 43.2) < 1e-9, 'the roundest 1.5rem theme cuts 43.2px corners');
ok(pictureRadius(0, 16) === 0, 'a square theme cuts square corners');
ok(Math.abs(pictureRadius(1, 20) - 36) < 1e-9, 'a larger root font scales the corner with it');
// The scale is layout.css's: the same one, or the cut drifts off the picture's corners again.
const css = readFileSync(join(dirname(fileURLToPath(import.meta.url)), '..', 'routes', 'layout.css'), 'utf8');
ok(css.includes(`--radius-2xl: calc(var(--radius) * ${PICTURE_RADIUS_SCALE});`), `layout.css sizes rounded-2xl as --radius * ${PICTURE_RADIUS_SCALE}`);
console.log('ok');

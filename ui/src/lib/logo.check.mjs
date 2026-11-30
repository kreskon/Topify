// Self-check (see run-checks.mjs): the Topify mark is drawn from the same six pieces everywhere —
// LogoMark.svelte (in-app mark and loader), favicon.svg (titlebar, tab, Discord card), the Discord
// badge and the app icon source. Each file repeats the paths by hand, which is how two slightly
// different marks shipped before; this keeps them in step.
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, '..', '..', '..');
const read = (...p) => readFileSync(join(root, ...p), 'utf8');

const logoMark = read('ui', 'src', 'lib', 'components', 'LogoMark.svelte');
const pieces = [...logoMark.matchAll(/\bd: '([^']+)'/g)].map((m) => m[1]);
assert.equal(pieces.length, 6, 'LogoMark should list six pieces');
assert.match(logoMark, /VIEWBOX = '0 0 270 270'/, 'the mark should be square, 270x270');
const silhouette = pieces.join('');

const svgs = {
	'ui/src/lib/assets/favicon.svg': read('ui', 'src', 'lib', 'assets', 'favicon.svg'),
	'assets/discord/badge.svg': read('assets', 'discord', 'badge.svg'),
	'assets/app-icon.svg': read('assets', 'app-icon.svg')
};
for (const [name, svg] of Object.entries(svgs)) {
	const ds = new Set([...svg.matchAll(/\sd="([^"]+)"/g)].map((m) => m[1]));
	for (const p of pieces) assert.ok(ds.has(p), `${name} is missing the piece ${p}`);
	for (const d of ds) {
		assert.ok(d === silhouette || pieces.includes(d), `${name} draws a path that is not the mark: ${d}`);
	}
}

console.log('ok');

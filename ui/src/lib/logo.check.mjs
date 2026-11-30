// Self-check (see run-checks.mjs): every copy of the Topify mark outside LogoMark.svelte —
// favicon.svg (titlebar, tab, Discord card), the Discord badge and the app icon source — is
// what scripts/logo-assets.mjs builds from LogoMark's pieces today. They were once kept by hand,
// which is how two slightly different marks shipped; a stale file fails here.
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
import { build, readPieces } from '../../../scripts/logo-assets.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..');

const logoMark = readFileSync(join(root, 'ui', 'src', 'lib', 'components', 'LogoMark.svelte'), 'utf8');
assert.match(logoMark, /VIEWBOX = '0 0 270 270'/, 'the mark should be square, 270x270');

for (const [path, svg] of Object.entries(build(readPieces()))) {
	const onDisk = readFileSync(join(root, path), 'utf8').replace(/\r\n/g, '\n');
	assert.ok(onDisk === svg, `${path} is out of date: run node scripts/logo-assets.mjs`);
}

console.log('ok');

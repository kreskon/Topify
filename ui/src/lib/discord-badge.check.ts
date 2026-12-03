// Self-check: the Discord artwork badge's URL changes whenever the badge image does, run by
// `pnpm test`:
//
//     node --experimental-strip-types ui/src/lib/discord-badge.check.ts
//
// What it guards: Discord fetches the corner badge (`small_image`) through its media proxy and
// caches it by URL, for good. src-tauri/src/discord.rs serves it from the repo at a fixed path, so
// a redrawn assets/discord/badge.png kept showing the old logo on everyone's cards. The URL carries
// `?v=` and the first 12 hex digits of the image's SHA-256: a new image is a new URL, which Discord
// has never cached.
//
// @ts-nocheck: it reads the sources with node:fs, and ui/ has no Node types for svelte-check.
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

function ok(cond: boolean, what: string): void {
	if (!cond) throw new Error(`FAIL: ${what}`);
}

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..');
const discord = readFileSync(join(root, 'src-tauri', 'src', 'discord.rs'), 'utf8');
const png = readFileSync(join(root, 'assets', 'discord', 'badge.png'));
const hash = createHash('sha256').update(png).digest('hex').slice(0, 12);

const url = discord.match(/const BADGE_URL: &str =\s*"([^"]+)"/)?.[1];
ok(url !== undefined, 'discord.rs declares BADGE_URL');
ok(url.startsWith('https://raw.githubusercontent.com/kreskon/Topify/master/assets/discord/badge.png'), 'BADGE_URL serves assets/discord/badge.png from master');
ok(url.endsWith(`?v=${hash}`), `BADGE_URL ends in ?v=${hash} (badge.png's SHA-256), so Discord fetches the current image`);

// The Settings preview shows the badge friends see: the same URL, or it shows a stale copy too.
const preview = readFileSync(join(root, 'ui', 'src', 'lib', 'discord.ts'), 'utf8').match(/export const BADGE_URL =\s*'([^']+)'/)?.[1];
ok(preview === url, `discord.ts's BADGE_URL (${preview}) is discord.rs's (${url})`);

console.log('ok');

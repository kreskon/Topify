// Self-check for the saved-theme migration (`theme-migrate.ts`), run by run-checks.mjs:
//
//     node --experimental-strip-types ui/src/lib/theme-migrate.check.ts
//
// Prints "ok" and exits 0, or throws on the first broken expectation.
import { migrateFont, migrateThemeId } from './theme-migrate.ts';

const ok = (cond: boolean, what: string) => {
	if (!cond) throw new Error(`FAIL: ${what}`);
};

const KNOWN = ['default', 'lofi', 'nocturne', 'citypop', 'vinyl', 'ambient', 'acoustic', 'amoled', 'material'];

ok(migrateThemeId('catppuccin', KNOWN) === 'lofi', 'Catppuccin carries over to its renamed theme');
ok(migrateThemeId('tokyonight', KNOWN) === 'citypop', 'Tokyo Night carries over to its renamed theme');
ok(migrateThemeId('neon', KNOWN) === 'default', 'a removed theme falls back to the default');
ok(migrateThemeId('caffeine', KNOWN) === 'default', 'Caffeine is gone');
ok(migrateThemeId('breeze', KNOWN) === 'default', 'Breeze is gone');
ok(migrateThemeId('rose', KNOWN) === 'default', 'a legacy accent preset id falls back to the default');
ok(migrateThemeId(null, KNOWN) === 'default', 'nothing saved means the default');
ok(migrateThemeId('amoled', KNOWN) === 'amoled', 'a theme that still exists stays');
ok(migrateThemeId('vinyl', KNOWN) === 'vinyl', 'a new theme id is kept');

ok(migrateFont("'Oxanium Variable', sans-serif") === null, 'Oxanium (no Cyrillic) is dropped');
ok(migrateFont("'DM Sans Variable', sans-serif") === null, 'DM Sans (no Cyrillic) is dropped');
ok(migrateFont("'Outfit Variable', sans-serif") === null, 'Outfit (no Cyrillic) is dropped');
ok(migrateFont("'Inter Variable', sans-serif") === "'Inter Variable', sans-serif", 'a bundled font that stays is kept');
ok(migrateFont("'My Font', sans-serif") === "'My Font', sans-serif", "a user's own font file is kept");
ok(migrateFont(null) === null, 'no override stays no override');

console.log('ok');

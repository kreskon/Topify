// Self-check: Enhanced Lyrics' settings say when the system's reduced motion stops the words from
// moving, run by `pnpm test`:
//
//     node --experimental-strip-types ui/src/lib/reduced-motion.check.ts
//
// What it guards (upstream #783): LyricsView keeps every word still while the system asks apps to
// reduce motion (Windows: Settings > Accessibility > Visual effects > Animation effects), which is
// right, but the Word animation and Animation intensity settings went on looking live, so the
// feature read as broken. The settings must watch the same media query as LyricsView, say why the
// words are still, and not offer the two controls that do nothing then.
//
// @ts-nocheck: it reads the sources with node:fs, and ui/ has no Node types for svelte-check.
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

function ok(cond: boolean, what: string): void {
	if (!cond) throw new Error(`FAIL: ${what}`);
}

const lib = dirname(fileURLToPath(import.meta.url));
const read = (...p: string[]) => readFileSync(join(lib, ...p), 'utf8');
const QUERY = "new MediaQuery('prefers-reduced-motion: reduce')";

const view = read('components', 'LyricsView.svelte');
const settings = read('components', 'EnhancedLyricsSettings.svelte');
ok(view.includes(QUERY), 'LyricsView keeps words still under the reduced-motion query');
ok(settings.includes(QUERY), 'the settings watch the same query as LyricsView');
ok(
	/reducedMotion\.current\s*\?\s*t\('settings\.themes\.lyrics_anim_reduced_motion'\)/.test(settings),
	"the Word animation row says why the words are still while it holds"
);
// Only the two that move words: the highlight style and the glow still work under reduced motion.
const call = (snippet: string) =>
	settings.match(new RegExp(String.raw`\{#snippet ${snippet}\(\)\}([\s\S]*?)\{/snippet\}`))?.[1] ?? '';
ok(/reducedMotion\.current/.test(call('animPicker')), 'the animation picker is off while it holds');
ok(/reducedMotion\.current/.test(call('strengthSlider')), 'the intensity slider is off while it holds');
ok(!/reducedMotion/.test(call('stylePicker')) && !/reducedMotion/.test(call('glowSlider')), 'the style picker and the glow slider stay on');
ok(/disabled=\{off\}/.test(settings), 'the segmented buttons and the slider take the flag as disabled');

for (const lang of ['en', 'ru']) {
	const s = JSON.parse(read('locales', `${lang}.json`)).settings.themes.lyrics_anim_reduced_motion;
	ok(typeof s === 'string' && s.trim() !== '', `${lang}.json has settings.themes.lyrics_anim_reduced_motion`);
}

console.log('ok');

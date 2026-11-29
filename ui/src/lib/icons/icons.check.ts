// Self-check for the icon set (`mapping.ts`, `index.ts`, `Icon.svelte`, the brand logos and the
// app's own icons in `local/`), run by `pnpm test`:
//
//     node --experimental-strip-types ui/src/lib/icons/icons.check.ts
//
// What it guards: the UI moved from HugeIcons to Lucide by a codemod driven by ICON_MAP, and
// HugeIcons is gone, so an import of it or a dependency on it coming back fails here, and so does
// an entry pointing at a Lucide export that isn't there. And the brand logos and local icons are
// passed around as if they were Lucide icons (a settings tab takes either), so they have to answer
// to the same props.
//
// @ts-nocheck: it reads the sources with node:fs, and ui/ has no Node types for svelte-check.
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { compile } from 'svelte/compiler';
import { render } from 'svelte/server';
import { ICON_MAP } from './mapping.ts';

function ok(cond: boolean, what: string): void {
	if (!cond) throw new Error(`FAIL: ${what}`);
}

const here = dirname(fileURLToPath(import.meta.url));
const src = join(here, '../..');
const read = (...path: string[]) => readFileSync(join(...path), 'utf8');

// --- HugeIcons stays gone -----------------------------------------------------------------------
// Neither an import of `@hugeicons/*` anywhere in ui/src nor a dependency on it in package.json.
// An import is the name in quotes after `from`, `import` or `import(`, in either quote style and
// at the end of an import spread over several lines. The local icons drawn from HugeIcons name the
// package in their attribution comment, unquoted, and that has to pass.
const HUGEICONS = /\b(?:from|import)\s*\(?\s*['"]@hugeicons\//;
const pkg = '@hugeicons/core-free-icons';
for (const line of [`} from '${pkg}';`, `import { HugeiconsIcon } from "${pkg}"`, `import('${pkg}')`, `import '${pkg}';`]) {
	ok(HUGEICONS.test(line), `the import pattern catches ${line}`);
}
ok(!HUGEICONS.test(`// Path data: \`GoBackward15SecIcon\` from ${pkg} 4.3.5,`), 'the import pattern skips a comment');
const importers = readdirSync(src, { recursive: true })
	.map(String)
	.filter((f) => /\.(svelte|[cm]?[jt]s)$/.test(f) && HUGEICONS.test(read(src, f)));
ok(importers.length === 0, `files that import @hugeicons:\n  ${importers.join('\n  ')}`);
const manifest = JSON.parse(read(src, '../package.json'));
const hugeDeps = ['dependencies', 'devDependencies', 'peerDependencies', 'optionalDependencies']
	.flatMap((field) => Object.keys(manifest[field] ?? {}))
	.filter((name) => name.startsWith('@hugeicons/'));
ok(hugeDeps.length === 0, `package.json still depends on ${hugeDeps.join(', ')}`);

// --- every target exists ------------------------------------------------------------------------
// Lucide's names come from its own icon index, since node can't import a .svelte file. That index
// leaves out the aliases, which keeps deprecated names out of the map.
const lucideEntry = fileURLToPath(import.meta.resolve('@lucide/svelte'));
const lucide = new Set(
	[...read(dirname(lucideEntry), 'icons/index.js').matchAll(/export \{ default as (\w+) \}/g)].map((m) => m[1])
);
ok(lucide.size > 1000, 'found the Lucide icon index');

// A brand or local target has to be a component that `$lib/icons` exports, backed by a file that
// is there: a logo in brands/, one of the app's own icons in local/.
const BRAND = 'brand:';
const LOCAL = 'local:';
const FOLDER: Record<string, string> = { [BRAND]: 'brands', [LOCAL]: 'local' };
const index = read(here, 'index.ts');
const exported = new Set(
	[...index.matchAll(/export \{([^}]*)\}/g)].flatMap((m) => m[1].split(',').map((s) => s.trim()))
);
const ownFile = (prefix: string, name: string): string | undefined => {
	const re = new RegExp(`import ${name} from '\\./(${FOLDER[prefix]}/\\w+\\.svelte)'`);
	const file = index.match(re)?.[1];
	return file && exported.has(name) && existsSync(join(here, file)) ? file : undefined;
};
const prefixOf = (to: string) => [BRAND, LOCAL].find((p) => to.startsWith(p));
const dangling = Object.entries(ICON_MAP)
	.filter(([, to]) => {
		const prefix = prefixOf(to);
		return prefix ? !ownFile(prefix, to.slice(prefix.length)) : !lucide.has(to);
	})
	.map(([from, to]) => `${from} → ${to}`);
ok(dangling.length === 0, `ICON_MAP targets that don't exist:\n  ${dangling.join('\n  ')}`);

// --- a brand logo renders wherever a Lucide icon does -------------------------------------------
// Compiled for the server and rendered: as close as a node script gets to mounting one. Node can't
// import a .svelte file, so a load hook compiles each one as it is imported, the app's and
// Lucide's alike (an icon built on Lucide pulls in its whole index, a few seconds' work).
registerHooks({
	load(url, context, nextLoad) {
		if (!url.startsWith('file:') || !url.endsWith('.svelte')) return nextLoad(url, context);
		const file = fileURLToPath(url);
		const runes = file.split(/[/\\]/).includes('node_modules') ? undefined : true; // as vite.config.ts
		const { js } = compile(readFileSync(file, 'utf8'), { generate: 'server', runes, filename: file });
		return { format: 'module', source: js.code, shortCircuit: true };
	}
});
const load = async (file: string) => (await import(`./${file}`)).default;
const Icon = await load('Icon.svelte');
const targets = (prefix: string) =>
	new Set(
		Object.values(ICON_MAP)
			.filter((to) => to.startsWith(prefix))
			.map((to) => to.slice(prefix.length))
	);
const brands = targets(BRAND);
ok(brands.size === 4, 'the four brand logos are mapped');
for (const name of brands) {
	const Logo = await load(ownFile(BRAND, name)!);
	const plain = render(Logo).body;
	ok(plain.includes('width="24"') && plain.includes('height="24"'), `${name} is 24px by default`);
	ok(plain.includes('fill="currentColor"'), `${name} takes the text colour by default`);
	ok(plain.includes('role="img"') && plain.includes('aria-hidden="true"'), `${name} is decorative`);
	ok(/<path d="M[^"]+"/.test(plain), `${name} carries its path`);

	// Through the wrapper, with what a Lucide icon would be handed.
	const props = { icon: Logo, size: 16, color: '#1db954', class: 'h-4 w-4', strokeWidth: 1.5 };
	const sized = render(Icon, { props }).body;
	ok(sized.includes('width="16"') && sized.includes('height="16"'), `${name} takes size`);
	ok(sized.includes('fill="#1db954"'), `${name} takes color`);
	ok(sized.includes('class="h-4 w-4"'), `${name} takes class`);
	ok(!/stroke/i.test(sized), `${name} accepts strokeWidth and ignores it`);
}

// --- so does a local icon, drawn with a stroke like Lucide's -------------------------------------
const locals = targets(LOCAL);
ok(
	locals.size === 3 && ['GoBackward15', 'GoForward15', 'UserLove'].every((name) => locals.has(name)),
	'the two 15-second skips and the follow icon are mapped'
);
for (const name of locals) {
	const Glyph = await load(ownFile(LOCAL, name)!);
	const plain = render(Glyph).body;
	ok(plain.includes('width="24"') && plain.includes('height="24"'), `${name} is 24px by default`);
	ok(plain.includes('stroke="currentColor"') && plain.includes('fill="none"'), `${name} is a stroke in the text colour`);
	ok(plain.includes('stroke-width="2"'), `${name} has Lucide's stroke width by default`);
	ok(plain.includes('aria-hidden="true"'), `${name} is decorative`);
	ok(/<path d="M[^"]+"/.test(plain), `${name} carries its paths`);
	// Like a Lucide icon, it stops hiding itself once it is given a name or a role.
	for (const [attr, value] of [['aria-label', 'Skip'], ['title', 'Skip'], ['role', 'img']]) {
		const named = render(Glyph, { props: { [attr]: value } }).body;
		ok(named.includes(`${attr}="${value}"`) && !named.includes('aria-hidden'), `${name} is not hidden with ${attr}`);
	}

	const props = { icon: Glyph, size: 16, color: '#1db954', class: 'h-4 w-4', strokeWidth: 1.5 };
	const sized = render(Icon, { props }).body;
	ok(sized.includes('width="16"') && sized.includes('height="16"'), `${name} takes size`);
	ok(sized.includes('stroke="#1db954"'), `${name} takes color`);
	ok(sized.includes('class="h-4 w-4"'), `${name} takes class`);
	ok(sized.includes('stroke-width="1.5"'), `${name} takes strokeWidth`);
}

// --- and so do the two put together from Lucide's own parts --------------------------------------
// DynamicShuffle is Lucide's Shuffle with a star in place of one stroke, Suggested is Lucide's
// Sparkle. What they add to Lucide is a fill: the star is solid in the icon's colour, with no
// outline, which at 12 px would close up its arms.
const svgTag = (html: string) => html.match(/<svg [^>]*>/)?.[0] ?? '';
const paths = (html: string) => [...html.matchAll(/<path [^>]*>/g)].map((m) => m[0]);
const handed = { size: 16, color: '#1db954', class: 'h-4 w-4', strokeWidth: 1.5 };
const takesProps = (name: string, svg: string) => {
	ok(svg.includes('width="16"') && svg.includes('height="16"'), `${name} takes size`);
	ok(/ class="[^"]*\bh-4 w-4"/.test(svg), `${name} takes class`);
	ok(svg.includes('stroke-width="1.5"'), `${name} takes strokeWidth`);
};

const DynamicShuffle = await load(ownFile(LOCAL, 'DynamicShuffle')!);
for (const [color, html] of [
	['currentColor', render(DynamicShuffle).body],
	['#1db954', render(Icon, { props: { icon: DynamicShuffle, ...handed } }).body]
]) {
	const svg = svgTag(html);
	ok(svg.includes(`stroke="${color}"`) && svg.includes('fill="none"'), `DynamicShuffle strokes in ${color}`);
	ok(svg.includes('aria-hidden="true"'), 'DynamicShuffle is decorative');
	const all = paths(html);
	const stars = all.filter((p) => p.includes(' fill='));
	ok(all.length === 5 && stars.length === 1, 'DynamicShuffle is four strokes and a star');
	ok(stars[0].includes(`fill="${color}"`) && stars[0].includes('stroke="none"'), `its star is solid ${color}`);
	if (color !== 'currentColor') takesProps('DynamicShuffle', svg);
}

const Suggested = await load(ownFile(LOCAL, 'Suggested')!);
for (const [color, html] of [
	['currentColor', render(Suggested).body],
	['#1db954', render(Icon, { props: { icon: Suggested, ...handed } }).body]
]) {
	const svg = svgTag(html);
	ok(svg.includes(`fill="${color}"`) && svg.includes('stroke="none"'), `Suggested is solid ${color}, no outline`);
	ok(svg.includes('aria-hidden="true"'), 'Suggested is decorative');
	ok(paths(html).length === 1, 'Suggested is the one star');
	if (color !== 'currentColor') takesProps('Suggested', svg);
}

console.log('ok');

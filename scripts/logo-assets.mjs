// Builds every copy of the Topify mark that LogoMark.svelte doesn't draw live:
//
//   ui/src/lib/assets/favicon.svg   the flat mark (titlebar, browser tab, Discord card)
//   assets/discord/badge.svg        the mark on the badge's dark disc
//   assets/app-icon.svg             the app icon: the mark raised on a round near-black plate
//
// then renders them with `cargo tauri icon`: src-tauri/icons, the tray's mark
// (src-tauri/icons/tray.png), the website's favicon and logo, the badge PNG, and the Windows
// installer's pictures (src-tauri/windows/installer-*.bmp).
//
//     node scripts/logo-assets.mjs
//
// The pieces come from LogoMark.svelte; ui/src/lib/logo.check.mjs fails when a file here is stale.
import { copyFileSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');

/** The mark's six pieces, as LogoMark.svelte lists them. */
export function readPieces() {
	const src = readFileSync(join(ROOT, 'ui', 'src', 'lib', 'components', 'LogoMark.svelte'), 'utf8');
	const pieces = [...src.matchAll(/\bd: '([^']+)'/g)].map((m) => m[1]);
	if (pieces.length !== 6) throw new Error(`LogoMark.svelte: expected six pieces, found ${pieces.length}`);
	return pieces;
}

// Lightest to darkest.
const PINK = ['#FE8EBE', '#FF54A5', '#EB1287', '#C2026B'];

/** The pink at `t` (0 lightest … 1 darkest), straight between the four. */
function ramp(t) {
	const x = Math.min(1, Math.max(0, t)) * (PINK.length - 1);
	const i = Math.min(PINK.length - 2, Math.floor(x));
	const [a, b] = [PINK[i], PINK[i + 1]].map((h) => [1, 3, 5].map((k) => parseInt(h.slice(k, k + 2), 16)));
	const mix = a.map((v, k) => Math.round(v + (b[k] - v) * (x - i)));
	return '#' + mix.map((v) => v.toString(16).padStart(2, '0')).join('').toUpperCase();
}

// The colour runs clockwise round the pinwheel, light from the 10:30 ray back to dark at it; that
// ray crosses only empty space, so the seam never shows. SVG has no conic gradient, so it is drawn
// as thin wedges from the centre, clipped to the mark. Each wedge reaches over the whole next one,
// which is drawn on top: no pixel is left to two half-covering edges, which would show the
// background through as moiré. The silhouette underneath fills the mark's own antialiased edge.
function conic(silhouette, clipId) {
	const N = 120, R = 220, C = 135, START = 225, STEP = 360 / N;
	const at = (deg) => {
		const r = (deg * Math.PI) / 180;
		return `${(C + R * Math.cos(r)).toFixed(2)} ${(C + R * Math.sin(r)).toFixed(2)}`;
	};
	const wedges = [];
	for (let i = 0; i < N; i++) {
		// The mark spans about 8%–92% of the turn: the four pinks are stretched over that.
		const t = ((i + 0.5) / N - 0.08) / 0.84;
		wedges.push(`<path d="M${C} ${C}L${at(START + i * STEP)}L${at(START + Math.min(i + 2, N) * STEP)}Z" fill="${ramp(t)}"/>`);
	}
	return `<path d="${silhouette}" fill="${ramp(0.5)}"/>\n<g clip-path="url(#${clipId})">\n${wedges.join('\n')}\n</g>`;
}

/** Each file's path from the repo root, and its content. */
export function build(pieces) {
	const sil = pieces.join('');
	const clip = `<clipPath id="mark"><path d="${sil}"/></clipPath>`;
	const mark = conic(sil, 'mark');
	return {
		'ui/src/lib/assets/favicon.svg': `<svg width="270" height="270" viewBox="0 0 270 270" fill="none" xmlns="http://www.w3.org/2000/svg">
<!-- Built by scripts/logo-assets.mjs from LogoMark.svelte's pieces: edit those, not this. -->
<defs>${clip}</defs>
${mark}
</svg>
`,
		'assets/discord/badge.svg': `<svg width="512" height="512" viewBox="0 0 512 512" xmlns="http://www.w3.org/2000/svg">
<!-- Built by scripts/logo-assets.mjs from LogoMark.svelte's pieces: edit those, not this. -->
<defs>${clip}</defs>
<circle cx="256" cy="256" r="256" fill="#141218"/>
<g transform="translate(256 256) scale(0.9111) translate(-135 -135)">
${mark}
</g>
</svg>
`,
		'assets/app-icon.svg': `<svg width="1024" height="1024" viewBox="0 0 1024 1024" xmlns="http://www.w3.org/2000/svg">
<!-- Built by scripts/logo-assets.mjs from LogoMark.svelte's pieces: edit those, not this. The mark at x2
     (540 px), lifted 4 px off centre to sit over its own shadow, on a round near-black plate. -->
<defs>
  <linearGradient id="plate-fill" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#34333a"/><stop offset=".5" stop-color="#151417"/><stop offset="1" stop-color="#050506"/>
  </linearGradient>
  <radialGradient id="dome" cx=".5" cy=".1" r=".8">
    <stop offset="0" stop-color="#fff" stop-opacity=".1"/><stop offset="1" stop-color="#fff" stop-opacity="0"/>
  </radialGradient>
  <linearGradient id="rim" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#fff" stop-opacity=".32"/><stop offset=".45" stop-color="#fff" stop-opacity=".03"/><stop offset="1" stop-color="#fff" stop-opacity=".08"/>
  </linearGradient>
  <linearGradient id="gloss" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="0" y2="270">
    <stop offset="0" stop-color="#fff" stop-opacity=".24"/><stop offset=".5" stop-color="#fff" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity=".16"/>
  </linearGradient>
  ${clip}
  <filter id="plate-shadow" x="-10%" y="-10%" width="120%" height="125%" color-interpolation-filters="sRGB">
    <feDropShadow dx="0" dy="8" stdDeviation="8" flood-color="#000" flood-opacity=".4"/>
  </filter>
  <!-- Raised mark: a soft light along its top edges, a shade along its bottom edges, a shadow under it. -->
  <filter id="emboss" x="-20%" y="-20%" width="140%" height="150%" color-interpolation-filters="sRGB">
    <feOffset in="SourceAlpha" dy="8" result="down"/>
    <feComposite in="SourceAlpha" in2="down" operator="out"/>
    <feGaussianBlur stdDeviation="2.5" result="top-edge"/>
    <feFlood flood-color="#fff" flood-opacity=".5"/>
    <feComposite in2="top-edge" operator="in"/>
    <feComposite in2="SourceAlpha" operator="in" result="light"/>
    <feOffset in="SourceAlpha" dy="-10" result="up"/>
    <feComposite in="SourceAlpha" in2="up" operator="out"/>
    <feGaussianBlur stdDeviation="4" result="bottom-edge"/>
    <feFlood flood-color="#3a0020" flood-opacity=".38"/>
    <feComposite in2="bottom-edge" operator="in"/>
    <feComposite in2="SourceAlpha" operator="in" result="shade"/>
    <feGaussianBlur in="SourceAlpha" stdDeviation="14"/>
    <feOffset dy="16" result="drop"/>
    <feFlood flood-color="#000" flood-opacity=".55"/>
    <feComposite in2="drop" operator="in" result="shadow"/>
    <feMerge><feMergeNode in="shadow"/><feMergeNode in="SourceGraphic"/><feMergeNode in="shade"/><feMergeNode in="light"/></feMerge>
  </filter>
</defs>
<circle cx="512" cy="512" r="460" fill="url(#plate-fill)" filter="url(#plate-shadow)"/>
<circle cx="512" cy="512" r="460" fill="url(#dome)"/>
<circle cx="512" cy="512" r="457" fill="none" stroke="url(#rim)" stroke-width="6"/>
<g filter="url(#emboss)">
<g transform="translate(242 238) scale(2)">
${mark}
<rect width="270" height="270" fill="url(#gloss)" clip-path="url(#mark)"/>
</g>
</g>
</svg>
`
	};
}

function tauriIcon(input, out, pngSizes) {
	const args = ['tauri', 'icon', input, '-o', out, ...(pngSizes ? ['--png', pngSizes] : [])];
	execFileSync('cargo', args, { cwd: ROOT, stdio: 'inherit' });
}

const TRAY = 'tray.png';

function renderPngs() {
	const tmp = mkdtempSync(join(tmpdir(), 'topify-logo-'));
	try {
		// tauri makes every platform's set; keep only the files src-tauri/icons already has.
		tauriIcon('assets/app-icon.svg', join(tmp, 'app'));
		const icons = join(ROOT, 'src-tauri', 'icons');
		for (const f of readdirSync(icons)) {
			if (f !== TRAY) copyFileSync(join(tmp, 'app', f), join(icons, f));
		}

		// The tray takes the flat mark edge to edge, not the app icon: on its plate the mark is
		// about half the icon's width, which at the tray's 16px is a dot (appicon.rs).
		tauriIcon('ui/src/lib/assets/favicon.svg', join(tmp, 'tray'), '256');
		copyFileSync(join(tmp, 'tray', '256x256.png'), join(icons, TRAY));

		tauriIcon('ui/src/lib/assets/favicon.svg', join(tmp, 'web'), '32,128');
		copyFileSync(join(tmp, 'web', '32x32.png'), join(ROOT, 'website', 'public', 'favicon.png'));
		copyFileSync(join(tmp, 'web', '128x128.png'), join(ROOT, 'website', 'src', 'assets', 'logo.png'));

		tauriIcon('assets/discord/badge.svg', join(tmp, 'badge'), '512');
		copyFileSync(join(tmp, 'badge', '512x512.png'), join(ROOT, 'assets', 'discord', 'badge.png'));
	} finally {
		rmSync(tmp, { recursive: true, force: true });
	}
}

// The sidebar's mosaic: tiles densest at the top right, deep plum through the four pinks, fading to
// light grey and white towards the bottom left. Seeded, so every run draws the same tiles.
const MOSAIC = [[0, '#f4f4f5'], [0.22, '#fbe6ef'], [0.4, PINK[0]], [0.56, PINK[1]], [0.7, PINK[2]], [0.84, PINK[3]], [1, '#4a0830']];

function blend(stops, t) {
	t = Math.min(1, Math.max(0, t));
	let i = 0;
	while (i < stops.length - 2 && t > stops[i + 1][0]) i++;
	const [[t0, c0], [t1, c1]] = [stops[i], stops[i + 1]];
	const [a, b] = [c0, c1].map((h) => [1, 3, 5].map((k) => parseInt(h.slice(k, k + 2), 16)));
	return '#' + a.map((v, k) => Math.round(v + ((b[k] - v) * (t - t0)) / (t1 - t0)).toString(16).padStart(2, '0')).join('');
}

/** mulberry32: a small seeded generator, uniform in [0, 1). */
function seeded(seed) {
	return () => {
		seed = (seed + 0x6d2b79f5) | 0;
		let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
		t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
	};
}

/** cols x rows tiles over a width x height strip starting at x; tile edges are whole pixels, so no seams. */
function mosaic(x, width, height, cols, rows, seed) {
	const random = seeded(seed), tiles = [];
	const edge = (i, n, size) => Math.round((i * size) / n);
	for (let j = 0; j < rows; j++) {
		for (let i = 0; i < cols; i++) {
			const t = 1.05 - (j / (rows - 1)) * 1.9 - (1 - i / (cols - 1)) * 0.5 + (random() - 0.5) * 0.36;
			const fill = t < 0 ? (random() < 0.5 ? '#f7f7f8' : '#f1f1f2') : blend(MOSAIC, t);
			const [x0, x1, y0, y1] = [edge(i, cols, width), edge(i + 1, cols, width), edge(j, rows, height), edge(j + 1, rows, height)];
			tiles.push(`<rect x="${x + x0}" y="${y0}" width="${x1 - x0}" height="${y1 - y0}" fill="${fill}"/>`);
		}
	}
	return tiles.join('\n');
}

// The Windows installer's pictures (tauri.windows.conf.json): the mosaic with the flat mark at its
// bottom left on the sidebar of the welcome and finish pages, and the app icon at the right of the
// white header on the others. NSIS takes 24-bit BMPs at 164x314 and 150x57; `cargo tauri icon` only
// renders squares, so each is drawn on a square canvas that ffmpeg (on PATH) crops to the BMP.
const INSTALLER_ART = [
	{
		file: 'installer-sidebar.bmp', size: 314, crop: '164:314:75:0',
		src: 'ui/src/lib/assets/favicon.svg', icon: [48, 93, 244],
		background: `<rect width="314" height="314" fill="#fff"/>\n${mosaic(75, 164, 314, 11, 21, 3)}`
	},
	{
		file: 'installer-header.bmp', size: 150, crop: '150:57:0:47',
		src: 'assets/app-icon.svg', icon: [46, 96, 52],
		background: '<rect width="150" height="150" fill="#fff"/>'
	}
];

export function renderInstallerArt() {
	const tmp = mkdtempSync(join(tmpdir(), 'topify-installer-'));
	try {
		for (const { file, size, crop, src, icon: [width, x, y], background } of INSTALLER_ART) {
			const href = 'data:image/svg+xml;base64,' + readFileSync(join(ROOT, src)).toString('base64');
			const svg = join(tmp, file.replace('.bmp', '.svg'));
			writeFileSync(svg, `<svg width="${size}" height="${size}" viewBox="0 0 ${size} ${size}" xmlns="http://www.w3.org/2000/svg">
${background}
<image href="${href}" x="${x}" y="${y}" width="${width}" height="${width}"/>
</svg>
`);
			const png = join(tmp, `png${size}`);
			tauriIcon(svg, png, String(size));
			const out = join(ROOT, 'src-tauri', 'windows', file);
			execFileSync('ffmpeg', ['-v', 'error', '-y', '-i', join(png, `${size}x${size}.png`), '-vf', `crop=${crop}`, '-pix_fmt', 'bgr24', out]);
		}
	} finally {
		rmSync(tmp, { recursive: true, force: true });
	}
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
	for (const [path, svg] of Object.entries(build(readPieces()))) writeFileSync(join(ROOT, path), svg);
	renderPngs();
	renderInstallerArt();
}

<script module lang="ts">
	// Topify's logo (`assets/favicon.svg`): six pieces of a pinwheel, clockwise from the top, in the
	// mark's own 270x265 units; VIEWBOX centres it in a 270x270 square, 2.5 units clear top and
	// bottom. `tone` stands in for each piece's pink in one colour, from the darkest (#C21F7A, 1) to
	// the lightest (#FF9BC8, .45), evenly by lightness. The two fillets ride with the square of their
	// colour, in one outline with it. Pieces that touch share their edge to the hundredth and never
	// overlap: being translucent, an overlap would show darker.
	export const PIECES = [
		{ d: 'M100 0H185V84H100Z', tone: 0.45 },
		{ d: 'M185 0C231.105 0 270 40.1451 270 84H185Z', tone: 0.63 },
		{
			d: 'M153.95 84H270V168H185V113.98C179.18 96.48 173.27 88.84 153.95 84Z',
			tone: 0.82
		},
		{ d: 'M85 181H170V265H85Z', tone: 1 },
		{ d: 'M85 265C39.08 265 0.57 225.01 0 181H85Z', tone: 0.63 },
		{ d: 'M0 97H85V154.83C90.31 169.36 96.14 176.45 112.15 181H0Z', tone: 1 }
	] as const;

	export const VIEWBOX = '0 -2.5 270 270';

	// Where two shapes meet, each covers the pixel on the edge only in part, so the page shows
	// through a hairline between them. One path is one shape to the rasteriser (the pieces all run
	// clockwise, so an edge two of them share cancels out): drawn first, the whole mark fills those
	// hairlines, and each piece on top is made fainter by `over` so it still ends at its tone.
	export const SILHOUETTE = PIECES.map((p) => p.d).join('');

	/** The fill-opacity that takes a piece drawn over the silhouette at `base` to `tone`. */
	export const over = (tone: number, base: number) => (tone - base) / (1 - base);

	// The silhouette is the lightest piece. Pieces of one tone go in one path, which keeps the
	// two dark squares from leaving a hairline between them.
	const BASE = Math.min(...PIECES.map((p) => p.tone));
	const LAYERS = [...new Set(PIECES.map((p) => p.tone))]
		.filter((tone) => tone > BASE)
		.map((tone) => ({
			d: PIECES.filter((p) => p.tone === tone)
				.map((p) => p.d)
				.join(''),
			opacity: over(tone, BASE)
		}));
</script>

<script lang="ts">
	// The logo in one colour (`currentColor`), for cover placeholders: inline so it takes a theme
	// token, which an <img> of the favicon can't.
	let { class: className = '' }: { class?: string } = $props();
</script>

<svg viewBox={VIEWBOX} fill="currentColor" aria-hidden="true" class={className}>
	<path d={SILHOUETTE} fill-opacity={BASE} />
	{#each LAYERS as { d, opacity } (d)}
		<path {d} fill-opacity={opacity} />
	{/each}
</svg>

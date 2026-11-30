<script module lang="ts">
	// Topify's logo (`assets/favicon.svg`): six pieces of a pinwheel, clockwise from the top, on a
	// square grid of 85-unit cells with a 100x100 opening in the middle, 270x270 in all. The corner
	// quarters are true arcs of radius 85; the two inner fillets are arcs of radius 30, tangent to the
	// edges they join. `tone` stands in for each piece's pink in one colour, from the darkest
	// (#C2026B, 1) to the lightest (#FE8EBE, .45), evenly by lightness. The two fillets ride with the
	// square of their colour, in one outline with it. Pieces that touch share their edge exactly and
	// never overlap: being translucent, an overlap would show darker. The same paths are repeated in
	// favicon.svg, the Discord badge and the app icon source; `logo.check.mjs` keeps them in step.
	export const PIECES = [
		{ d: 'M100 0H185V85H100Z', tone: 0.45 },
		{ d: 'M185 0A85 85 0 0 1 270 85H185Z', tone: 0.63 },
		{ d: 'M155 85H270V170H185V115A30 30 0 0 0 155 85Z', tone: 0.82 },
		{ d: 'M85 185H170V270H85Z', tone: 1 },
		{ d: 'M85 270A85 85 0 0 1 0 185H85Z', tone: 0.63 },
		{ d: 'M0 100H85V155A30 30 0 0 0 115 185H0Z', tone: 1 }
	] as const;

	export const VIEWBOX = '0 0 270 270';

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

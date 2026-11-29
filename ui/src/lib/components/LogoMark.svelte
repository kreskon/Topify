<script module lang="ts">
	// Topify's logo (`assets/favicon.svg`) in its 300x300 viewport: six pieces of a pinwheel,
	// clockwise from the top. `tone` stands in for each piece's pink in one colour, from the
	// darkest (#C21F7A, 1) to the lightest (#FF9BC8, .45), evenly by lightness. The two fillets ride
	// with the square of their colour, in one outline with it. Pieces that touch share their edge to
	// the hundredth and never overlap: being translucent, an overlap would show darker.
	export const PIECES = [
		{ d: 'M128.57 0H214.28V83.95H128.57Z', tone: 0.45 },
		{ d: 'M214.28 0C260.94 0 300 40.08 300 83.95H214.28Z', tone: 0.63 },
		{
			d: 'M182.76 83.95H300V167.89H214.28V114.81C208.34 96.66 202.54 88.87 182.76 83.95Z',
			tone: 0.82
		},
		{ d: 'M85.71 216.03H171.42V300H85.71Z', tone: 1 },
		{ d: 'M85.71 300C39.06 300 0 259.92 0 216.03H85.71Z', tone: 0.63 },
		{ d: 'M0 132.09H85.71V185.17C91.64 203.32 97.45 211.12 117.22 216.03H0Z', tone: 1 }
	] as const;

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

<svg viewBox="0 0 300 300" fill="currentColor" aria-hidden="true" class={className}>
	<path d={SILHOUETTE} fill-opacity={BASE} />
	{#each LAYERS as { d, opacity } (d)}
		<path {d} fill-opacity={opacity} />
	{/each}
</svg>

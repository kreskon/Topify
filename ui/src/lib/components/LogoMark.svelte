<script module lang="ts">
	// Topify's logo: six pieces of a pinwheel, clockwise from the top, on a square grid of 85-unit
	// cells with a 100x100 opening in the middle, 270x270 in all. The corner quarters are true arcs
	// of radius 85; the two inner fillets are arcs of radius 30, tangent to the edges they join, and
	// ride with the square next to them, in one outline with it. Pieces that touch share their edge
	// exactly and never overlap. The logo is drawn as one shape with its shade running round it.
	// scripts/logo-assets.mjs builds favicon.svg, the Discord badge and the app icon from these
	// paths; `logo.check.mjs` fails when one of them is stale.
	export const PIECES = [
		{ d: 'M100 0H185V85H100Z' },
		{ d: 'M185 0A85 85 0 0 1 270 85H185Z' },
		{ d: 'M155 85H270V170H185V115A30 30 0 0 0 155 85Z' },
		{ d: 'M85 185H170V270H85Z' },
		{ d: 'M85 270A85 85 0 0 1 0 185H85Z' },
		{ d: 'M0 100H85V155A30 30 0 0 0 115 185H0Z' }
	] as const;

	export const VIEWBOX = '0 0 270 270';

	// Where two shapes meet, each covers the pixel on the edge only in part, so the page shows
	// through a hairline between them. One path is one shape to the rasteriser (the pieces all run
	// clockwise, so an edge two of them share cancels out): no hairlines inside it.
	export const SILHOUETTE = PIECES.map((p) => p.d).join('');

	// The light end of the shade, as a fraction of the full colour.
	const LIGHTEST = 0.45;
</script>

<script lang="ts">
	// The logo in one colour (`currentColor`), for cover placeholders: inline so it takes a theme
	// token, which an <img> of the favicon can't. The favicon's shade runs round the pinwheel, drawn
	// as 120 wedges; a media grid draws dozens of these, so here one diagonal gradient stands in for
	// it, light top half to dark bottom half, which reads the same at placeholder size.
	let { class: className = '' }: { class?: string } = $props();
	const id = $props.id();
</script>

<svg viewBox={VIEWBOX} aria-hidden="true" class={className}>
	<linearGradient id="{id}-shade" gradientUnits="userSpaceOnUse" x1="235" y1="15" x2="35" y2="255">
		<stop offset="0" stop-color="currentColor" stop-opacity={LIGHTEST} />
		<stop offset="1" stop-color="currentColor" />
	</linearGradient>
	<path d={SILHOUETTE} fill="url(#{id}-shade)" />
</svg>

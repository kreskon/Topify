<script lang="ts">
	import { t } from '$lib/i18n.svelte';
	import { cn } from '$lib/utils';
	import { PIECES, SILHOUETTE, VIEWBOX, over } from './LogoMark.svelte';

	// The logo with a light turning round it: each piece of the pinwheel flares as the light passes
	// and dims behind it, so the mark seems to spin while nothing moves. One colour, `currentColor`
	// (the accent unless the caller says otherwise).
	//
	// Paint only, no transform: each piece animates its `fill-opacity` (not `opacity`, which would
	// paint it through a group of its own), so it never makes a layer, and a scroller painted after
	// it keeps its scrollbar on WebKitGTK (docs/UI-PERFORMANCE.md, #343).
	let { class: className = '' }: { class?: string } = $props();

	// The pieces sit on the silhouette (see LogoMark) in the tone they dim to, so a piece's own
	// fill-opacity runs from 1 down to 0 and the mark from full tone down to DIM, as it always has.
	const DIM = 0.25;
	// The dark squares in one path, for rest: opaque there, as two paths they'd show their seam.
	const SOLID = PIECES.filter((p) => p.tone === 1)
		.map((p) => p.d)
		.join('');
</script>

<svg
	viewBox={VIEWBOX}
	fill="currentColor"
	role="status"
	aria-label={t('common.loading')}
	class={cn('size-12 shrink-0 text-primary', className)}
>
	<path d={SILHOUETTE} fill-opacity={DIM} />
	<path class="rest" d={SOLID} fill-opacity="0" />
	<!-- At rest (reduced motion) each piece keeps its tone: the logo in blocks, one shade a piece. -->
	<g>
		{#each PIECES as { d, tone } (d)}
			<path {d} fill-opacity={over(tone, DIM)} class:solid={tone === 1} />
		{/each}
	</g>
</svg>

<style>
	/* The light turns clockwise once every 1.2s and reaches each piece's middle at 5°, 46° and 86°
	   from twelve o'clock, then the facing pieces half a turn later: 0.02s, 0.15s, 0.29s, 0.62s,
	   0.75s, 0.89s into the turn. Each delay is that minus a turn, so the loader starts mid-turn. */
	g path {
		animation: light 1.2s linear infinite;
	}
	g path:nth-child(1) {
		animation-delay: -1.18s;
	}
	g path:nth-child(2) {
		animation-delay: -1.05s;
	}
	g path:nth-child(3) {
		animation-delay: -0.91s;
	}
	g path:nth-child(4) {
		animation-delay: -0.58s;
	}
	g path:nth-child(5) {
		animation-delay: -0.45s;
	}
	g path:nth-child(6) {
		animation-delay: -0.31s;
	}
	/* A piece flares as the light passes and fades over the next half turn. */
	@keyframes light {
		0% {
			fill-opacity: 1;
		}
		50%,
		100% {
			fill-opacity: 0;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		g path {
			animation: none;
		}
		.rest {
			fill-opacity: 1;
		}
		.solid {
			fill-opacity: 0;
		}
	}
</style>

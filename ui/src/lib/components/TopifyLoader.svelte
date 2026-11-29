<script lang="ts">
	import { t } from '$lib/i18n.svelte';
	import { cn } from '$lib/utils';
	import { PIECES } from './LogoMark.svelte';

	// The logo with a light turning round it: each piece of the pinwheel flares as the light passes
	// and dims behind it, so the mark seems to spin while nothing moves. One colour, `currentColor`
	// (the accent unless the caller says otherwise).
	//
	// Paint only, no transform: each piece animates its `fill-opacity` (not `opacity`, which would
	// paint it through a group of its own), so it never makes a layer, and a scroller painted after
	// it keeps its scrollbar on WebKitGTK (docs/UI-PERFORMANCE.md, #343).
	let { class: className = '' }: { class?: string } = $props();
</script>

<svg
	viewBox="0 0 300 300"
	fill="currentColor"
	role="status"
	aria-label={t('common.loading')}
	class={cn('size-12 shrink-0 text-primary', className)}
>
	<!-- At rest (reduced motion) each piece keeps its tone, so the loader is the logo. -->
	{#each PIECES as { d, tone } (d)}
		<path {d} fill-opacity={tone} />
	{/each}
</svg>

<style>
	/* The light turns clockwise once every 1.2s and reaches each piece's middle at 11°, 45° and 77°
	   from twelve o'clock, then the facing pieces half a turn later: 0.04s, 0.15s, 0.26s, 0.64s,
	   0.75s, 0.86s into the turn. Each delay is that minus a turn, so the loader starts mid-turn. */
	path {
		animation: light 1.2s linear infinite;
	}
	path:nth-child(1) {
		animation-delay: -1.16s;
	}
	path:nth-child(2) {
		animation-delay: -1.05s;
	}
	path:nth-child(3) {
		animation-delay: -0.94s;
	}
	path:nth-child(4) {
		animation-delay: -0.56s;
	}
	path:nth-child(5) {
		animation-delay: -0.45s;
	}
	path:nth-child(6) {
		animation-delay: -0.34s;
	}
	/* A piece flares as the light passes and fades over the next half turn. */
	@keyframes light {
		0% {
			fill-opacity: 1;
		}
		50%,
		100% {
			fill-opacity: 0.25;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		path {
			animation: none;
		}
	}
</style>

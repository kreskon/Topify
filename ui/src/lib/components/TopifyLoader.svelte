<script module lang="ts">
	import { MediaQuery } from 'svelte/reactivity';

	// SMIL doesn't follow prefers-reduced-motion, so the animation is left out instead.
	const reducedMotion = new MediaQuery('(prefers-reduced-motion: reduce)');
</script>

<script lang="ts">
	import { t } from '$lib/i18n.svelte';
	import { cn } from '$lib/utils';
	import { SILHOUETTE, VIEWBOX } from './LogoMark.svelte';

	// The logo with its shade turning round it: one shape, full colour on one side fading to DIM on
	// the other, and the light side goes round clockwise once every 1.2s. One colour,
	// `currentColor` (the accent unless the caller says otherwise). At rest (reduced motion) the
	// light stays at the top.
	//
	// Paint only, no transform: the gradient turns by its own `gradientTransform`, which repaints
	// this one small SVG and never makes a layer, so a scroller painted after it keeps its scrollbar
	// on WebKitGTK (docs/UI-PERFORMANCE.md, #343).
	let { class: className = '' }: { class?: string } = $props();
	const id = $props.id();
	const DIM = 0.25;
</script>

<svg
	viewBox={VIEWBOX}
	role="status"
	aria-label={t('common.loading')}
	class={cn('size-12 shrink-0 text-primary', className)}
>
	<linearGradient id="{id}-light" gradientUnits="userSpaceOnUse" x1="135" y1="0" x2="135" y2="270">
		<stop offset="0" stop-color="currentColor" />
		<stop offset="1" stop-color="currentColor" stop-opacity={DIM} />
		{#if !reducedMotion.current}
			<animateTransform
				attributeName="gradientTransform"
				type="rotate"
				from="0 135 135"
				to="360 135 135"
				dur="1.2s"
				repeatCount="indefinite"
			/>
		{/if}
	</linearGradient>
	<path d={SILHOUETTE} fill="url(#{id}-light)" />
</svg>

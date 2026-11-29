<script lang="ts">
	// Dynamic shuffle: shuffle with a sparkle where its top-left stroke starts. Lucide has no such
	// icon, so it is put together from two of its own (path data from @lucide/svelte 1.83.0, ISC
	// License): Shuffle without that short stroke, which the sparkle takes the place of, and
	// Sparkle's star, filled and shrunk to radius 4 around (4, 6). Without the stroke the two can't
	// touch, which at 16 px would merge them into one blob.
	import { Icon, type LucideIconNode, type LucideProps } from '@lucide/svelte';

	const STAR =
		'M11.017 2.814a1 1 0 0 1 1.966 0l1.051 5.558a2 2 0 0 0 1.594 1.594l5.558 1.051a1 1 0 0 1 0 1.966l-5.558 1.051a2 2 0 0 0-1.594 1.594l-1.051 5.558a1 1 0 0 1-1.966 0l-1.051-5.558a2 2 0 0 0-1.594-1.594l-5.558-1.051a1 1 0 0 1 0-1.966l5.558-1.051a2 2 0 0 0 1.594-1.594z';

	let { color = 'currentColor', ...props }: LucideProps = $props();

	const node: LucideIconNode[] = $derived([
		['path', { d: 'm18 14 4 4-4 4' }],
		['path', { d: 'm18 2 4 4-4 4' }],
		['path', { d: 'M2 18h1.973a4 4 0 0 0 3.3-1.7l5.454-8.6a4 4 0 0 1 3.3-1.7H22' }],
		['path', { d: 'M22 18h-6.041a4 4 0 0 1-3.3-1.8l-.359-.45' }],
		['path', { d: STAR, fill: color, stroke: 'none', transform: 'translate(4 6) scale(0.4) translate(-12 -12)' }]
	]);
</script>

<Icon {...props} {color} iconNode={node} />

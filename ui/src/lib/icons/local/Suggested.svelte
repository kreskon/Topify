<script lang="ts">
	// What a suggested track is marked with: Lucide's Sparkle, filled and with no outline, so the star
	// fills the box. At the 12 px it is drawn at, an outline would close its arms up.
	import { Sparkle, type LucideProps } from '@lucide/svelte';

	let { color = 'currentColor', ...props }: LucideProps = $props();
</script>

<Sparkle {...props} fill={color} stroke="none" />

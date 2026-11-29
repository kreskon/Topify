<script lang="ts">
	// Draws an icon that arrives as data (a nav entry, a settings tab, a menu row), where which one
	// isn't known until it runs. An icon named in the markup needs none of this: `<Play />`.
	import type { LucideProps } from '@lucide/svelte';
	import type { AppIcon } from '$lib/icons';

	let { icon: Glyph, ...rest }: { icon: AppIcon } & LucideProps = $props();
</script>

<Glyph {...rest} />

<script lang="ts">
	// YouTube's logo; Lucide carries no brand marks. Path data: Simple Icons 16.39.0 (CC0 1.0),
	// `icons/youtube.svg` in the `simple-icons` npm package, https://github.com/simple-icons/simple-icons
	import type { LucideProps } from '@lucide/svelte';

	// Takes a Lucide icon's props, so it can stand wherever one is expected. `strokeWidth` is
	// accepted and dropped: a logo is a filled shape, there is no stroke to set.
	let { size = 24, color = 'currentColor', class: cls, strokeWidth: _strokeWidth, ...rest }: LucideProps = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill={color} class={cls} role="img" aria-hidden="true" {...rest}>
	<path
		d="M23.498 6.186a3.016 3.016 0 0 0-2.122-2.136C19.505 3.545 12 3.545 12 3.545s-7.505 0-9.377.505A3.017 3.017 0 0 0 .502 6.186C0 8.07 0 12 0 12s0 3.93.502 5.814a3.016 3.016 0 0 0 2.122 2.136c1.871.505 9.376.505 9.376.505s7.505 0 9.377-.505a3.015 3.015 0 0 0 2.122-2.136C24 15.93 24 12 24 12s0-3.93-.502-5.814zM9.545 15.568V8.432L15.818 12l-6.273 3.568z"
	/>
</svg>

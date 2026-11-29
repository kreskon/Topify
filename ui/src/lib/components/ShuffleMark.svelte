<script lang="ts">
	import { Shuffle } from '@lucide/svelte';
	import { DynamicShuffle } from '$lib/icons';
	import Icon from '$lib/icons/Icon.svelte';
	// The shuffle button's icon: plain shuffle, or the one with a sparkle for dynamic shuffle.
	let { dynamic = false, class: cls = '' }: { dynamic?: boolean; class?: string } = $props();
</script>

<Icon icon={dynamic ? DynamicShuffle : Shuffle} class={cls} />

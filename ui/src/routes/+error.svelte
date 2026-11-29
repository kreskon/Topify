<script lang="ts">
	// A path no route answers lands on Home: a page Topify removed (the lyric editor, the review
	// queue, the lyrics team) reached by a stale `goto`, or a reload while it was open. Any other
	// error shows as SvelteKit's own error page does.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';

	const unknown = $derived(page.route.id === null);
	$effect(() => {
		if (unknown) goto('/', { replaceState: true });
	});
</script>

{#if !unknown}
	<h1>{page.status}</h1>
	<p>{page.error?.message}</p>
{/if}

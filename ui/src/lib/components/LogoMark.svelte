<script module lang="ts">
	// Topify's logo (`assets/favicon.svg`) in its 300x300 viewport: six pieces of a pinwheel,
	// clockwise from the top. `tone` stands in for each piece's pink in one colour, from the
	// darkest (#C21F7A, 1) to the lightest (#FF9BC8, .45), evenly by lightness. The two fillets ride
	// with the square of their colour, drawn the same way round so the join has no seam.
	export const PIECES = [
		{ d: 'M128.57 .01h85.71v83.94h-85.71Z', tone: 0.45 },
		{ d: 'M214.29 0C260.94 0 300 40.08 300 83.94H214.29Z', tone: 0.63 },
		{
			d: 'M214.28 83.95h85.71v83.94h-85.71ZM214.28 114.81C208.34 96.66 202.54 88.87 182.76 83.95H214.28Z',
			tone: 0.82
		},
		{ d: 'M85.71 216.03h85.71v83.94H85.71Z', tone: 1 },
		{ d: 'M85.71 300C39.06 300 0 259.92 0 216.06H85.71Z', tone: 0.63 },
		{
			d: 'M0 132.09h85.71v83.94H0ZM85.71 185.17C91.64 203.32 97.45 211.12 117.22 216.03H85.71Z',
			tone: 1
		}
	] as const;
</script>

<script lang="ts">
	// The logo in one colour (`currentColor`), for cover placeholders: inline so it takes a theme
	// token, which an <img> of the favicon can't.
	let { class: className = '' }: { class?: string } = $props();
</script>

<svg viewBox="0 0 300 300" fill="currentColor" aria-hidden="true" class={className}>
	{#each PIECES as { d, tone } (d)}
		<path {d} fill-opacity={tone} />
	{/each}
</svg>

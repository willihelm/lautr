<svelte:options namespace="svg" />

<script lang="ts">
	/** Head from above, nose to the front. `r`: radius of the head. */
	let { x, y, r }: { x: number; y: number; r: number } = $props()
</script>

<g transform="translate({x} {y}) scale({r / 25})">
	<path d="M-7 -24L0 -35L7 -24" />
	<rect x="-31" y="-9" width="8" height="18" rx="4" />
	<rect x="23" y="-9" width="8" height="18" rx="4" />
	<circle r="25" />
</g>

<style>
	g {
		fill: var(--raised);
		stroke: #7a8694;
		stroke-width: 1.500;
		stroke-linejoin: round;
	}
	g > * {
		vector-effect: non-scaling-stroke;
	}
</style>

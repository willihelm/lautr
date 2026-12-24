<script lang="ts">
	import Head from './Head.svelte'
	/** Small picture of where something sits: around the head, or between left and right on a stereo bus. */
	let { angles, nx }: { angles: number[]; nx: boolean } = $props()
	const at = (a: number) => (nx ? { x: 22 + 17 * Math.sin((a * Math.PI) / 180), y: 22 - 17 * Math.cos((a * Math.PI) / 180) } : { x: 32 + (a / 90) * 26, y: 22 })
</script>

<svg viewBox="0 0 {nx ? 44 : 64} 44" aria-hidden="true">
	{#if nx}
		<circle class="track" cx="22" cy="22" r="17" />
		<Head x={22} y={23} r={7} />
	{:else}
		<path class="track" d="M6 22h52M32 15v14" />
	{/if}
	{#each angles as a, i (i)}
		{const p = $derived(at(a))}
		<circle class="dot" cx={p.x} cy={p.y} r="4.500" />
	{/each}
</svg>

<style>
	svg {
		display: block;
		height: 100%;
		max-width: 100%;
		margin: auto;
	}
	.track {
		fill: none;
		stroke: #7a8694;
		stroke-width: 2;
		stroke-linecap: round;
	}
	.dot {
		fill: currentColor;
		stroke: var(--dial-ground, var(--raised));
		stroke-width: 1.500;
	}
</style>

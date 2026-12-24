<script lang="ts">
	import Head from './Head.svelte'
	/** Small picture of where something sits: around the head, or between left and right on a stereo bus. */
	let { angles, nx, width = null }: { angles: number[]; nx: boolean; /** Of a stereo channel: the line at the bottom. */ width?: number | null } = $props()
	const mid = $derived(nx ? 22 : 32)
	const half = $derived(16 * Math.min(1, Math.abs(width ?? 0)))
	const at = (a: number) => (nx ? { x: 22 + 17 * Math.sin((a * Math.PI) / 180), y: 22 - 17 * Math.cos((a * Math.PI) / 180) } : { x: 32 + (a / 90) * 26, y: 22 })
</script>

<svg viewBox="0 0 {nx ? 44 : 64} 52" aria-hidden="true">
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
	{#if width !== null}
		<path class="track faint" d="M{mid - 16} 48h32" />
		<path class={['width', { swapped: width < 0 }]} d="M{mid - half} 48h{half * 2}" />
	{/if}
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
	.faint {
		opacity: 0.45;
	}
	.width {
		fill: none;
		stroke: currentColor;
		stroke-width: 3.500;
		stroke-linecap: round;
	}
	/* Left and right are swapped. */
	.swapped {
		stroke: var(--swapped);
		stroke-linecap: butt;
		stroke-dasharray: 5 3;
	}
	.dot {
		fill: currentColor;
		stroke: var(--dial-ground, var(--raised));
		stroke-width: 1.500;
	}
</style>

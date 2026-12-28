<script lang="ts">
	import Head from './Head.svelte'
	import type { Dot } from './pan.ts'
	import { free, inOrder, OUT, radiusOf, RING, type Disc } from './room.ts'

	/** The ring as a small picture: where everything that can be heard is right now, without names. */
	let { items, depth, half }: { items: Dot[]; depth: boolean; half: boolean } = $props()

	const R = 32
	const dots = $derived.by(() => {
		const taken: Disc[] = []
		return inOrder(items.filter((d) => d.on), [], null).map((d) => {
			const home = depth ? radiusOf(d.level) : RING
			// Channels at the same place move apart, as on the big ring.
			const s = free(d.angle, home, R, taken, depth)
			const a = ((d.angle + s.off) * Math.PI) / 180
			const p = { x: 200 + (home + s.dr) * Math.sin(a), y: 200 - (home + s.dr) * Math.cos(a), r: R }
			taken.push(p)
			return { ...p, id: d.id, color: d.color }
		})
	})
</script>

<svg viewBox="-20 -20 440 {half ? 290 : 440}" aria-hidden="true">
	<circle class="track" cx="200" cy="200" r={depth ? OUT : RING} />
	<Head x={200} y={200} r={38} />
	{#each dots as d (d.id)}<circle class="dot" cx={d.x} cy={d.y} r={R} fill={d.color} />{/each}
</svg>

<style>
	svg {
		display: block;
		width: 100%;
		height: 100%;
	}
	.track {
		fill: var(--groove);
		stroke: #7a8694;
		stroke-width: 9;
	}
	.dot {
		stroke: var(--groove);
		stroke-width: 7;
	}
</style>

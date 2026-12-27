<script lang="ts">
	import { inkOn, pointerAngle, position, widthArc, wrap } from './fader.ts'
	import Head from './Head.svelte'
	import { t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import { anglesOf, turn, widthOf, type Dot } from './pan.ts'
	import type { Key } from './types.ts'

	/** Dots around the head. Each one can be dragged, a tap enters it, a double tap puts it in front. */
	let { items, label, onenter }: { items: Dot[]; label: string; onenter: (d: Dot) => void } = $props()

	interface Spot {
		lane: number
		off: number
	}
	interface Placed extends Dot {
		/** Where it is drawn, if others are already at its angle: further in and to the side. */
		spot: Spot
	}

	const SIZE = 400
	const MID = SIZE / 2
	const RING = 158
	const LANES = 3
	const LANE = 36
	/** Dots may cover each other a little: this close, as a part of the distance at which they only touch. */
	const CLOSE = 0.72

	let drag = $state.raw<{ id: string; pointer: number; from: number; start: Record<Key, number>; moved: boolean; turn: number; spots: Map<string, Spot> } | null>(null)

	const at = (angle: number, r: number) => {
		const a = (angle * Math.PI) / 180
		return { x: MID + r * Math.sin(a), y: MID - r * Math.cos(a) }
	}
	const size = (d: Placed) => 15 + 11 * position(d.level)
	const drawn = (d: Placed, s = d.spot) => at(d.angle + s.off, RING - s.lane * LANE)

	const own = (d: Dot) => Number(d.id === live.layout.mine)

	/** In most mixes many channels are straight in front: finds each one the nearest free spot, loud ones first. */
	function arrange(list: Placed[]) {
		const placed: { x: number; y: number; r: number }[] = []
		for (const d of list.toSorted((a, b) => own(b) - own(a) || b.level - a.level)) {
			const r = Math.max(size(d) + (widthOf(d.srcs) ? 7 : 4), 24)
			let best = Infinity
			for (let lane = 0; lane < LANES; lane++) {
				for (let off = -88; off <= 88; off += 4) {
					// Who sits on the ring is exactly there. The others wait inside, with a line to their place.
					const cost = Math.abs(off) + (lane ? lane * 18 : off ? 90 : 0)
					if (cost >= best) continue
					const p = drawn(d, { lane, off })
					if (placed.some((q) => Math.hypot(p.x - q.x, p.y - q.y) < (r + q.r) * CLOSE)) continue
					best = cost
					d.spot = { lane, off }
				}
			}
			placed.push({ ...drawn(d), r })
		}
	}

	const dots: Placed[] = $derived.by(() => {
		const list = items.filter((d) => !d.idle || d.id === drag?.id).map((d) => ({ ...d, spot: { lane: 0, off: 0 } }))
		// While one is dragged the others stay where they are, and it moves on the ring itself.
		if (drag) for (const d of list) d.spot = (drag.moved && d.id === drag.id ? undefined : drag.spots.get(d.id)) ?? d.spot
		else arrange(list)
		return list
	})

	let svg = $state<SVGSVGElement>()
	let tap = { id: '', at: 0, timer: 0 }

	function down(e: PointerEvent, d: Dot) {
		if (e.button !== 0) return
		svg?.setPointerCapture(e.pointerId)
		drag = { id: d.id, pointer: e.pointerId, from: pointerAngle(svg!, e), moved: false, turn: live.turn, spots: new Map(dots.map((x) => [x.id, x.spot])), start: anglesOf(d.srcs) }
	}
	function move(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.pointer) return
		if (drag.turn !== live.turn) return void (drag = null)
		const by = wrap(pointerAngle(svg!, e) - drag.from)
		if (!drag.moved && Math.abs(by) < 3) return
		if (!drag.moved) drag = { ...drag, moved: true }
		turn(drag.start, by)
	}
	function up(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.pointer) return
		const { id, moved, start } = drag
		drag = null
		if (moved || e.type === 'pointercancel') return
		const d = dots.find((x) => x.id === id)
		if (!d) return
		clearTimeout(tap.timer)
		if (tap.id === id && Date.now() - tap.at < 320) {
			tap.id = ''
			turn(start, -d.angle)
			return
		}
		tap = { id, at: Date.now(), timer: window.setTimeout(() => onenter(d), 330) }
	}
	function key(e: KeyboardEvent, d: Dot) {
		const by = { ArrowLeft: -5, ArrowRight: 5 }[e.key]
		if (by) turn(anglesOf(d.srcs), by)
		else if (e.key === 'Enter') onenter(d)
		else return
		e.preventDefault()
	}
</script>

<svg bind:this={svg} data-touch="none" viewBox="0 0 {SIZE} {SIZE}" role="group" aria-label={label} onpointermove={move} onpointerup={up} onpointercancel={up}>
	<circle class="ring" cx={MID} cy={MID} r={RING} />
	{#each [0, 45, 90, 135, 180, 225, 270, 315] as a (a)}
		{const p = $derived(at(a, RING - 5))}
		{const q = $derived(at(a, RING + 5))}
		<line class="ring" x1={p.x} y1={p.y} x2={q.x} y2={q.y} />
	{/each}
	<text class="mark" x={MID} y="14">{t('front')}</text>
	<text class="mark" x={MID} y={SIZE - 5}>{t('behind')}</text>
	<Head x={MID} y={MID} r={25} />
	{#each dots.filter((d) => d.spot.lane || d.spot.off) as d (d.id)}
		{const p = $derived(drawn(d))}
		{const edge = $derived(at(d.angle, RING))}
		<line class="ring" x1={p.x} y1={p.y} x2={edge.x} y2={edge.y} />
	{/each}
	<!-- Where they overlap the small ones are on top, above them the own channel and the one under the finger. -->
	{#each dots.toSorted((a, b) => Number(a.id === drag?.id) - Number(b.id === drag?.id) || own(a) - own(b) || b.level - a.level) as d (d.id)}
		{const p = $derived(drawn(d))}
		{const w = $derived(d.on ? widthOf(d.srcs) : null)}
		<g
			class={['dot', { off: !d.on, held: d.id === drag?.id }]}
			role="slider"
			tabindex="0"
			aria-label={d.name}
			aria-valuenow={Math.round(d.angle)}
			aria-valuetext="{Math.round(d.angle)}°"
			onpointerdown={(e) => down(e, d)}
			onkeydown={(e) => key(e, d)}
		>
			<circle class="hit" cx={p.x} cy={p.y} r="27" />
			<circle class="gap" cx={p.x} cy={p.y} r={size(d) + (d.srcs.length > 1 ? 7 : 2)} />
			{#if d.srcs.length > 1}<circle cx={p.x} cy={p.y} r={size(d) + 4} fill="none" stroke={d.color} stroke-width="2" />{/if}
			<circle cx={p.x} cy={p.y} r={size(d)} fill={d.color} />
			<!-- Like the scale of a knob: full width goes from 8 to 4 o'clock, wherever the dot sits. -->
			{#if w}<path class={['width', { swapped: w < 0 }]} d={widthArc(p.x, p.y, size(d) + 5, 0, w, 120)} stroke={d.color} />{/if}
			<text x={p.x} y={p.y + 4.500} fill={d.on ? inkOn(d.color) : 'var(--ink)'}>{d.name.length > 9 ? d.name.slice(0, 8) + '…' : d.name}</text>
		</g>
	{/each}
</svg>

<style>
	svg {
		display: block;
		width: 100%;
		height: 100%;
		touch-action: none;
		user-select: none;
		-webkit-user-select: none;
	}
	.ring {
		fill: none;
		stroke: #56616f;
		stroke-width: 1.500;
	}
	.mark {
		fill: var(--soft);
		font-size: 13px;
		text-anchor: middle;
	}
	.width {
		fill: none;
		stroke-width: 3;
		stroke-linecap: round;
	}
	/* Left and right are swapped. */
	.swapped {
		stroke: var(--swapped);
		stroke-linecap: butt;
		stroke-dasharray: 5 3;
	}
	.dot {
		cursor: grab;
		outline: none;
	}
	.dot text {
		font-size: 12px;
		font-weight: 600;
		text-anchor: middle;
		pointer-events: none;
		paint-order: stroke;
	}
	/* Keeps overlapping dots apart. */
	.gap {
		fill: var(--behind, var(--ground));
	}
	.dot.off circle:not(.gap) {
		opacity: 0.35;
	}
	.held {
		cursor: grabbing;
	}
	.held circle:last-of-type,
	.dot:focus-visible circle:last-of-type {
		stroke: #fff;
		stroke-width: 3;
	}
	.hit {
		fill: transparent;
	}
</style>

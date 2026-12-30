<script lang="ts">
	import { untrack } from 'svelte'
	import { inkOn, levelAt, meterPos, position, widthArc, wrap } from './fader.ts'
	import { isBus, myId } from './groups.ts'
	import Head from './Head.svelte'
	import { t } from './i18n.svelte.ts'
	import { LISTEN_AFTER } from './listen.ts'
	import { live } from './live.svelte.ts'
	import { anglesOf, turn, widthOf, type Dot } from './pan.ts'
	import { free, HERE as HOME, inOrder, OUT, radiusOf, reach, RING, type Disc, type Spot } from './room.ts'
	import type { Key } from './types.ts'

	/**
	 * Dots around the head. Each one can be dragged, held to hear only this one, and a double tap puts it in front.
	 * With `depth` the distance is the volume: pulled closer it gets louder, pushed over the edge it is gone.
	 */
	interface Props {
		items: Dot[]
		label: string
		onenter: (d: Dot) => void
		depth?: boolean
		/** With `depth`: dragging only turns, the volume stays as it is. */
		locked?: boolean
		/** A stereo bus has no behind: only the front half. */
		half?: boolean
		/** Tap and drag choose a dot instead of entering it. */
		onselect?: (d: Dot) => void
		selected?: string | null
		/** Only this one can be moved. */
		focus?: string | null
		/** The dot under the finger. */
		held?: string | null
	}
	let { items, label, onenter, depth = false, locked = false, half = false, onselect, selected = null, focus = null, held = $bindable(null) }: Props = $props()

	interface Placed extends Dot {
		/** Where it is drawn, if others are already at its place: further in or out and to the side. */
		spot: Spot
	}
	interface Drag {
		id: string
		srcs: Key[]
		pointer: number
		/** Where the finger came down: angle and distance from the head. */
		angle: number
		radius: number
		/** Distance of the dot itself. */
		from: number
		start: Record<Key, number>
		moved: boolean
		turn: number
		spots: Map<string, Spot>
		/** Coming from below it stops at 0 dB, only the next drag goes above. */
		below: boolean
	}

	const SIZE = 400
	const MID = SIZE / 2
	const MARKS = [0, -10, -20, -40]
	/** So far the finger goes in the other direction before that counts, too. */
	const ENOUGH = 26

	let drag = $state.raw<Drag | null>(null)
	// Panning must not change the volume by accident and the other way round: a drag starts in one direction,
	// the other one joins in once the finger clearly goes there. Holds how far it had to go for that.
	let around = $state.raw<number | null>(null)
	let away = $state.raw<number | null>(null)

	const at = (angle: number, r: number) => {
		const a = (angle * Math.PI) / 180
		return { x: MID + r * Math.sin(a), y: MID - r * Math.cos(a) }
	}
	/** In the room the distance already shows the volume: all stay small, so that it does not get crowded close to the head. */
	const size = (d: Dot) => (depth ? 18 : 15 + 11 * position(d.level))
	const home = (d: Dot) => (depth ? radiusOf(d.level) : RING)
	const drawn = (d: Placed) => at(d.angle + d.spot.off, home(d) + d.spot.dr)
	const shift = (p: { x: number; y: number }) => `translate(${p.x}px, ${p.y}px)`
	const dimmed = (d: Dot) => (!!live.listening && !d.srcs.some((k) => live.listening?.has(k))) || (!!focus && d.id !== focus)
	const own = (d: Dot) => Number(d.id === myId(live.layout))

	/** Last moved first. What was just put somewhere stays there, the others make room for it. */
	let recent = $state.raw<string[]>([])
	const touched = (id: string) => {
		if (recent[0] !== id) recent = [id, ...recent.filter((x) => x !== id)]
	}
	// The buttons outside move the selected one, too. Being selected alone moves nothing: a second tap has to hit it.
	let seen: Dot | undefined
	$effect.pre(() => {
		const d = items.find((x) => x.id === selected)
		if (d && seen?.id === d.id && (seen.level !== d.level || seen.angle !== d.angle)) untrack(() => touched(d.id))
		seen = d
	})

	/** In most mixes many channels are straight in front: finds each one the nearest free spot. */
	function arrange(list: Placed[]) {
		const taken: Disc[] = []
		for (const d of inOrder(list, recent, myId(live.layout))) {
			const r = Math.max(size(d) + (widthOf(d.srcs) ? 7 : 4), 24)
			d.spot = free(d.angle, home(d), r, taken, depth)
			taken.push({ ...drawn(d), r })
		}
	}

	const dots: Placed[] = $derived.by(() => {
		const list = items.filter((d) => !d.idle || d.id === drag?.id).map((d) => ({ ...d, spot: HOME }))
		// While one is dragged the others stay where they are, and it moves at its true place.
		if (drag) for (const d of list) d.spot = (drag.moved && d.id === drag.id ? undefined : drag.spots.get(d.id)) ?? HOME
		else arrange(list)
		return list
	})
	const current = $derived(drag ? dots.find((d) => d.id === drag?.id) : undefined)

	let svg = $state<SVGSVGElement>()
	let tap = { id: '', at: 0, timer: 0 }
	let listenTimer = 0
	let listening = false

	/** The finger as seen from the head, in units of the picture. */
	function polar(e: PointerEvent) {
		const p = svg!.createSVGPoint()
		p.x = e.clientX
		p.y = e.clientY
		const { x: px, y: py } = p.matrixTransform(svg!.getScreenCTM()!.inverse())
		const [x, y] = [px - MID, py - MID]
		return { angle: (Math.atan2(x, -y) * 180) / Math.PI, radius: Math.hypot(x, y) }
	}
	function quiet() {
		clearTimeout(listenTimer)
		if (listening) live.unlisten()
		listening = false
	}
	function drop() {
		quiet()
		drag = null
		around = away = held = null
	}
	// Leaving the view with a finger still down.
	$effect(() => quiet)

	function down(e: PointerEvent, d: Dot) {
		if (e.button !== 0 || drag || (focus && d.id !== focus)) return
		svg?.setPointerCapture(e.pointerId)
		const p = polar(e)
		drag = {
			id: d.id, srcs: d.srcs, pointer: e.pointerId, ...p, from: home(d), moved: false, turn: live.turn,
			spots: new Map(dots.map((x) => [x.id, x.spot])), start: anglesOf(d.srcs), below: d.level < -0.05,
		}
		listenTimer = window.setTimeout(() => (listening = live.listen(d.srcs, d.name)), LISTEN_AFTER)
	}
	function move(e: PointerEvent) {
		const g = drag
		if (!g || e.pointerId !== g.pointer) return
		if (g.turn !== live.turn || !live.canEdit) return drop()
		const p = polar(e)
		const by = wrap(p.angle - g.angle)
		if (!depth) {
			if (!g.moved && Math.abs(by) < 3) return
			begin()
			return turn(g.start, by)
		}
		const along = (Math.abs(by) * Math.PI * Math.max(g.radius, 60)) / 180
		const out = p.radius - g.radius
		if (!g.moved) {
			if (Math.hypot(along, out) < 7) return
			begin()
			if (locked || along >= Math.abs(out)) around = 0
			else setAway(g, 0)
		}
		if (around === null && along > ENOUGH) around = by
		if (!locked && away === null && Math.abs(out) > ENOUGH) setAway(g, out)
		// Close to the head a small movement would be half a turn.
		if (around !== null && p.radius > 24) turn(g.start, by - around)
		if (!locked && away !== null) {
			const l = levelAt(reach(g.from + out - away))
			if (l < 0) g.below = true
			const v = Math.min(live.cfg.max_level, g.below ? Math.min(0, l) : l)
			if (g.srcs.length > 1) live.moveGroup(v)
			else live.set({ [g.srcs[0]]: { level: v } })
		}
	}
	function setAway(g: Drag, by: number) {
		away = by
		if (g.srcs.length > 1) live.grip(g.srcs)
	}
	function begin() {
		if (!drag || drag.moved) return
		if (!listening) clearTimeout(listenTimer)
		drag = { ...drag, moved: true }
		held = drag.id
		touched(drag.id)
		const d = dots.find((x) => x.id === drag?.id)
		if (d) onselect?.(d)
	}
	function up(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.pointer) return
		const { id, moved, start } = drag
		const heard = listening
		drop()
		if (moved || heard || e.type === 'pointercancel') return
		const d = dots.find((x) => x.id === id)
		if (!d) return
		clearTimeout(tap.timer)
		if (tap.id === id && Date.now() - tap.at < 320) {
			tap.id = ''
			touched(id)
			turn(start, -d.angle)
			return
		}
		onselect?.(d)
		tap = { id, at: Date.now(), timer: onselect ? 0 : window.setTimeout(() => onenter(d), 330) }
	}
	function key(e: KeyboardEvent, d: Dot) {
		const by = { ArrowLeft: -5, ArrowRight: 5 }[e.key]
		if (by || e.key.startsWith('Arrow')) touched(d.id)
		if (by) turn(anglesOf(d.srcs), by)
		else if (depth && !locked && e.key === 'ArrowUp') live.plus(d.srcs, e.repeat)
		else if (depth && !locked && e.key === 'ArrowDown') live.minus(d.srcs)
		else if (e.key === 'Enter') onenter(d)
		else return
		e.preventDefault()
	}
</script>

<svg bind:this={svg} data-touch="none" viewBox="0 0 {SIZE} {half ? MID + 44 : SIZE}" role="group" aria-label={label} onpointermove={move} onpointerup={up} onpointercancel={up}>
	{#if depth}
		<defs>
			<clipPath id="front"><rect width={SIZE} height={half ? MID + 26 : SIZE} /></clipPath>
			<radialGradient id="floor"><stop offset="0.15" stop-color="#4b5664" stop-opacity="0.75" /><stop offset="1" stop-color="#4b5664" stop-opacity="0.08" /></radialGradient>
		</defs>
		<g clip-path="url(#front)">
			<circle class="floor" cx={MID} cy={MID} r={OUT} />
			{#each MARKS as db (db)}<circle class={['ring faint', { zero: db === 0 }]} cx={MID} cy={MID} r={radiusOf(db)} />{/each}
		</g>
		{#each MARKS as db (db)}
			{const r = $derived(radiusOf(db))}
			<text class="db" x={half ? MID + r : MID} y={half ? MID + 38 : MID + r + 3.500}>{db ? `−${-db}` : db}</text>
		{/each}
		{#if current && drag?.moved}
			<!-- The way it goes at the moment: around the head, or closer and away. -->
			{const end = $derived(at(current.angle, OUT))}
			{#if away === null}<circle class="guide" cx={MID} cy={MID} r={home(current)} />{/if}
			{#if around === null}<line class="guide" x1={MID} y1={MID} x2={end.x} y2={end.y} />{/if}
		{/if}
	{:else}
		<circle class="ring" cx={MID} cy={MID} r={RING} />
		{#each [0, 45, 90, 135, 180, 225, 270, 315] as a (a)}
			{const p = $derived(at(a, RING - 5))}
			{const q = $derived(at(a, RING + 5))}
			<line class="ring" x1={p.x} y1={p.y} x2={q.x} y2={q.y} />
		{/each}
	{/if}
	<text class="mark" x={MID} y="14">{t('front')}</text>
	{#if !half}<text class="mark" x={MID} y={SIZE - 5}>{t('behind')}</text>{/if}
	<Head x={MID} y={MID} r={depth ? 21 : 25} />
	{#each dots.filter((d) => d.spot !== HOME) as d (d.id)}
		{const p = $derived(drawn(d))}
		{const edge = $derived(at(d.angle, home(d)))}
		<line class="ring" x1={p.x} y1={p.y} x2={edge.x} y2={edge.y} />
		{#if depth}<circle class="true" cx={edge.x} cy={edge.y} r="3.500" fill={d.color} />{/if}
	{/each}
	<!-- Who is playing right now. Below all dots, so that nobody takes the color of a neighbour. -->
	{#each dots as d (d.id)}
		{const p = $derived(drawn(d))}
		{const signal = $derived(d.on && !dimmed(d) ? live.meter(d.srcs) : null)}
		{#if signal !== null}<circle class={['signal', { held: d.id === drag?.id }]} style:transform={shift(p)} r={size(d) + 5 + 13 * meterPos(signal)} fill={d.color} />{/if}
	{/each}
	<!-- Where they overlap the quiet ones are on top, above them the own channel and the one under the finger. -->
	{#each dots.toSorted((a, b) => Number(a.id === drag?.id) - Number(b.id === drag?.id) || own(a) - own(b) || b.level - a.level) as d (d.id)}
		{const p = $derived(drawn(d))}
		{const bus = $derived(d.srcs.length === 1 && isBus(d.srcs[0]))}
		{const w = $derived(d.on ? widthOf(d.srcs) : null)}
		<g
			class={['dot', { off: !d.on, held: d.id === drag?.id, selected: d.id === selected, dim: dimmed(d) }]}
			style:transform={shift(p)}
			role="slider"
			tabindex="0"
			aria-label={bus ? `${d.name}, ${t('sum')}` : d.name}
			aria-valuenow={Math.round(d.angle)}
			aria-valuetext="{Math.round(d.angle)}°"
			onpointerdown={(e) => down(e, d)}
			onkeydown={(e) => key(e, d)}
		>
			<circle class="hit" r="27" />
			<circle class="gap" r={size(d) + (d.srcs.length > 1 ? 7 : 2)} />
			{#if d.srcs.length > 1}<circle r={size(d) + 4} fill="none" stroke={d.color} stroke-width="2" />{/if}
			<circle r={size(d)} fill={d.color} />
			<!-- A group of the desk is a frame here, too. An ellipse, because the last circle gets the white line. -->
			{#if bus}<ellipse class="inner" rx={size(d) - 3.500} ry={size(d) - 3.500} />{/if}
			<!-- Like the scale of a knob: full width goes from 8 to 4 o'clock, wherever the dot sits. -->
			{#if w}<path class={['width', { swapped: w < 0 }]} d={widthArc(0, 0, size(d) + 5, 0, w, 120)} stroke={d.color} />{/if}
			<text class={{ long: d.name.length > (depth ? 6 : 7) }} y="4.500" fill={d.on && !bus ? inkOn(d.color) : 'var(--ink)'}>{d.name.length > 9 ? d.name.slice(0, 8) + '…' : d.name}</text>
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
		-webkit-touch-callout: none;
	}
	.floor {
		fill: url(#floor);
	}
	.ring {
		fill: none;
		stroke: #56616f;
		stroke-width: 1.500;
	}
	.faint {
		stroke-width: 1;
		opacity: 0.6;
	}
	.zero {
		stroke: var(--soft);
		stroke-dasharray: 3 4;
	}
	.guide {
		fill: none;
		stroke: var(--ink);
		stroke-width: 2;
		opacity: 0.7;
	}
	.mark,
	.db {
		fill: var(--soft);
		font-size: 13px;
		text-anchor: middle;
	}
	.db {
		font-size: 10px;
		stroke: var(--ground);
		stroke-width: 4;
		paint-order: stroke;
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
		transition: opacity 0.12s, transform 0.18s ease-out;
	}
	.dot text {
		font-size: 12px;
		font-weight: 600;
		text-anchor: middle;
		pointer-events: none;
		paint-order: stroke;
	}
	.dot .long {
		font-size: 10.500px;
	}
	.signal {
		opacity: 0.3;
		transition: r 0.12s linear, transform 0.18s ease-out;
		pointer-events: none;
	}
	/* Keeps overlapping dots apart. */
	.gap {
		fill: var(--ground);
	}
	.inner {
		fill: var(--groove);
		pointer-events: none;
	}
	.dot.off circle:not(.gap) {
		opacity: 0.35;
	}
	.dot.dim {
		opacity: 0.22;
	}
	/* Right under the finger, the others glide out of the way. */
	.held {
		cursor: grabbing;
		transition: none;
	}
	.selected circle:last-of-type,
	.held circle:last-of-type,
	.dot:focus-visible circle:last-of-type {
		stroke: #fff;
		stroke-width: 3;
	}
	.hit {
		fill: transparent;
	}
</style>

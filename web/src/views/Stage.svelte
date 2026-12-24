<script lang="ts">
	import ChannelSheet from '../lib/ChannelSheet.svelte'
	import { fromAngle, inkOn, meanAngle, position, toAngle, wrap } from '../lib/fader.ts'
	import { audible } from '../lib/groups.ts'
	import { t } from '../lib/i18n.svelte.ts'
	import { live } from '../lib/live.svelte.ts'
	import type { Key } from '../lib/types.ts'

	let { open = $bindable() }: { open: string | null } = $props()
	let detail = $state<Key | null>(null)

	interface Spot {
		lane: number
		off: number
	}
	interface Dot {
		id: string
		name: string
		color: string
		srcs: Key[]
		angle: number
		level: number
		on: boolean
		/** Where it is drawn, if others are already at its angle: further in and to the side. */
		spot: Spot
	}
	const nx = $derived(live.aux?.kind === 'nx')
	const l = $derived(live.layout)
	const group = $derived(l.groups.find((g) => g.id === open) ?? null)
	const angleOf = (k: Key) => toAngle(live.sends[k].pan, nx, live.cfg.positive_is_left)

	const SIZE = 400
	const MID = SIZE / 2
	const RING = 158
	const LANES = 3
	const LANE = 44

	let drag = $state.raw<{ id: string; pointer: number; from: number; start: Record<Key, number>; moved: boolean; turn: number; spots: Map<string, Spot> } | null>(null)

	const at = (angle: number, r: number) => {
		const a = (angle * Math.PI) / 180
		return { x: MID + r * Math.sin(a), y: MID - r * Math.cos(a) }
	}
	const size = (d: Dot) => 15 + 11 * position(d.level)
	const drawn = (d: Dot, s = d.spot) => at(d.angle + s.off, RING - s.lane * LANE)

	/** In most mixes many channels are straight in front: finds each one the nearest free spot, loud ones first. */
	function arrange(list: Dot[]) {
		const placed: { x: number; y: number; r: number }[] = []
		for (const d of list.toSorted((a, b) => Number(b.id === l.mine) - Number(a.id === l.mine) || b.level - a.level)) {
			const r = Math.max(size(d) + 4, 24)
			let best = Infinity
			for (let lane = 0; lane < LANES; lane++) {
				for (let off = -88; off <= 88; off += 4) {
					// Who sits on the ring is exactly there. The others wait inside, with a line to their place.
					const cost = Math.abs(off) + (lane ? lane * 18 : off ? 90 : 0)
					if (cost >= best) continue
					const p = drawn(d, { lane, off })
					if (placed.some((q) => Math.hypot(p.x - q.x, p.y - q.y) < r + q.r)) continue
					best = cost
					d.spot = { lane, off }
				}
			}
			placed.push({ ...drawn(d), r })
		}
	}

	const dots: Dot[] = $derived.by(() => {
		const make = (id: string, name: string, color: string, members: Key[]): Dot => {
			// Silent channels do not pull on the position of their group.
			const heard = members.filter((k) => audible(live.sends[k]))
			const count = heard.length ? heard : members
			return {
				id, name, color, srcs: members, spot: { lane: 0, off: 0 }, on: heard.length > 0,
				angle: meanAngle(count.map(angleOf)),
				level: Math.max(...count.map((k) => live.sends[k].level)),
			}
		}
		let list = group
			? group.members.map((k) => make(k, live.name(k), live.color(k), [k]))
			: l.groups.filter((g) => !g.own).map((g) => make(g.id, g.name, g.color, g.members))
		// In the overview silent groups would only be in the way.
		if (!group) list = list.filter((d) => d.on || d.id === drag?.id)
		if (!group && l.mine && live.sends[l.mine]) list.unshift(make(l.mine, t('me'), live.color(l.mine), [l.mine]))
		// While one is dragged the others stay where they are.
		if (drag) for (const d of list) d.spot = drag.spots.get(d.id) ?? d.spot
		else arrange(list)
		return list
	})

	let svg = $state<SVGSVGElement>()
	function pointerAngle(e: PointerEvent): number {
		const b = svg!.getBoundingClientRect()
		return (Math.atan2(e.clientX - (b.left + b.width / 2), -(e.clientY - (b.top + b.height / 2))) * 180) / Math.PI
	}
	let tap = { id: '', at: 0, timer: 0 }

	function down(e: PointerEvent, d: Dot) {
		if (e.button !== 0) return
		svg?.setPointerCapture(e.pointerId)
		drag = { id: d.id, pointer: e.pointerId, from: pointerAngle(e), moved: false, turn: live.turn, spots: new Map(dots.map((x) => [x.id, x.spot])), start: Object.fromEntries(d.srcs.map((k) => [k, angleOf(k)])) }
	}
	function move(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.pointer) return
		if (drag.turn !== live.turn) return void (drag = null)
		const by = wrap(pointerAngle(e) - drag.from)
		if (!drag.moved && Math.abs(by) < 3) return
		if (!drag.moved) drag = { ...drag, moved: true }
		turn(drag.start, by)
	}
	function turn(start: Record<Key, number>, by: number) {
		live.set(Object.fromEntries(Object.entries(start).map(([k, a]) => [k, { pan: fromAngle(a + by, nx, live.cfg.positive_is_left) }])))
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
		tap = { id, at: Date.now(), timer: window.setTimeout(() => enter(d), 330) }
	}
	function enter(d: Dot) {
		if (d.srcs.length === 1) detail = d.srcs[0]
		else open = d.id
	}
	/** Stereo: a group keeps the distances it had when the finger came down. */
	let line: Record<Key, number> = {}
	function slide(d: Dot, to: number) {
		if (!d.srcs.every((k) => k in line)) line = Object.fromEntries(d.srcs.map((k) => [k, angleOf(k)]))
		const heard = d.srcs.filter((k) => audible(live.sends[k]))
		const was = meanAngle((heard.length ? heard : d.srcs).map((k) => line[k]))
		const by = to - was
		live.set(Object.fromEntries(d.srcs.map((k) => [k, { pan: fromAngle(Math.max(-90, Math.min(90, line[k] + by)), nx, live.cfg.positive_is_left) }])))
	}
	const side = (a: number) => (Math.abs(a) < 1 ? t('center') : `${Math.round(Math.abs(a) / 2)} ${t(a < 0 ? 'left' : 'right')}`)
	function key(e: KeyboardEvent, d: Dot) {
		const by = { ArrowLeft: -5, ArrowRight: 5 }[e.key]
		if (by) turn(Object.fromEntries(d.srcs.map((k) => [k, angleOf(k)])), by)
		else if (e.key === 'Enter') enter(d)
		else return
		e.preventDefault()
	}
</script>

<div class="view">
	<div class="chips">
		<button class={{ active: !group }} onclick={() => (open = null)}>{t('overview')}</button>
		{#each l.groups.filter((g) => g.members.length > 1) as g (g.id)}
			<button class={{ active: g.id === open }} onclick={() => (open = g.id)}><span class="swatch" style:background={g.color}></span>{g.name}</button>
		{/each}
	</div>
	{#if nx}
	<div class="space">
		<svg bind:this={svg} viewBox="0 0 {SIZE} {SIZE}" role="group" aria-label={t('tab_stage')} onpointermove={move} onpointerup={up} onpointercancel={up}>
			<circle class="ring" cx={MID} cy={MID} r={RING} />
			{#each [0, 45, 90, 135, 180, 225, 270, 315] as a (a)}
				{const p = $derived(at(a, RING - 5))}
				{const q = $derived(at(a, RING + 5))}
				<line class="ring" x1={p.x} y1={p.y} x2={q.x} y2={q.y} />
			{/each}
			<text class="mark" x={MID} y="14">{t('front')}</text>
			<text class="mark" x={MID} y={SIZE - 5}>{t('behind')}</text>
			<!-- Head from above, nose to the front -->
			<g class="head">
				<path d="M{MID - 7} {MID - 24}L{MID} {MID - 35}L{MID + 7} {MID - 24}" />
				<rect x={MID - 31} y={MID - 9} width="8" height="18" rx="4" />
				<rect x={MID + 23} y={MID - 9} width="8" height="18" rx="4" />
				<circle cx={MID} cy={MID} r="25" />
			</g>
			{#each dots.filter((d) => d.spot.lane || d.spot.off) as d (d.id)}
				{const p = $derived(drawn(d))}
				{const edge = $derived(at(d.angle, RING))}
				<line class="ring" x1={p.x} y1={p.y} x2={edge.x} y2={edge.y} />
			{/each}
			{#each dots.toSorted((a, b) => Number(a.id === drag?.id) - Number(b.id === drag?.id)) as d (d.id)}
				{const p = $derived(drawn(d))}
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
					{#if d.srcs.length > 1}<circle cx={p.x} cy={p.y} r={size(d) + 4} fill="none" stroke={d.color} stroke-width="2" />{/if}
					<circle cx={p.x} cy={p.y} r={size(d)} fill={d.color} />
					<text x={p.x} y={p.y + 4.500} fill={d.on ? inkOn(d.color) : 'var(--ink)'}>{d.name.length > 9 ? d.name.slice(0, 8) + '…' : d.name}</text>
				</g>
			{/each}
		</svg>
	</div>
	{:else}
		<!-- Plain stereo has no front and back: one line per source says it better than a circle. -->
		<div class="lines">
			{#each dots as d (d.id)}
				<span class="swatch" style:background={d.color}></span>
				<button class="plain clip" onclick={() => enter(d)}>{d.name}</button>
				<input
					type="range"
					min="-90"
					max="90"
					step="2"
					value={d.angle}
					disabled={!live.canEdit}
					aria-label={d.name}
					aria-valuetext={side(d.angle)}
					onpointerdown={() => (line = Object.fromEntries(d.srcs.map((k) => [k, angleOf(k)])))}
					oninput={(e) => slide(d, e.currentTarget.valueAsNumber)}
					ondblclick={() => turn(Object.fromEntries(d.srcs.map((k) => [k, angleOf(k)])), -d.angle)}
				/>
				<span class="soft">{side(d.angle)}</span>
			{/each}
		</div>
	{/if}
	<p class="soft hint">{t(nx ? 'stage_hint' : 'stage_hint_stereo')}</p>
</div>
{#if detail}<ChannelSheet src={detail} onclose={() => (detail = null)} />{/if}

<style>
	.view {
		flex: 1;
		min-height: 0;
		display: flex;
		flex-direction: column;
	}
	.chips {
		display: flex;
		flex: none;
		gap: 6px;
		overflow-x: auto;
		padding: 8px;
		scrollbar-width: none;
	}
	.chips button {
		display: flex;
		align-items: center;
		gap: 7px;
		flex: none;
		min-height: 42px;
		padding: 0 12px;
	}
	.chips .active {
		box-shadow: inset 0 0 0 2px var(--ink);
	}
	.space {
		flex: 1;
		min-height: 0;
		display: grid;
		place-items: center;
	}
	.space svg {
		width: 100%;
		height: 100%;
		max-width: 760px;
		touch-action: none;
		user-select: none;
		-webkit-user-select: none;
	}
	.lines {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		display: grid;
		grid-template-columns: auto minmax(60px, 90px) minmax(0, 1fr) 64px;
		align-items: center;
		align-content: start;
		gap: 0 10px;
		padding: 0 14px;
		width: 100%;
		max-width: 760px;
		margin: 0 auto;
	}
	.lines button {
		text-align: left;
		padding: 0;
		color: var(--ink);
	}
	.lines .soft {
		text-align: right;
		font-size: 15px;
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
	.head {
		fill: var(--raised);
		stroke: #7a8694;
		stroke-width: 1.500;
		stroke-linejoin: round;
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
	.dot.off circle {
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
	.hint {
		padding: 4px 16px 10px;
		text-align: center;
		font-size: 15px;
	}
	@media (max-height: 480px) {
		.hint {
			display: none;
		}
	}
</style>

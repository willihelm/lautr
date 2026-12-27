<script lang="ts">
	import ChannelSheet from './ChannelSheet.svelte'
	import { inkOn, pointerAngle, widthArc, wrap } from './fader.ts'
	import Head from './Head.svelte'
	import { t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import { angleOf, anglesOf, dotOf, middle, turn, widthOf, type Angles } from './pan.ts'
	import Position from './Position.svelte'
	import Ring from './Ring.svelte'
	import Sheet from './Sheet.svelte'
	import type { Key } from './types.ts'

	/** One channel, or a group: the slider moves it as a whole, the dots on the ring one by one. */
	let { srcs, name, color, onclose }: { srcs: Key[]; name: string; color: string; onclose: () => void } = $props()
	const nx = $derived(live.aux?.kind === 'nx')
	const width = $derived(widthOf(srcs))
	const known = $derived(srcs.filter((k) => live.sends[k]))
	const dot = $derived.by(() => {
		if (!known.length) return { x: 0, y: 0 }
		const a = (angleOf(known[0]) * Math.PI) / 180
		return { x: 120 + 92 * Math.sin(a), y: 120 - 92 * Math.cos(a) }
	})
	let detail = $state<Key | null>(null)
	function toFront() {
		const from = anglesOf(srcs)
		turn(from, -middle(srcs, from))
	}

	// Like the faders: the finger moves the dot from where it is, a touch alone changes nothing.
	let svg = $state<SVGSVGElement>()
	let drag = $state.raw<{ id: number; from: number; start: Angles; turn: number } | null>(null)
	function down(e: PointerEvent) {
		if (!live.canEdit || e.button !== 0 || drag) return
		svg!.setPointerCapture(e.pointerId)
		drag = { id: e.pointerId, from: pointerAngle(svg!, e), start: anglesOf(srcs), turn: live.turn }
	}
	function move(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.id) return
		if (drag.turn !== live.turn) return void (drag = null)
		turn(drag.start, wrap(pointerAngle(svg!, e) - drag.from))
	}
	function up(e: PointerEvent) {
		if (e.pointerId === drag?.id) drag = null
	}
</script>

{#if known.length}
	<Sheet title={name} {color} {onclose}>
		{#if nx && srcs.length > 1}
			<div class="group"><Ring items={known.map(dotOf)} label={name} onenter={(d) => (detail = d.id)} /></div>
			<p class="soft">{t('pan_group_hint')}</p>
		{:else if nx}
			<!-- The slider below does the same for keyboard and screen reader. -->
			<svg bind:this={svg} data-touch="none" class={{ held: drag }} viewBox="0 -8 240 256" aria-hidden="true" onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up}>
				<rect y="-8" width="240" height="256" fill="transparent" />
				<circle class="ring" cx="120" cy="120" r="92" />
				<text x="120" y="5">{t('front')}</text>
				<text x="120" y="243">{t('behind')}</text>
				<Head x={120} y={120} r={25} />
				{#if width}<path class={['width', { swapped: width < 0 }]} d={widthArc(120, 120, 92, angleOf(srcs[0]), width)} stroke={color} />{/if}
				<circle class="dot" cx={dot.x} cy={dot.y} r="15" fill={color} stroke={inkOn(color)} />
			</svg>
		{/if}
		<Position {srcs} />
		<button disabled={!live.canEdit} onclick={toFront}>{t(nx ? 'to_front' : 'to_center')}</button>
	</Sheet>
{/if}
{#if detail}<ChannelSheet src={detail} onclose={() => (detail = null)} />{/if}

<style>
	.group {
		--behind: var(--panel);
		height: 360px;
		max-height: 50vh;
	}
	p {
		margin: 0;
		text-align: center;
		font-size: 15px;
	}
	svg {
		width: 100%;
		max-width: 300px;
		max-height: 42vh;
		margin: 0 auto;
		cursor: grab;
		touch-action: none;
		user-select: none;
		-webkit-user-select: none;
	}
	.held {
		cursor: grabbing;
	}
	.ring {
		fill: none;
		stroke: #56616f;
		stroke-width: 2;
	}
	.width {
		fill: none;
		stroke-width: 7;
		stroke-linecap: round;
	}
	/* Left and right are swapped. */
	.swapped {
		stroke: var(--swapped);
		stroke-linecap: butt;
		stroke-dasharray: 8 5;
	}
	.dot {
		stroke-width: 1.500;
	}
	.held .dot {
		stroke: #fff;
		stroke-width: 3;
	}
	text {
		fill: var(--soft);
		font-size: 13px;
		text-anchor: middle;
	}
</style>

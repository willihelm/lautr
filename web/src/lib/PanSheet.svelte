<script lang="ts">
	import { fromAngle, inkOn, pointerAngle, toAngle, wrap } from './fader.ts'
	import Head from './Head.svelte'
	import { t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import Position from './Position.svelte'
	import Sheet from './Sheet.svelte'
	import type { Key } from './types.ts'

	let { src, onclose }: { src: Key; onclose: () => void } = $props()
	const s = $derived(live.sends[src])
	const nx = $derived(live.aux?.kind === 'nx')
	const angle = $derived(s ? toAngle(s.pan, nx, live.cfg.positive_is_left) : 0)
	const dot = $derived({ x: 120 + 92 * Math.sin((angle * Math.PI) / 180), y: 120 - 92 * Math.cos((angle * Math.PI) / 180) })
	const set = (deg: number) => live.set({ [src]: { pan: fromAngle(deg, nx, live.cfg.positive_is_left) } })

	// Like the faders: the finger moves the dot from where it is, a touch alone changes nothing.
	let svg = $state<SVGSVGElement>()
	let drag = $state.raw<{ id: number; from: number; start: number; turn: number } | null>(null)
	function down(e: PointerEvent) {
		if (!live.canEdit || e.button !== 0 || drag) return
		svg!.setPointerCapture(e.pointerId)
		drag = { id: e.pointerId, from: pointerAngle(svg!, e), start: angle, turn: live.turn }
	}
	function move(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.id) return
		if (drag.turn !== live.turn) return void (drag = null)
		set(drag.start + wrap(pointerAngle(svg!, e) - drag.from))
	}
	function up(e: PointerEvent) {
		if (e.pointerId === drag?.id) drag = null
	}
</script>

{#if s}
	<Sheet title={live.name(src)} color={live.color(src)} {onclose}>
		{#if nx}
			<!-- The slider below does the same for keyboard and screen reader. -->
			<svg bind:this={svg} class={{ held: drag }} viewBox="0 -8 240 256" aria-hidden="true" onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up}>
				<rect y="-8" width="240" height="256" fill="transparent" />
				<circle class="ring" cx="120" cy="120" r="92" />
				<text x="120" y="5">{t('front')}</text>
				<text x="120" y="243">{t('behind')}</text>
				<Head x={120} y={120} r={25} />
				<circle class="dot" cx={dot.x} cy={dot.y} r="15" fill={live.color(src)} stroke={inkOn(live.color(src))} />
			</svg>
		{/if}
		<Position {src} />
		<button disabled={!live.canEdit} onclick={() => set(0)}>{t(nx ? 'to_front' : 'to_center')}</button>
	</Sheet>
{/if}

<style>
	svg {
		width: 100%;
		max-width: 300px;
		max-height: 42dvh;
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

<script lang="ts">
	import { widthArc } from './fader.ts'
	import { t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import type { Key } from './types.ts'

	/**
	 * The width of one stereo channel as a knob: up or right is wider, a double tap brings back 100 %.
	 * 0 is at the top. To the left of it LV1 swaps the sides, so a drag stops there and only the next one goes on.
	 */
	let { src, name }: { src: Key; name: string } = $props()
	const width = $derived(live.sends[src].width)
	const percent = $derived(Math.round(Math.abs(width) * 100))

	const START = 5
	const DOUBLE = 350
	/** Pixels from 0 to 100 %. */
	const WAY = 130
	/** Degrees from the top to 100 %. */
	const FULL = 135
	let tapped = -DOUBLE
	let drag: { id: number; x: number; y: number; from: number; moved: boolean; turn: number } | null = null

	const go = (v: number, from = 0) => {
		const to = Math.max(from > 0 ? 0 : -1, Math.min(from < 0 ? 0 : 1, v))
		live.set({ [src]: { width: Math.round(to * 100) / 100 } })
	}
	function down(e: PointerEvent) {
		if (!live.canEdit || e.button !== 0 || drag) return
		;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
		drag = { id: e.pointerId, x: e.clientX, y: e.clientY, from: width, moved: false, turn: live.turn }
	}
	function move(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.id) return
		if (drag.turn !== live.turn || !live.canEdit) return void (drag = null)
		if (!drag.moved) {
			if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < START) return
			// From here on, so that it does not jump.
			Object.assign(drag, { moved: true, x: e.clientX, y: e.clientY })
		}
		go(drag.from + (e.clientX - drag.x - (e.clientY - drag.y)) / WAY, drag.from)
	}
	function up(e: PointerEvent) {
		if (e.pointerId !== drag?.id) return
		const tap = !drag.moved && drag.turn === live.turn && live.canEdit
		drag = null
		if (tap && e.timeStamp - tapped < DOUBLE) {
			go(1)
			tapped = -DOUBLE
		} else tapped = tap ? e.timeStamp : -DOUBLE
	}
	function cancel(e: PointerEvent) {
		if (e.pointerId === drag?.id) drag = null
	}
	function key(e: KeyboardEvent) {
		const by = { ArrowRight: 0.05, ArrowUp: 0.05, ArrowLeft: -0.05, ArrowDown: -0.05 }[e.key]
		if (!by || !live.canEdit) return
		go(width + by, width)
		e.preventDefault()
	}
</script>

<div
	class={['knob', { idle: !live.canEdit, swapped: width < 0 }]}
	role="slider"
	data-touch="none"
	tabindex="0"
	aria-label="{t('width')}, {name}"
	aria-valuemin={-100}
	aria-valuemax={100}
	aria-valuenow={Math.round(width * 100)}
	aria-valuetext="{width < 0 ? `${t('swapped')}, ` : ''}{percent} %"
	aria-disabled={!live.canEdit}
	onpointerdown={down}
	onpointermove={move}
	onpointerup={up}
	onpointercancel={cancel}
	onkeydown={key}
>
	<svg viewBox="0 0 64 58" aria-hidden="true">
		<path class="track" d={widthArc(32, 32, 28, 0, 1, FULL)} />
		{#if width}<path class="value" d={widthArc(32, 32, 28, (width * FULL) / 2, width, FULL / 2)} />{/if}
		<circle class="cap" cx="32" cy="32" r="22" />
		<path class="hand" d="M32 11.500v4" transform="rotate({width * FULL} 32 32)" />
		<text x="32" y="38">{percent}%</text>
	</svg>
	<span>{t('width')}</span>
</div>

<style>
	.knob {
		--c: var(--ink);
		width: 72px;
		text-align: center;
		font-size: 13px;
		line-height: 1;
		cursor: ns-resize;
		touch-action: none;
		user-select: none;
		-webkit-user-select: none;
		-webkit-touch-callout: none;
	}
	.swapped {
		--c: var(--swapped);
	}
	.idle {
		opacity: 0.4;
	}
	svg {
		display: block;
		width: 100%;
	}
	.track,
	.value,
	.hand {
		fill: none;
		stroke-width: 4;
		stroke-linecap: round;
	}
	.track {
		stroke: var(--groove);
	}
	.value,
	.hand {
		stroke: var(--c);
	}
	.hand {
		stroke-width: 3;
	}
	.cap {
		fill: var(--raised);
	}
	text {
		fill: var(--c);
		font-size: 13px;
		font-weight: 600;
		text-anchor: middle;
	}
</style>

<script lang="ts">
	import { live } from './live.svelte.ts'

	interface Props {
		/** 0 to 1 */
		value: number
		label: string
		text: string
		step: number
		onmove: (v: number) => void
		/** Double tap: back to the default. */
		onreset: () => void
	}
	let { value, label, text, step, onmove, onreset }: Props = $props()

	// Like the faders: it moves with the finger from where it is. A tap on the far end of an
	// ordinary slider would throw the whole mix to full volume.
	// It starts after a few pixels, so that a tap moves nothing.
	const START = 6
	const DOUBLE = 350
	let tapped = -DOUBLE
	let drag: { id: number; x0: number; x: number | null; from: number; width: number; turn: number } | null = null
	const go = (v: number) => onmove(Math.max(0, Math.min(1, v)))
	function down(e: PointerEvent) {
		if (!live.canEdit || e.button !== 0 || drag) return
		const el = e.currentTarget as HTMLElement
		drag = { id: e.pointerId, x0: e.clientX, x: null, from: value, width: el.clientWidth, turn: live.turn }
		el.setPointerCapture(e.pointerId)
	}
	function move(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.id) return
		if (drag.turn !== live.turn || !live.canEdit) return void (drag = null)
		if (drag.x === null && Math.abs(e.clientX - drag.x0) >= START) drag.x = e.clientX
		if (drag.x !== null) go(drag.from + (e.clientX - drag.x) / drag.width)
	}
	function up(e: PointerEvent) {
		if (e.pointerId !== drag?.id) return
		const tap = drag.x === null && drag.turn === live.turn && live.canEdit
		drag = null
		if (tap && e.timeStamp - tapped < DOUBLE) {
			onreset()
			tapped = -DOUBLE
		} else tapped = tap ? e.timeStamp : -DOUBLE
	}
	function cancel(e: PointerEvent) {
		if (e.pointerId === drag?.id) drag = null
	}
	/** Once it slides the page must not scroll, or Safari may take the finger away. `ontouchmove` would be passive. */
	const keepPage = (node: HTMLElement) => {
		const stay = (e: TouchEvent) => {
			if (drag && drag.x !== null && e.cancelable) e.preventDefault()
		}
		node.addEventListener('touchmove', stay, { passive: false })
		return () => node.removeEventListener('touchmove', stay)
	}
	function key(e: KeyboardEvent) {
		const by = { ArrowRight: step, ArrowUp: step, ArrowLeft: -step, ArrowDown: -step }[e.key]
		if (!by || !live.canEdit) return
		go(value + by)
		e.preventDefault()
	}
</script>

<div
	class={['slide', { idle: !live.canEdit }]}
	role="slider"
	data-touch="pan-y"
	tabindex="0"
	aria-label={label}
	aria-valuemin={0}
	aria-valuemax={100}
	aria-valuenow={Math.round(value * 100)}
	aria-valuetext={text}
	aria-disabled={!live.canEdit}
	onpointerdown={down}
	onpointermove={move}
	onpointerup={up}
	onpointercancel={cancel}
	onkeydown={key}
	{@attach keepPage}
>
	<div class="track"><div class="fill" style:width="{value * 100}%"></div></div>
	<div class="knob" style:left="{value * 100}%"></div>
</div>

<style>
	.slide {
		--c: var(--ink);
		position: relative;
		width: 100%;
		height: 44px;
		cursor: ew-resize;
		touch-action: pan-y;
		user-select: none;
		-webkit-user-select: none;
	}
	.idle {
		opacity: 0.4;
	}
	.track {
		position: absolute;
		inset: 19px 0;
		border-radius: 3px;
		background: var(--groove);
		overflow: hidden;
	}
	.fill {
		height: 100%;
		background: var(--c);
	}
	.knob {
		position: absolute;
		top: 12px;
		width: 20px;
		height: 20px;
		margin-left: -10px;
		border-radius: 50%;
		background: var(--c);
	}
</style>

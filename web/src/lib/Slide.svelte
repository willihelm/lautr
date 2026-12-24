<script lang="ts">
	import { live } from './live.svelte.ts'

	interface Props {
		/** 0 to 1 */
		value: number
		label: string
		text: string
		soft?: boolean
		step: number
		onmove: (v: number) => void
	}
	let { value, label, text, soft = false, step, onmove }: Props = $props()

	// Like the faders: it moves with the finger from where it is. A tap on the far end of an
	// ordinary slider would throw the whole mix to full volume.
	let drag: { id: number; x: number; from: number; width: number; turn: number } | null = null
	const go = (v: number) => onmove(Math.max(0, Math.min(1, v)))
	function down(e: PointerEvent) {
		if (!live.canEdit || e.button !== 0) return
		const el = e.currentTarget as HTMLElement
		drag = { id: e.pointerId, x: e.clientX, from: value, width: el.clientWidth, turn: live.turn }
		el.setPointerCapture(e.pointerId)
	}
	function move(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.id) return
		if (drag.turn !== live.turn || !live.canEdit) return up()
		if (Math.abs(e.clientX - drag.x) > 3) go(drag.from + (e.clientX - drag.x) / drag.width)
	}
	const up = () => void (drag = null)
	function key(e: KeyboardEvent) {
		const by = { ArrowRight: step, ArrowUp: step, ArrowLeft: -step, ArrowDown: -step }[e.key]
		if (!by || !live.canEdit) return
		go(value + by)
		e.preventDefault()
	}
</script>

<div
	class={['slide', { soft, idle: !live.canEdit }]}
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
	onpointercancel={up}
	onkeydown={key}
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
	.soft {
		--c: var(--soft);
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

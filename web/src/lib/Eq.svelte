<script lang="ts">
	import { curvePath, F_MAX, F_MIN, freqAt, freqPos, G_MAX, gainPos, gainStep, parseHz } from './eq.ts'
	import { dB } from './fader.ts'
	import { t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'

	const [W, H] = [1000, 360]
	const m = $derived(live.master)
	const bands = $derived(Object.entries(m.eq))

	// Dots move in both directions, faders only up and down. Like all faders they move with the finger
	// from where they are. A direction joins in after a few pixels, so that turning up a band does not
	// shift its frequency by accident.
	const START = 6
	let drag: { id: number; band: string; x: number | null; y: number | null; x0: number; y0: number; pos: number; gain: number; width: number; height: number; turn: number } | null = null
	let active = $state<string | null>(null)

	function down(e: PointerEvent, band: string, width: number, height: number) {
		if (!live.canEdit || e.button !== 0 || drag) return
		;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
		const b = m.eq[band]
		drag = { id: e.pointerId, band, x: null, y: null, x0: e.clientX, y0: e.clientY, pos: freqPos(b.freq), gain: b.gain, width, height, turn: live.turn }
		active = band
	}
	function move(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.id) return
		if (drag.turn !== live.turn || !live.canEdit || !m.eq[drag.band]) return up(e)
		if (drag.width && drag.x === null && Math.abs(e.clientX - drag.x0) >= START) drag.x = e.clientX
		if (drag.y === null && Math.abs(e.clientY - drag.y0) >= START) drag.y = e.clientY
		const to: { freq?: number; gain?: number } = {}
		if (drag.x !== null) to.freq = freqAt(drag.pos + (e.clientX - drag.x) / drag.width)
		if (drag.y !== null) to.gain = gainStep(drag.gain - ((e.clientY - drag.y) / drag.height) * 2 * G_MAX)
		if (to.freq !== undefined || to.gain !== undefined) live.setEq(drag.band, to)
	}
	function up(e: PointerEvent) {
		if (e.pointerId !== drag?.id) return
		drag = null
		active = null
	}
	function key(e: KeyboardEvent, band: string) {
		const by = { ArrowUp: 0.5, ArrowRight: 0.5, ArrowDown: -0.5, ArrowLeft: -0.5 }[e.key]
		if (!by) return
		live.setEq(band, { gain: gainStep(m.eq[band].gain + by) })
		e.preventDefault()
	}
	function type(input: HTMLInputElement, band: string) {
		const freq = parseHz(input.value)
		if (freq !== null) live.setEq(band, { freq })
		input.value = String(Math.round(m.eq[band].freq))
	}
	let plot: HTMLElement
</script>

<div class={['eq', { idle: !live.canEdit }]}>
	<div class="graph">
		<div class="plot" bind:this={plot}>
			<svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" aria-hidden="true">
				{#each [12, 6, -6, -12] as g (g)}<path class="grid" d="M0 {gainPos(g) * H}H{W}" />{/each}
				{#each [100, 1000, 10000] as f (f)}<path class="grid" d="M{freqPos(f) * W} 0V{H}" />{/each}
				<path class="grid zero" d="M0 {H / 2}H{W}" />
				{#if m.cut.length}<path class="cut" d={curvePath(m.cut, W, H)} />{/if}
				<path class="curve" d={curvePath(m.curve, W, H)} />
			</svg>
			{#each [[100, '100'], [1000, '1k'], [10000, '10k']] as const as [f, text] (f)}<span class="mark" style:left="{freqPos(f) * 100}%">{text}</span>{/each}
			{#each bands as [n, b] (n)}
				<!-- For the finger only: the fader and the field below do the same for everybody else. -->
				<div
					class={['dot', { off: !b.on, active: active === n }]}
					data-touch="none"
					aria-hidden="true"
					style:left="{freqPos(b.freq) * 100}%"
					style:top="{gainPos(b.gain) * 100}%"
					onpointerdown={(e) => down(e, n, plot.clientWidth, plot.clientHeight)}
					onpointermove={move}
					onpointerup={up}
					onpointercancel={up}
				>
					<span>{n}</span>
				</div>
			{/each}
		</div>
	</div>

	<div class="bands">
		{#each bands as [n, b] (n)}
			<div class={['band', { off: !b.on }]} role="group" aria-label={t('eq_band', { n })}>
				<button aria-pressed={b.on} aria-label={t('eq_band', { n })} disabled={!live.canEdit} onclick={() => live.setEq(n, { on: !b.on })}>{n}</button>
				<div
					class="fader"
					role="slider"
					data-touch="pan-x"
					tabindex="0"
					aria-label="{t('eq_band', { n })}, {t('eq_gain')}"
					aria-orientation="vertical"
					aria-valuemin={-G_MAX}
					aria-valuemax={G_MAX}
					aria-valuenow={b.gain}
					aria-valuetext="{dB(b.gain)} dB"
					aria-disabled={!live.canEdit}
					onpointerdown={(e) => down(e, n, 0, e.currentTarget.clientHeight)}
					onpointermove={move}
					onpointerup={up}
					onpointercancel={up}
					onkeydown={(e) => key(e, n)}
				>
					<div class="fill" style:top="{Math.min(0.5, gainPos(b.gain)) * 100}%" style:height="{Math.abs(gainPos(b.gain) - 0.5) * 100}%"></div>
					<div class="handle" style:top="{gainPos(b.gain) * 100}%"></div>
					<span class="value">{b.on ? dB(b.gain) : t('off')}</span>
				</div>
				<label>
					<input
						inputmode="decimal"
						enterkeyhint="done"
						autocomplete="off"
						aria-label="{t('eq_band', { n })}, {t('eq_freq')} ({F_MIN}–{F_MAX} Hz)"
						value={Math.round(b.freq)}
						disabled={!live.canEdit}
						onfocus={(e) => e.currentTarget.select()}
						onchange={(e) => type(e.currentTarget, n)}
						onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
					/>
					<span class="soft">Hz</span>
				</label>
			</div>
		{/each}
	</div>
</div>

<style>
	.eq {
		display: grid;
		gap: 10px;
	}
	.graph {
		background: var(--groove);
		border-radius: 10px;
		padding: 14px 12px 26px;
	}
	.plot {
		position: relative;
		height: 210px;
	}
	svg {
		display: block;
		width: 100%;
		height: 100%;
		overflow: hidden;
	}
	path {
		fill: none;
		stroke: var(--ink);
		stroke-width: 3;
		stroke-linejoin: round;
		vector-effect: non-scaling-stroke;
	}
	.grid {
		stroke: #ffffff17;
		stroke-width: 1;
	}
	.zero {
		stroke: #ffffff4d;
	}
	.cut {
		stroke: var(--soft);
		stroke-width: 1.5;
		opacity: 0.7;
	}
	.mark {
		position: absolute;
		top: 100%;
		width: 40px;
		margin: 3px 0 0 -20px;
		text-align: center;
		font-size: 13px;
		color: var(--soft);
	}
	/* Larger than it looks, for the finger. */
	.dot {
		position: absolute;
		width: 48px;
		height: 48px;
		margin: -24px 0 0 -24px;
		padding: 9px;
		touch-action: none;
		cursor: grab;
		user-select: none;
		-webkit-user-select: none;
	}
	.dot span {
		display: block;
		border-radius: 50%;
		background: var(--ink);
		color: #15191e;
		font-weight: 600;
		line-height: 30px;
		text-align: center;
		box-shadow: 0 0 0 3px var(--groove);
	}
	.dot.off span {
		background: var(--groove);
		color: var(--soft);
		box-shadow: inset 0 0 0 2px var(--soft);
	}
	.dot.active {
		z-index: 1;
		cursor: grabbing;
	}
	.dot.active span {
		box-shadow: 0 0 0 9px #ffffff30;
	}
	.idle .dot,
	.idle .fader {
		opacity: 0.5;
		cursor: default;
	}
	.bands {
		display: grid;
		grid-auto-flow: column;
		grid-auto-columns: minmax(0, 1fr);
		gap: 6px;
	}
	.band {
		display: grid;
		gap: 3px;
		min-width: 0;
	}
	.band button {
		min-height: 44px;
		padding: 0;
		border-radius: 10px 10px 5px 5px;
		background: var(--ink);
		color: #15191e;
		font-weight: 600;
	}
	.band.off button {
		background: var(--raised);
		color: var(--off);
	}
	.fader {
		position: relative;
		height: 200px;
		overflow: hidden;
		border-radius: 5px;
		background: linear-gradient(#ffffff4d, #ffffff4d) 0 50% / 100% 1px no-repeat var(--groove);
		touch-action: pan-x;
		cursor: ns-resize;
		user-select: none;
		-webkit-user-select: none;
	}
	.fill {
		position: absolute;
		left: 0;
		right: 0;
		background: var(--ink);
		opacity: 0.35;
	}
	.handle {
		position: absolute;
		left: 0;
		right: 0;
		height: 4px;
		margin-top: -2px;
		background: var(--ink);
	}
	.off .handle {
		background: var(--soft);
	}
	.value {
		position: absolute;
		left: 4px;
		right: 4px;
		bottom: 5px;
		text-align: center;
		font-weight: 600;
		border-radius: 4px;
		background: #161a20d9;
		pointer-events: none;
	}
	.off .value {
		color: var(--off);
	}
	label {
		position: relative;
		display: block;
	}
	.band input {
		padding: 0 24px 0 4px;
		text-align: center;
		border-radius: 5px 5px 10px 10px;
	}
	label span {
		position: absolute;
		right: 7px;
		top: 0;
		line-height: 48px;
		font-size: 13px;
		pointer-events: none;
	}
</style>

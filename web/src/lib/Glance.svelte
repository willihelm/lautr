<script lang="ts">
	import { curvePath, sum } from './eq.ts'
	import { dB } from './fader.ts'
	import { t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import Meter from './Meter.svelte'

	/** Volume, signal and EQ of the whole mix, to see what is wrong without leaving the faders. */
	let { onclick }: { onclick: () => void } = $props()

	// Closer than the big picture: at this size 3 dB would hardly be seen on its ±18 dB.
	const [W, H, TOP] = [54, 28, 12]
	const m = $derived(live.master)
	const line = $derived(curvePath(sum(m.curve, m.cut), W, H, TOP))
	const level = $derived(m.gain === null ? '' : m.mute ? t('out_muted') : `${dB(m.gain)} dB`)
	const signal = $derived(live.auxKey ? live.meter([live.auxKey]) : null)
</script>

{#if level || Object.keys(m.eq).length}
	<button class="plain" aria-label="{t('tab_out')}: {t('out_level')} {level}" {onclick}>
		{#if Object.keys(m.eq).length}
			<span class="eq">
				<svg viewBox="0 0 {W} {H}" width={W} height={H} aria-hidden="true">
					<path class="area" d="{line}V{H / 2}H0Z" />
					<path class="zero" d="M0 {H / 2}H{W}" />
					<path class="line" d={line} />
				</svg>
			</span>
		{/if}
		{#if level}
			<span class="out">
				<strong class={{ gone: m.mute }}>{level}</strong>
				{#if signal !== null}<span class="signal"><Meter db={signal} flat /></span>{/if}
			</span>
		{/if}
	</button>
{/if}

<style>
	button {
		flex: none;
		display: flex;
		align-items: center;
		min-height: 44px;
		margin-right: -8px;
		padding: 0 8px;
	}
	.eq {
		overflow: hidden;
		border-radius: 4px;
		background: var(--groove);
	}
	svg {
		display: block;
	}
	path {
		fill: none;
	}
	.area {
		fill: var(--soft);
		opacity: 0.35;
	}
	.zero {
		stroke: #56616f;
	}
	.line {
		stroke: var(--ink);
		stroke-width: 1.5;
		stroke-linejoin: round;
	}
	/* As wide as the longest value, so that the names beside it stand still. */
	.out {
		display: grid;
		gap: 3px;
		width: 58px;
		margin-left: 8px;
		text-align: right;
	}
	strong {
		font-size: 16px;
		line-height: 1.1;
		font-weight: 600;
		color: var(--ink);
		white-space: nowrap;
	}
	.gone {
		color: var(--off);
	}
	.signal {
		height: 5px;
	}
</style>

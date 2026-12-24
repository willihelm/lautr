<script lang="ts">
	import { onMount } from 'svelte'
	import { dB, levelAt, position } from '../lib/fader.ts'
	import { t } from '../lib/i18n.svelte.ts'
	import { live } from '../lib/live.svelte.ts'
	import Slide from '../lib/Slide.svelte'

	const LOW = Math.log2(20)
	const SPAN = Math.log2(20000) - LOW

	onMount(() => live.probe())
	const m = $derived(live.master)
	const bands = $derived(Object.entries(m.eq))
	const top = $derived(position(live.cfg.max_level))
	const known = $derived(m.gain !== null)
	const step = (by: number) => live.setMaster({ gain: Math.round(Math.max(-144, Math.min(live.cfg.max_level, Math.max(-60, m.gain ?? -60) + by)) * 10) / 10 })
	const hz = (f: number) => (f >= 1000 ? `${(f / 1000).toFixed(f >= 10000 ? 0 : 1)} kHz` : `${Math.round(f)} Hz`)
</script>

<div class="page">
	<section class="stack">
		<div class="row">
			<h2 class="grow">{t('out_level')}</h2>
			<strong class="big">{known ? (m.mute ? t('off') : `${dB(m.gain!)} dB`) : ''}</strong>
		</div>
		{#if known}
			<div class="row">
				<button class="step" disabled={!live.canEdit} aria-label={t('less_of', { name: t('out_level') })} onclick={() => step(-live.cfg.step)}>−</button>
				<Slide value={position(m.gain!) / top} label={t('out_level')} text="{dB(m.gain!)} dB" step={0.01} onmove={(v) => live.setMaster({ gain: levelAt(v * top) })} />
				<button class="step" disabled={!live.canEdit} aria-label={t('more_of', { name: t('out_level') })} onclick={() => step(live.cfg.step)}>+</button>
			</div>
			<label class="row"><span class="grow">{t('out_mute')}</span><input type="checkbox" checked={m.mute ?? false} disabled={!live.canEdit} onchange={(e) => live.setMaster({ mute: e.currentTarget.checked })} /></label>
		{:else}
			<p class="soft">{t('out_unknown')}</p>
		{/if}
	</section>

	<section class="stack">
		<h2>{t('eq')}</h2>
		{#each bands as [n, b] (n)}
			<div class="band">
				<span>{t('eq_gain')}</span>
				<Slide value={(b.gain + 12) / 24} label="{t('eq_gain')} {hz(b.freq)}" text="{dB(b.gain)} dB" step={0.5 / 24} onmove={(v) => live.setEq(n, { gain: Math.round((v * 24 - 12) * 2) / 2 })} />
				<strong>{dB(b.gain)} dB</strong>
				<span>{t('eq_freq')}</span>
				<Slide soft value={(Math.log2(Math.max(20, b.freq)) - LOW) / SPAN} label={t('eq_freq')} text={hz(b.freq)} step={0.01} onmove={(v) => live.setEq(n, { freq: Math.round(2 ** (LOW + v * SPAN)) })} />
				<strong>{hz(b.freq)}</strong>
			</div>
		{:else}
			<p class="soft">{t('eq_none')}</p>
		{/each}
		{#if bands.length}<button disabled={!live.canEdit || bands.every(([, b]) => b.gain === 0)} onclick={() => bands.forEach(([n]) => live.setEq(n, { gain: 0 }))}>{t('flat')}</button>{/if}
	</section>
</div>

<style>
	section + section {
		margin-top: 32px;
	}
	.big {
		font-size: 24px;
	}
	.step {
		width: 64px;
		flex: none;
		padding: 0;
		font-size: 26px;
	}
	.band {
		background: var(--panel);
		border-radius: 10px;
		padding: 6px 14px;
		display: grid;
		grid-template-columns: 68px minmax(0, 1fr) 66px;
		align-items: center;
		column-gap: 10px;
	}
	.band strong {
		text-align: right;
	}
</style>

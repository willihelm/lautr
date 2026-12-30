<script lang="ts">
	import { onMount } from 'svelte'
	import Eq from '../lib/Eq.svelte'
	import Icon from '../lib/Icon.svelte'
	import { dB, FLOOR, levelAt, MINUS_INF, position } from '../lib/fader.ts'
	import Meter from '../lib/Meter.svelte'
	import { t } from '../lib/i18n.svelte.ts'
	import { live } from '../lib/live.svelte.ts'
	import Slide from '../lib/Slide.svelte'

	// The server asks when the mix is opened and after a scene. Once more here, in case that got lost.
	onMount(() => live.probe())
	const m = $derived(live.master)
	const bands = $derived(Object.values(m.eq))
	const max = $derived(live.cfg.max_master)
	const top = $derived(position(max))
	const known = $derived(m.gain !== null)
	const signal = $derived(live.auxKey ? live.meter([live.auxKey]) : null)
	const step = (by: number) => {
		const now = m.gain ?? MINUS_INF
		// From silence + starts at -60 dB, that saves many taps.
		const to = Math.min(max, now <= FLOOR ? (by > 0 ? -60 : FLOOR) : now + by)
		live.setMaster({ gain: to <= FLOOR ? MINUS_INF : Math.round(to * 10) / 10 })
	}
</script>

<div class="page">
	<section class="stack">
		<div class="row">
			<h2 class="grow">{t('out_level')}</h2>
			<strong class={['big', { gone: m.mute }]}>{known ? (m.mute ? t('out_muted') : `${dB(m.gain!)} dB`) : ''}</strong>
		</div>
		{#if known}
			<div class="row">
				<button class="step" disabled={!live.canEdit} aria-label={t('less_of', { name: t('out_level') })} onclick={() => step(-live.cfg.step)}>−</button>
				<!-- The desk itself can be above the limit. -->
				<Slide value={Math.min(1, position(m.gain!) / top)} label={t('out_level')} text="{dB(m.gain!)} dB" step={0.01} onmove={(v) => live.setMaster({ gain: levelAt(v * top) })} onreset={() => live.setMaster({ gain: Math.min(0, max) })} />
				<button class="step" disabled={!live.canEdit || m.gain! >= max} aria-label={t('more_of', { name: t('out_level') })} onclick={() => step(live.cfg.step)}>+</button>
			</div>
			{#if signal !== null}<div class="signal"><Meter db={signal} flat /></div>{/if}
			<button class="icon mute big-mute" aria-pressed={m.mute ?? false} disabled={!live.canEdit} onclick={() => live.setMaster({ mute: !m.mute })}>
				<Icon name={m.mute ? 'muted' : 'sound'} />{t(m.mute ? 'out_unmute' : 'out_mute')}
			</button>
		{:else}
			<p class="soft">{t('out_unknown')}</p>
		{/if}
	</section>

	<section class="stack">
		<h2>{t('eq')}</h2>
		{#if bands.length}
			<Eq />
			<button class="icon" disabled={!live.canEdit || bands.every((b) => b.gain === 0)} onclick={() => Object.keys(m.eq).forEach((n) => live.setEq(n, { gain: 0 }))}><Icon name="reset" />{t('flat')}</button>
		{:else}
			<p class="soft">{t('eq_none')}</p>
		{/if}
	</section>
</div>

<style>
	section + section {
		margin-top: 32px;
	}
	.big {
		font-size: 24px;
	}
	.signal {
		height: 10px;
	}
	.gone {
		color: var(--off);
	}
	.big-mute {
		min-height: 56px;
		font-size: 19px;
	}
	.step {
		width: 64px;
		flex: none;
		padding: 0;
		font-size: 26px;
	}
</style>

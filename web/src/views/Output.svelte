<script lang="ts">
	import { untrack } from 'svelte'
	import Eq from '../lib/Eq.svelte'
	import Icon from '../lib/Icon.svelte'
	import { dB, levelAt, position } from '../lib/fader.ts'
	import Meter from '../lib/Meter.svelte'
	import { t } from '../lib/i18n.svelte.ts'
	import { live } from '../lib/live.svelte.ts'
	import Slide from '../lib/Slide.svelte'

	// Again after a scene: the desk only tells the EQ when somebody asks for this aux.
	$effect(() => {
		void live.turn
		untrack(() => live.probe())
	})
	const m = $derived(live.master)
	const bands = $derived(Object.values(m.eq))
	const top = $derived(position(live.cfg.max_level))
	const known = $derived(m.gain !== null)
	const signal = $derived(live.auxKey ? live.meter([live.auxKey]) : null)
	const step = (by: number) => live.setMaster({ gain: Math.round(Math.max(-144, Math.min(live.cfg.max_level, Math.max(-60, m.gain ?? -60) + by)) * 10) / 10 })
</script>

<div class="page">
	<section class="stack">
		<div class="row">
			<div class="grow">
				<h2>{t('out_level')}</h2>
				<p class="soft">{t('out_level_hint')}</p>
			</div>
			<strong class={['big', { gone: m.mute }]}>{known ? (m.mute ? t('out_muted') : `${dB(m.gain!)} dB`) : ''}</strong>
		</div>
		{#if known}
			<div class="row">
				<button class="step" disabled={!live.canEdit} aria-label={t('less_of', { name: t('out_level') })} onclick={() => step(-live.cfg.step)}>−</button>
				<Slide value={position(m.gain!) / top} label={t('out_level')} text="{dB(m.gain!)} dB" step={0.01} onmove={(v) => live.setMaster({ gain: levelAt(v * top) })} />
				<button class="step" disabled={!live.canEdit} aria-label={t('more_of', { name: t('out_level') })} onclick={() => step(live.cfg.step)}>+</button>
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
		<div>
			<h2>{t('eq')}</h2>
			<p class="soft">{t('eq_hint')}</p>
		</div>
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

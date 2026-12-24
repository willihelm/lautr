<script lang="ts">
	import { dB, fromAngle, toAngle } from './fader.ts'
	import { hold } from './hold.ts'
	import { t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import Sheet from './Sheet.svelte'
	import type { Key } from './types.ts'

	let { src, onclose }: { src: Key; onclose: () => void } = $props()
	const s = $derived(live.sends[src])
	const nx = $derived(live.aux?.kind === 'nx')
	const mono = $derived(live.aux?.kind === 'mono')
	const angle = $derived(s ? toAngle(s.pan, nx, live.cfg.positive_is_left) : 0)
	const limit = $derived(nx ? 180 : 90)
	const slotMine = $derived(live.cfg.slots.some((x) => x.aux === live.auxKey))
	const isMine = $derived(live.layout.mine === src)

	const place = $derived.by(() => {
		const a = Math.round(nx ? angle : angle / 2)
		const side = a < 0 ? t('left') : t('right')
		if (!nx) return a === 0 ? t('center') : `${Math.abs(a)} ${side}`
		if (a === 0) return t('front')
		if (Math.abs(a) === 180) return t('behind')
		return `${Math.abs(a)}° ${side}`
	})
	const setAngle = (deg: number) => live.set({ [src]: { pan: fromAngle(deg, nx, live.cfg.positive_is_left) } })
	const ref = () => ({ key: src, name: live.name(src) })
</script>

{#if s}
	<Sheet title={live.name(src)} color={live.color(src)} {onclose}>
		<div class="row">
			<button class="step" disabled={!live.canEdit} aria-label={t('less_of', { name: live.name(src) })} {@attach hold(() => live.minus([src]))}>−</button>
			<strong class="grow level">{s.on ? `${dB(s.level)} dB` : t('off')}</strong>
			<button class="step" disabled={!live.canEdit} aria-label={t('more_of', { name: live.name(src) })} {@attach hold(() => live.plus([src]))}>+</button>
		</div>
		{#if !mono}<label>
			<span class="row"><span class="grow">{t('position')}</span><strong>{place}</strong></span>
			<input type="range" min={-limit} max={limit} step="1" value={angle} disabled={!live.canEdit} oninput={(e) => setAngle(e.currentTarget.valueAsNumber)} />
		</label>{/if}
		{#if live.tracks[src]?.stereo && !mono}
			<label>
				<span class="row"><span class="grow">{t('width')}</span><strong>{Math.round(s.width * 100)} %</strong></span>
				<input type="range" min="0" max="1" step="0.05" value={s.width} disabled={!live.canEdit} oninput={(e) => live.set({ [src]: { width: e.currentTarget.valueAsNumber } })} />
			</label>
		{/if}
		<div class="actions">
			{#if !mono}<button disabled={!live.canEdit} onclick={() => setAngle(0)}>{t(nx ? 'front' : 'center')}</button>{/if}
			<button disabled={!live.canEdit} onclick={() => live.set({ [src]: { on: !s.on } })}>{t(s.on ? 'mute' : 'unmute', { name: live.name(src) })}</button>
			{#if !live.guest}
				{#if isMine}
					<button disabled={slotMine} onclick={() => live.setPrefs({ mine: null })}>{t('is_mine')}</button>
				{:else}
					{#if !slotMine}<button onclick={() => (live.setPrefs({ mine: ref() }), onclose())}>{t('set_mine')}</button>{/if}
					<button onclick={() => (live.setPrefs({ hidden: [...(live.prefs.hidden ?? []), ref()] }), onclose())}>{t('hide_channel')}</button>
				{/if}
			{/if}
		</div>
	</Sheet>
{/if}

<style>
	.level {
		text-align: center;
		font-size: 26px;
	}
	.step {
		width: 72px;
		font-size: 28px;
		padding: 0;
	}
	.actions {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
		gap: 8px;
	}
</style>

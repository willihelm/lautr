<script lang="ts">
	import { fromAngle, toAngle } from './fader.ts'
	import { t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import type { Key } from './types.ts'

	/** Sliders for the place of a channel and, if it is stereo, its width. */
	let { src }: { src: Key } = $props()
	const s = $derived(live.sends[src])
	const nx = $derived(live.aux?.kind === 'nx')
	const angle = $derived(toAngle(s.pan, nx, live.cfg.positive_is_left))
	const limit = $derived(nx ? 180 : 90)

	const place = $derived.by(() => {
		const a = Math.round(nx ? angle : angle / 2)
		const side = a < 0 ? t('left') : t('right')
		if (!nx) return a === 0 ? t('center') : `${Math.abs(a)} ${side}`
		if (a === 0) return t('front')
		if (Math.abs(a) === 180) return t('behind')
		return `${Math.abs(a)}° ${side}`
	})
</script>

<label>
	<span class="row"><span class="grow">{t('position')}</span><strong>{place}</strong></span>
	<input type="range" min={-limit} max={limit} step="1" value={angle} disabled={!live.canEdit} oninput={(e) => live.set({ [src]: { pan: fromAngle(e.currentTarget.valueAsNumber, nx, live.cfg.positive_is_left) } })} />
</label>
{#if live.tracks[src]?.stereo}
	<label>
		<span class="row"><span class="grow">{t('width')}</span><strong>{Math.round(s.width * 100)} %</strong></span>
		<input type="range" min="0" max="1" step="0.05" value={s.width} disabled={!live.canEdit} oninput={(e) => live.set({ [src]: { width: e.currentTarget.valueAsNumber } })} />
	</label>
{/if}

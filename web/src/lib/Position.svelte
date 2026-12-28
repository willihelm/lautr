<script lang="ts">
	import { t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import { anglesOf, middle, placeText, turn, type Angles } from './pan.ts'
	import type { Key } from './types.ts'

	/** Sliders for the place of a channel or a whole group and, for one stereo channel, its width. */
	let { srcs }: { srcs: Key[] } = $props()
	const src = $derived(srcs[0])
	const s = $derived(live.sends[src])
	const nx = $derived(live.aux?.kind === 'nx')
	const angle = $derived(middle(srcs, anglesOf(srcs)))
	const limit = $derived(nx ? 180 : 90)

	/** A group keeps the distances it had when the slider was touched. */
	let start: Angles | null = null
	const grip = () => (start = anglesOf(srcs))
	function slide(to: number) {
		const from = start ?? grip()
		turn(from, to - middle(srcs, from))
	}
</script>

<label>
	<span class="row"><span class="grow">{t('position')}</span><strong>{placeText(angle)}</strong></span>
	<input type="range" min={-limit} max={limit} step="1" value={angle} disabled={!live.canEdit} onpointerdown={grip} onkeydown={grip} oninput={(e) => slide(e.currentTarget.valueAsNumber)} />
</label>
<!-- Below zero LV1 swaps left and right. -->
{#if srcs.length === 1 && live.tracks[src]?.stereo}
	<label>
		<span class="row"><span class="grow">{t('width')}</span><strong>{s.width < 0 ? `${t('swapped')}, ` : ''}{Math.round(Math.abs(s.width) * 100)} %</strong></span>
		<input type="range" min="-1" max="1" step="0.05" value={s.width} disabled={!live.canEdit} oninput={(e) => live.set({ [src]: { width: e.currentTarget.valueAsNumber } })} />
	</label>
{/if}

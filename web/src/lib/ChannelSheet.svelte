<script lang="ts">
	import { dB } from './fader.ts'
	import { resolve } from './groups.ts'
	import { hold } from './hold.ts'
	import { t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import Position from './Position.svelte'
	import Sheet from './Sheet.svelte'
	import type { Key } from './types.ts'

	let { src, onclose }: { src: Key; onclose: () => void } = $props()
	const s = $derived(live.sends[src])
	const nx = $derived(live.aux?.kind === 'nx')
	const mono = $derived(live.aux?.kind === 'mono')
	const slotMine = $derived(live.cfg.slots.some((x) => x.aux === live.auxKey))
	const isMine = $derived(live.layout.mine === src)

	const favorite = $derived(live.layout.favorites.includes(src))
	function like() {
		const rest = (live.prefs.favorites ?? []).filter((r) => resolve(r, live.tracks) !== src)
		live.setPrefs({ favorites: favorite ? rest : [...rest, ref()] })
	}
	const ref = () => ({ key: src, name: live.name(src) })
</script>

{#if s}
	<Sheet title={live.name(src)} color={live.color(src)} {onclose}>
		<div class="row">
			<button class="step" disabled={!live.canEdit} aria-label={t('less_of', { name: live.name(src) })} {@attach hold(() => live.minus([src]))}>−</button>
			<strong class="grow level">{s.on ? `${dB(s.level)} dB` : t('off')}</strong>
			<button class="step" disabled={!live.canEdit} aria-label={t('more_of', { name: live.name(src) })} {@attach hold(() => live.plus([src]))}>+</button>
		</div>
		{#if !mono}<Position srcs={[src]} />{/if}
		<div class="actions">
			{#if !mono}<button disabled={!live.canEdit} onclick={() => live.set({ [src]: { pan: 0 } })}>{t(nx ? 'to_front' : 'to_center')}</button>{/if}
			<button disabled={!live.canEdit} onclick={() => live.set({ [src]: { on: !s.on } })}>{t(s.on ? 'mute' : 'unmute', { name: live.name(src) })}</button>
			{#if !live.guest}
				{#if isMine}
					<button disabled={slotMine} onclick={() => live.setPrefs({ mine: null })}>{t('is_mine')}</button>
				{:else}
					<button onclick={like}>{t(favorite ? 'unlike' : 'like')}</button>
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

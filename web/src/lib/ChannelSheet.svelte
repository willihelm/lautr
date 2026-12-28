<script lang="ts">
	import { dB } from './fader.ts'
	import { isBus, resolve } from './groups.ts'
	import { hold } from './hold.ts'
	import Icon from './Icon.svelte'
	import { t } from './i18n.svelte.ts'
	import { listen } from './listen.ts'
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
		{#if isBus(src)}<p class="soft">{t('sum_hint')}</p>{/if}
		<div class="row">
			<button class="step" disabled={!live.canEdit} aria-label={t('less_of', { name: live.name(src) })} {@attach hold(() => live.minus([src]))}>−</button>
			<strong class="grow level">{s.on ? `${dB(s.level)} dB` : t('muted_value')}</strong>
			<button class="step" disabled={!live.canEdit} aria-label={t('more_of', { name: live.name(src) })} {@attach hold((held) => live.plus([src], held))}>+</button>
		</div>
		{#if !mono}<Position srcs={[src]} />{/if}
		<div class="actions">
			<button class="icon mute" aria-pressed={!s.on} disabled={!live.canEdit} onclick={() => live.set({ [src]: { on: !s.on } })}><Icon name={s.on ? 'sound' : 'muted'} />{t(s.on ? 'mute_short' : 'muted_short')}</button>
			{#if !mono}<button class="icon" disabled={!live.canEdit} onclick={() => live.set({ [src]: { pan: 0 } })}><Icon name={nx ? 'front' : 'center'} />{t(nx ? 'to_front' : 'to_center')}</button>{/if}
			<button class="icon" disabled={!live.canEdit} {@attach listen(() => [src], () => live.name(src))}><Icon name="headphones" />{t('listen_only')}</button>
			{#if !live.guest}
				{#if !isMine}<button class="icon toggle" aria-pressed={favorite} onclick={like}><Icon name="star" filled={favorite} />{t('like')}</button>{/if}
				{#if isMine || !slotMine}
					<button class="icon toggle" aria-pressed={isMine} disabled={isMine && slotMine} onclick={() => (isMine ? live.setPrefs({ mine: null }) : (live.setPrefs({ mine: ref() }), onclose()))}><Icon name="person" />{t('set_mine')}</button>
				{/if}
				{#if !isMine}<button class="icon" onclick={() => (live.setPrefs({ hidden: [...(live.prefs.hidden ?? []), ref()] }), onclose())}><Icon name="hide" />{t('hide_channel')}</button>{/if}
			{/if}
		</div>
		{#if !live.guest && !isMine}<p class="soft">{t('channel_hint')}</p>{/if}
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
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 8px;
	}
	/* Symbols in one column, the texts start at the same line. */
	.actions button {
		justify-content: flex-start;
		gap: 12px;
		padding: 0 14px;
		text-align: left;
	}
</style>

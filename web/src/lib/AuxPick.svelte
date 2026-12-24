<script lang="ts">
	import { t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import Sheet from './Sheet.svelte'
	import type { Aux } from './types.ts'

	/** The in-ears to choose from, the last one on top. */
	let { onpick }: { onpick?: () => void } = $props()
	let taken = $state<Aux | null>(null)
	const last = $derived(live.aux?.name ?? live.device?.last_aux)
	const auxes = $derived(live.auxes.filter((a) => a.mix).sort((a, b) => Number(b.name === last) - Number(a.name === last)))
	const others = (a: Aux) => a.users.filter((u) => u !== live.device?.person?.name)

	function open(a: Aux) {
		taken = null
		if (a.key !== live.auxKey) live.open(a)
		onpick?.()
	}
</script>

{#each auxes as a (a.key)}
	<button class={['aux row', { last: a.name === last }]} aria-current={a.key === live.auxKey || undefined} onclick={() => (a.key !== live.auxKey && others(a).length ? (taken = a) : open(a))}>
		<span class="swatch" style:background={live.color(a.key)}></span>
		<span class="grow">{a.name}</span>
		{#if others(a).length}<span class="note">{t('used_by', { name: others(a).join(', ') })}</span>{:else if a.name === last && !live.aux}<span class="note">{t('last_time')}</span>{/if}
	</button>
{/each}
{#if taken}
	{const a = $derived(taken)}
	<Sheet title={a.name} onclose={() => (taken = null)}>
		<p>{t('take_aux', { aux: a.name, name: others(a).join(', ') })}</p>
		<button class="main" onclick={() => open(a)}>{t('open_anyway')}</button>
		<button class="plain" onclick={() => (taken = null)}>{t('cancel')}</button>
	</Sheet>
{/if}

<style>
	.aux {
		min-height: 60px;
		text-align: left;
		font-size: 19px;
		padding: 0 14px;
	}
	.aux.last {
		box-shadow: inset 0 0 0 2px var(--ink);
	}
	.note {
		font-size: 15px;
		color: var(--soft);
	}
</style>

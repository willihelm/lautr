<script lang="ts">
	import { onMount } from 'svelte'
	import { date, t } from './i18n.svelte.ts'
	import { api, live } from './live.svelte.ts'
	import Sheet from './Sheet.svelte'
	import type { Aux, Copy, Preset } from './types.ts'

	/** Every other in-ear as it is on the desk right now, saved or not, and what the others have stored. */
	let { onpick, onclose }: { onpick: (c: Copy) => void; onclose: () => void } = $props()
	let presets = $state.raw<Preset[] | null>(null)
	onMount(async () => {
		presets = (await live.try(() => api<Preset[]>('GET', 'presets/others'))) ?? []
	})

	const users = (a: Aux) => a.users.filter((u) => u !== live.device?.person?.name)
	const auxes = $derived(live.auxes.filter((a) => a.mix && a.key !== live.auxKey))
	const people = $derived.by(() => {
		const here = new Set(auxes.flatMap(users))
		const all = new Map<string, Preset[]>()
		for (const p of presets ?? []) {
			// Whoever is here has something newer than their last state.
			if (!p.person || (p.kind === 'auto' && here.has(p.person))) continue
			all.set(p.person, [...(all.get(p.person) ?? []), p])
		}
		return [...all].sort((a, b) => a[0].localeCompare(b[0]))
	})
	const label = (p: Preset) => (p.kind === 'auto' ? t('last_state') : p.name)
</script>

<Sheet title={t('copy_title')} {onclose}>
	<p class="soft">{t('copy_hint')}</p>
	{#if auxes.length}
		<h3>{t('right_now')}</h3>
		{#each auxes as a (a.key)}
			<button class="row" onclick={() => onpick({ title: a.name, from: { live: a.key } })}>
				<span class="swatch" style:background={live.color(a.key)}></span>
				<span class="grow clip">{a.name}</span>
				{#if users(a).length}<span class="soft clip">{t('used_by', { name: users(a).join(', ') })}</span>{/if}
			</button>
		{/each}
	{/if}
	{#each people as [name, list] (name)}
		<h3>{t('saved_by', { name })}</h3>
		{#each list as p (p.id)}
			<button class="row" onclick={() => onpick({ title: `${name}: ${label(p)}`, from: { copy: p.id } })}>
				<span class="grow clip">{label(p)}</span>
				<span class="soft clip">{t('from_aux', { aux: p.aux, date: date(p.updated) })}</span>
			</button>
		{/each}
	{/each}
	{#if !presets}<p>…</p>{:else if !auxes.length && !people.length}<p>{t('copy_none')}</p>{/if}
</Sheet>

<style>
	h3 {
		font-size: 17px;
		margin: 6px 0 -4px;
	}
	button {
		text-align: left;
	}
	button .soft {
		font-size: 15px;
	}
</style>

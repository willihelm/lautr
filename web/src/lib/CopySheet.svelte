<script lang="ts">
	import { onMount } from 'svelte'
	import { date, t } from './i18n.svelte.ts'
	import { api, live } from './live.svelte.ts'
	import Sheet from './Sheet.svelte'
	import type { Copy, Preset } from './types.ts'

	/** The mixes of the others: what they hear right now, and what they have stored. */
	let { onpick, onclose }: { onpick: (c: Copy) => void; onclose: () => void } = $props()
	let presets = $state.raw<Preset[] | null>(null)
	onMount(async () => {
		presets = (await live.try(() => api<Preset[]>('GET', 'presets/others'))) ?? []
	})

	interface Entry extends Copy {
		label: string
		hint: string
	}
	const people = $derived.by(() => {
		const me = live.device?.person?.name
		const all = new Map<string, Entry[]>()
		const add = (name: string, e: Omit<Entry, 'title'>) => all.set(name, [...(all.get(name) ?? []), { ...e, title: `${name}: ${e.label}` }])
		for (const a of live.auxes) if (a.mix && a.key !== live.auxKey) for (const u of a.users) if (u !== me) add(u, { label: t('right_now'), hint: a.name, from: { live: a.key } })
		for (const p of presets ?? []) {
			// Whoever is here has something newer than their last state.
			if (!p.person || (p.kind === 'auto' && all.get(p.person)?.some((e) => 'live' in e.from))) continue
			add(p.person, { label: p.kind === 'auto' ? t('last_state') : p.name, hint: t('from_aux', { aux: p.aux, date: date(p.updated) }), from: { copy: p.id } })
		}
		return [...all].sort((a, b) => a[0].localeCompare(b[0]))
	})
</script>

<Sheet title={t('copy_title')} {onclose}>
	<p class="soft">{t('copy_hint')}</p>
	{#each people as [name, list] (name)}
		<h3>{name}</h3>
		{#each list as e (JSON.stringify(e.from))}
			<button class="row" onclick={() => onpick(e)}><span class="grow clip">{e.label}</span><span class="soft clip">{e.hint}</span></button>
		{/each}
	{:else}
		<p>{presets ? t('copy_none') : '…'}</p>
	{/each}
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

<script lang="ts">
	import { t } from '../lib/i18n.svelte.ts'
	import { live } from '../lib/live.svelte.ts'
	import Sheet from '../lib/Sheet.svelte'
	import type { Aux } from '../lib/types.ts'

	let name = $state('')
	let fresh = $state(false)
	let busy = $state(false)
	let taken = $state<Aux | null>(null)
	const person = $derived(live.device?.person)
	const auxes = $derived.by(() => {
		const last = live.device?.last_aux
		return live.auxes.filter((a) => a.mix).sort((a, b) => Number(b.name === last) - Number(a.name === last))
	})

	async function choose(p: { id?: number; name?: string } | null) {
		busy = true
		await live.try(() => live.setPerson(p))
		busy = false
		fresh = false
		name = ''
	}
	const others = (a: Aux) => a.users.filter((u) => u !== person?.name)
	const pick = (a: Aux) => (others(a).length ? (taken = a) : live.open(a))
</script>

<div class="page">
	{#if !person}
		<div class="stack">
			<h1>{t('who')}</h1>
			<p class="soft">{t('who_hint')}</p>
			{#if fresh || !live.people.length}
				<form class="stack" onsubmit={(e) => (e.preventDefault(), choose({ name }))}>
					<!-- svelte-ignore a11y_autofocus -->
					<input bind:value={name} placeholder={t('your_name')} aria-label={t('your_name')} maxlength="40" autocomplete="given-name" autofocus />
					<button class="main" disabled={busy || !name.trim()}>{t('go')}</button>
					{#if live.people.length}<button type="button" class="plain" onclick={() => (fresh = false)}>{t('back')}</button>{/if}
				</form>
			{:else}
				<div class="grid">
					{#each live.people as p (p.id)}<button disabled={busy} onclick={() => choose({ id: p.id })}>{p.name}</button>{/each}
				</div>
				<button class="main" onclick={() => (fresh = true)}>{t('new_person')}</button>
			{/if}
		</div>
	{:else}
		<div class="stack">
			<div>
				<h1>{t('hello', { name: person.name })}</h1>
				<p class="soft">{t('which_aux')}</p>
			</div>
			{#if !live.desk.connected && !auxes.length}
				<h2>{t('no_desk')}</h2>
				<p class="soft">{t('no_desk_hint')}</p>
			{:else if !auxes.length}
				<p>{t('no_aux')}</p>
			{/if}
			{#each auxes as a (a.key)}
				<button class={['aux row', { last: a.name === live.device?.last_aux }]} onclick={() => pick(a)}>
					<span class="swatch" style:background={live.color(a.key)}></span>
					<span class="grow">{a.name}</span>
					{#if others(a).length}<span class="note">{t('used_by', { name: others(a).join(', ') })}</span>{:else if a.name === live.device?.last_aux}<span class="note">{t('last_time')}</span>{/if}
				</button>
			{/each}
			<button class="plain" disabled={busy} onclick={() => choose(null)}>{t('not_you', { name: person.name })}</button>
		</div>
	{/if}
	<p class="foot"><button class="plain" onclick={() => (location.hash = '#/admin')}>{t('admin')}</button></p>
</div>
{#if taken}
	{const a = $derived(taken)}
	<Sheet title={a.name} onclose={() => (taken = null)}>
		<p>{t('take_aux', { aux: a.name, name: others(a).join(', ') })}</p>
		<button class="main" onclick={() => (live.open(a), (taken = null))}>{t('a_open')}</button>
		<button class="plain" onclick={() => (taken = null)}>{t('cancel')}</button>
	</Sheet>
{/if}

<style>
	.page {
		padding-top: max(36px, env(safe-area-inset-top));
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
		gap: 8px;
	}
	.grid button {
		min-height: 60px;
	}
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
	.foot {
		text-align: center;
		margin-top: 24px;
	}
</style>

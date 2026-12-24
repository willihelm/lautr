<script lang="ts">
	import CopySheet from '../lib/CopySheet.svelte'
	import { date, t } from '../lib/i18n.svelte.ts'
	import { api, live } from '../lib/live.svelte.ts'
	import Preview from '../lib/Preview.svelte'
	import Sheet from '../lib/Sheet.svelte'
	import type { Copy, Preset } from '../lib/types.ts'

	let name = $state('')
	let note = $state('')
	let busy = $state(false)
	let loading = $state<Preset | null>(null)
	let choosing = $state(false)
	let copy = $state.raw<Copy | null>(null)
	let edit = $state<Preset | null>(null)
	let ask = $state<'update' | 'delete' | null>(null)
	let newName = $state('')
	let newNote = $state('')

	async function save(e: Event) {
		e.preventDefault()
		busy = true
		const ok = await live.try(() => api('POST', 'presets', { aux: live.auxKey, name, note }))
		busy = false
		if (!ok) return
		name = note = ''
		live.say(t('saved'))
		await live.try(() => live.loadPresets())
	}
	async function run(f: () => Promise<unknown>) {
		busy = true
		const ok = await live.try(f)
		busy = false
		if (!ok) return
		edit = ask = null
		live.say(t('saved'))
		await live.try(() => live.loadPresets())
	}
	function manage(p: Preset) {
		edit = p
		ask = null
		newName = p.name
		newNote = p.note
	}
</script>

<div class="page">
	<form class="stack" onsubmit={save}>
		<h2>{t('save_title')}</h2>
		<input bind:value={name} placeholder={t('save_name')} aria-label={t('save_name')} maxlength="40" required />
		<input bind:value={note} placeholder={t('save_note')} aria-label={t('save_note')} maxlength="200" />
		<button class="main" disabled={busy || !name.trim() || !live.desk.connected}>{t('save')}</button>
	</form>

	<section class="stack">
		<h2>{t('my_mixes')}</h2>
		{#if live.cfg.recall_locked && !live.me.admin}<p class="soft">{t('recall_locked')}</p>{/if}
		{#each live.presets as p (p.id)}
			<div class="row item">
				<button class="plain grow info" disabled={p.kind === 'auto'} onclick={() => manage(p)}>
					<strong class="clip">{p.kind === 'auto' ? t('last_state') : p.name}</strong>
					<span class="soft clip">{p.kind === 'auto' ? `${t('last_state_hint')}, ` : p.note ? `${p.note}, ` : ''}{t('from_aux', { aux: p.aux, date: date(p.updated) })}</span>
				</button>
				<button disabled={!live.canRecall} onclick={() => (loading = p)}>{t('load')}</button>
			</div>
		{:else}
			<p class="soft">{t('no_mixes')}</p>
		{/each}
		<button disabled={!live.canRecall} onclick={() => (choosing = true)}>{t('copy_title')}</button>
		{#if live.undoable && live.undoable === live.auxKey}<button disabled={!live.canRecall} onclick={() => live.undo(live.auxKey!)}>{t('undo_load')}</button>{/if}
	</section>
</div>

{#if choosing}<CopySheet onpick={(c) => ((copy = c), (choosing = false))} onclose={() => (choosing = false)} />{/if}
{#if copy && live.aux}<Preview {copy} aux={live.aux} onclose={() => (copy = null)} />{/if}
{#if loading && live.aux}<Preview preset={loading} aux={live.aux} onclose={() => (loading = null)} />{/if}
{#if edit}
	{const p = $derived(edit)}
	<Sheet title={p.name} onclose={() => (edit = null)}>
		{#if ask}
			<p>{t(ask === 'update' ? 'update_ask' : 'delete_ask', { name: p.name })}</p>
			{#if ask === 'update'}
				<button class="main" disabled={busy} onclick={() => run(() => api('POST', 'presets', { aux: live.auxKey, id: p.id }))}>{t('update')}</button>
			{:else}
				<button class="danger" disabled={busy} onclick={() => run(() => api('DELETE', `presets/${p.id}`))}>{t('delete')}</button>
			{/if}
			<button class="plain" onclick={() => (ask = null)}>{t('cancel')}</button>
		{:else}
			<input bind:value={newName} aria-label={t('save_name')} maxlength="40" />
			<input bind:value={newNote} placeholder={t('save_note')} aria-label={t('save_note')} maxlength="200" />
			<button disabled={busy || !newName.trim() || (newName === p.name && newNote === p.note)} onclick={() => run(() => api('PUT', `presets/${p.id}`, { name: newName, note: newNote }))}>{t('rename')}</button>
			<button disabled={!live.desk.connected} onclick={() => (ask = 'update')}>{t('update')}</button>
			<button class="danger" onclick={() => (ask = 'delete')}>{t('delete')}</button>
		{/if}
	</Sheet>
{/if}

<style>
	section {
		margin-top: 32px;
	}
	.item {
		background: var(--panel);
		border-radius: 10px;
		padding: 8px;
	}
	.info {
		display: grid;
		justify-items: start;
		text-align: left;
		color: inherit;
	}
	.info:disabled {
		opacity: 1;
	}
	.info .clip {
		max-width: 100%;
	}
	.info .soft {
		font-size: 15px;
	}
</style>

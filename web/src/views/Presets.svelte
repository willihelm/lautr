<script lang="ts">
	import CopySheet from '../lib/CopySheet.svelte'
	import Icon from '../lib/Icon.svelte'
	import { presetFrom, presetName, t, type TextKey } from '../lib/i18n.svelte.ts'
	import { api, live } from '../lib/live.svelte.ts'
	import Preview from '../lib/Preview.svelte'
	import Sheet from '../lib/Sheet.svelte'
	import type { Copy, Preset } from '../lib/types.ts'

	interface Props {
		/** The list of the other mixes is open. */
		choosing?: boolean
		onbuild: () => void
		onsteps: () => void
	}
	let { choosing = $bindable(false), onbuild, onsteps }: Props = $props()
	let name = $state('')
	let note = $state('')
	let busy = $state(false)
	let loading = $state<Preset | null>(null)
	let copy = $state.raw<Copy | null>(null)
	let edit = $state<Preset | null>(null)
	let ask = $state<'update' | 'delete' | null>(null)
	let resetting = $state(false)
	let newName = $state('')
	let newNote = $state('')
	const named = $derived(live.presets.filter((p) => p.kind !== 'auto'))
	const days = $derived(live.presets.filter((p) => p.kind === 'auto'))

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
	async function run(f: () => Promise<unknown>, done: TextKey) {
		busy = true
		const ok = await live.try(f)
		busy = false
		if (!ok) return
		edit = ask = null
		live.say(t(done))
		await live.try(() => live.loadPresets())
	}
	function manage(p: Preset) {
		edit = p
		ask = null
		newName = p.name
		newNote = p.note
	}
</script>

{#snippet item(p: Preset)}
	<div class="row item">
		<button class="plain grow info" onclick={() => manage(p)}>
			<strong class="clip">{presetName(p)}</strong>
			<span class="soft clip">{presetFrom(p)}</span>
			{#if p.note}<span class="soft clip">{p.note}</span>{/if}
		</button>
		<button class="plain edit" aria-label={t('manage', { name: presetName(p) })} onclick={() => manage(p)}><Icon name="edit" size={22} /></button>
		<button class="main" disabled={!live.canRecall} onclick={() => (loading = p)}>{t('load')}</button>
	</div>
{/snippet}

<div class="page">
	<form class="stack" onsubmit={save}>
		<div>
			<h2>{t('save_title')}</h2>
			<p class="soft">{t('save_hint')}</p>
		</div>
		<input bind:value={name} placeholder={t('save_name')} aria-label={t('save_name')} maxlength="40" required />
		<input bind:value={note} placeholder={t('save_note')} aria-label={t('save_note')} maxlength="200" />
		<button class="main icon" disabled={busy || !name.trim() || !live.desk.connected}><Icon name="plus" />{t('save')}</button>
	</form>

	<section class="stack">
		<h2>{t('my_mixes')}</h2>
		{#if live.cfg.recall_locked && !live.me.admin}<p class="soft">{t('recall_locked')}</p>{/if}
		{#each named as p (p.id)}{@render item(p)}{:else}<p class="soft">{t('no_mixes')}</p>{/each}
		{#if live.undoable && live.undoable === live.auxKey}<button class="icon" disabled={!live.canRecall} onclick={() => live.undo(live.auxKey!)}><Icon name="undo" />{t('undo_load')}</button>{/if}
	</section>
	{#if days.length}
		<section class="stack">
			<div>
				<h2>{t('auto_title')}</h2>
				<p class="soft">{t('auto_hint')}</p>
			</div>
			{#each days as p (p.id)}{@render item(p)}{/each}
		</section>
	{/if}
	<section class="stack">
		<div>
			<h2>{t('steps_title')}</h2>
			<p class="soft">{t('steps_teaser')}</p>
		</div>
		<button class="icon" onclick={onsteps}><Icon name="history" />{t('steps_open')}</button>
	</section>
	<section class="stack">
		<div>
			<h2>{t('build_heading')}</h2>
			<p class="soft">{t('start_build_hint')}</p>
		</div>
		<button class="icon" disabled={!live.canEdit} onclick={onbuild}><Icon name="build" />{t('start_build')}</button>
	</section>
	<section class="stack">
		<div>
			<h2>{t('reset_heading')}</h2>
			<p class="soft">{t('reset_teaser')}</p>
		</div>
		<button class="icon" disabled={!live.canEdit} onclick={() => (resetting = true)}><Icon name="reset" />{t('reset_button')}</button>
	</section>
	<section class="stack">
		<div>
			<h2>{t('copy_heading')}</h2>
			<p class="soft">{t('copy_teaser')}</p>
		</div>
		<button class="icon" disabled={!live.canRecall} onclick={() => (choosing = true)}><Icon name="copy" />{t('copy_button')}</button>
	</section>
</div>

{#if choosing}<CopySheet onpick={(c) => ((copy = c), (choosing = false))} onclose={() => (choosing = false)} />{/if}
{#if copy && live.aux}<Preview {copy} aux={live.aux} onclose={() => (copy = null)} />{/if}
{#if loading && live.aux}<Preview preset={loading} aux={live.aux} onclose={() => (loading = null)} />{/if}
{#if resetting}
	<Sheet title={t('reset_ask')} onclose={() => (resetting = false)}>
		<p>{t(live.aux?.kind === 'mono' ? 'reset_text_mono' : 'reset_text')}</p>
		<p class="soft">{t('reset_safe')}</p>
		<button class="danger" disabled={!live.canEdit} onclick={() => ((resetting = false), live.reset())}>{t('reset_button')}</button>
		<button class="plain" onclick={() => (resetting = false)}>{t('cancel')}</button>
	</Sheet>
{/if}
{#if edit}
	{const p = $derived(edit)}
	<Sheet title={presetName(p)} onclose={() => (edit = null)}>
		{#if ask}
			<p>{t(ask === 'update' ? 'update_ask' : 'delete_ask', { name: presetName(p) })}</p>
			{#if ask === 'update'}
				<button class="main" disabled={busy} onclick={() => run(() => api('POST', 'presets', { aux: live.auxKey, id: p.id }), 'overwritten')}>{t('update')}</button>
			{:else}
				<button class="danger" disabled={busy} onclick={() => run(() => api('DELETE', `presets/${p.id}`), 'deleted')}>{t('delete')}</button>
			{/if}
			<button class="plain" onclick={() => (ask = null)}>{t('cancel')}</button>
		{:else}
			<input bind:value={newName} placeholder={t('save_name')} aria-label={t('save_name')} maxlength="40" />
			<input bind:value={newNote} placeholder={t('save_note')} aria-label={t('save_note')} maxlength="200" />
			<button class="icon" disabled={busy || !newName.trim() || (newName === p.name && newNote === p.note)} onclick={() => run(() => api('PUT', `presets/${p.id}`, { name: newName, note: newNote }), p.kind === 'auto' ? 'saved' : 'renamed')}><Icon name="edit" />{t(p.kind === 'auto' ? 'auto_keep' : 'rename')}</button>
			{#if p.kind !== 'auto'}<button class="icon" disabled={!live.desk.connected} onclick={() => (ask = 'update')}><Icon name="reset" />{t('update')}</button>{/if}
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
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		justify-content: center;
		text-align: left;
		color: inherit;
	}
	.info .clip {
		max-width: 100%;
	}
	.info .soft {
		font-size: 15px;
	}
	.edit {
		padding: 0 8px;
	}
</style>

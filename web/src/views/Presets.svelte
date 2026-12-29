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
	}
	let { choosing = $bindable(false), onbuild }: Props = $props()
	/** So many of the days are shown at first. */
	const FEW = 3
	let allDays = $state(false)
	let saving = $state(false)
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
		saving = false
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
	<li>
		<button class="plain grow info" disabled={!live.canRecall} aria-label={t('load_this', { name: presetName(p) })} onclick={() => (loading = p)}>
			<strong class="clip">{presetName(p)}</strong>
			<span class="soft clip">{p.kind === 'auto' ? p.aux : presetFrom(p)}</span>
			{#if p.note}<span class="soft clip">{p.note}</span>{/if}
		</button>
		<button class="plain manage" aria-label={t('manage', { name: presetName(p) })} onclick={() => manage(p)}><Icon name="dots" /></button>
	</li>
{/snippet}

<div class="page">
	<button class="main icon save" disabled={!live.desk.connected} onclick={() => (saving = true)}><Icon name="plus" />{t('save_title')}</button>

	<section class="stack">
		<div>
			<h2>{t('my_mixes')}</h2>
			{#if live.cfg.recall_locked && !live.me.admin}<p>{t('recall_locked')}</p>
			{:else}<p class="soft">{t(named.length ? 'mixes_hint' : 'no_mixes')}</p>{/if}
		</div>
		{#if named.length}<ul>{#each named as p (p.id)}{@render item(p)}{/each}</ul>{/if}
		{#if live.undoable && live.undoable === live.auxKey}<button class="icon" disabled={!live.canRecall} onclick={() => live.undo(live.auxKey!)}><Icon name="undo" />{t('undo_load')}</button>{/if}
	</section>

	{#if days.length}
		<section class="stack">
			<div>
				<h2>{t('auto_title')}</h2>
				<p class="soft">{t('auto_hint')}</p>
			</div>
			<ul>{#each allDays ? days : days.slice(0, FEW) as p (p.id)}{@render item(p)}{/each}</ul>
			{#if days.length > FEW}<button class="plain" aria-expanded={allDays} onclick={() => (allDays = !allDays)}>{allDays ? t('auto_less') : t('auto_all', { n: days.length })}</button>{/if}
		</section>
	{/if}

	<section class="stack">
		<h2>{t('new_heading')}</h2>
		<ul>
			<li>
				<button class="plain grow way" disabled={!live.canEdit} onclick={onbuild}>
					<Icon name="build" /><span class="grow text"><strong>{t('start_build')}</strong><span class="soft">{t('start_build_hint')}</span></span><Icon name="next" size={18} />
				</button>
			</li>
			<li>
				<button class="plain grow way" disabled={!live.canRecall} onclick={() => (choosing = true)}>
					<Icon name="copy" /><span class="grow text"><strong>{t('copy_title')}</strong><span class="soft">{t('copy_teaser')}</span></span><Icon name="next" size={18} />
				</button>
			</li>
		</ul>
	</section>

	<section class="stack">
		<button class="plain danger icon" disabled={!live.canEdit} onclick={() => (resetting = true)}><Icon name="reset" />{t('reset_button')}</button>
	</section>
</div>

{#if saving}
	<Sheet title={t('save_title')} onclose={() => (saving = false)}>
		<form class="stack" onsubmit={save}>
			<p class="soft">{t('save_hint')}</p>
			<!-- svelte-ignore a11y_autofocus -->
			<input bind:value={name} placeholder={t('save_name')} aria-label={t('save_name')} maxlength="40" required autofocus />
			<input bind:value={note} placeholder={t('save_note')} aria-label={t('save_note')} maxlength="200" />
			<button class="main" disabled={busy || !name.trim() || !live.desk.connected}>{t('save')}</button>
		</form>
	</Sheet>
{/if}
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
	.save {
		width: 100%;
		min-height: 56px;
	}
	section {
		margin-top: 32px;
	}
	/* One panel with a line between the rows, not a card for each. */
	ul {
		list-style: none;
		padding: 0;
		background: var(--panel);
		border-radius: 12px;
		overflow: hidden;
	}
	li {
		display: flex;
	}
	li + li {
		border-top: 1px solid var(--raised);
	}
	li button {
		border-radius: 0;
	}
	li button:focus-visible {
		outline-offset: -2px;
	}
	li button:active:not(:disabled) {
		background: var(--raised);
	}
	.info,
	.text {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		justify-content: center;
		text-align: left;
	}
	li .info {
		min-height: 64px;
		padding: 10px 0 10px 16px;
	}
	.info .clip {
		max-width: 100%;
	}
	li strong {
		color: var(--ink);
	}
	li .soft {
		font-size: 15px;
	}
	.manage {
		flex: none;
		display: flex;
		align-items: center;
		justify-content: center;
		width: 56px;
		padding: 0;
	}
	li .way {
		display: flex;
		align-items: center;
		padding: 12px 16px;
	}
	/* No `gap`: Safari 12 does not know it here. */
	.text {
		margin: 0 14px;
	}
	.danger {
		color: var(--off);
	}
</style>

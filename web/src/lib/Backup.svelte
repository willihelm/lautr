<script lang="ts">
	import { dateTime, errorText, t } from './i18n.svelte.ts'
	import { api, live } from './live.svelte.ts'
	import Sheet from './Sheet.svelte'
	import type { BackupState } from './types.ts'

	/** Copies of all mixes in a folder on the server computer that Google Drive or the like uploads. */
	let { backup, onchange }: { backup: BackupState; onchange: () => Promise<unknown> } = $props()

	interface Copy {
		file: string
		at: number
	}
	let open = $state<'folder' | 'restore' | null>(null)
	let found = $state.raw<{ copies: Copy[]; folders: string[] } | null>(null)
	let folder = $state('')
	let chosen = $state<Copy | null>(null)
	let busy = $state(false)

	const close = () => {
		if (!busy) open = chosen = null
	}
	/** Asks only now: the Mac may want to know whether the server may look into these folders. */
	async function show(what: 'folder' | 'restore') {
		;[open, found, chosen, folder] = [what, null, null, backup.folder ?? '']
		found = (await live.try(() => api<{ copies: Copy[]; folders: string[] }>('GET', 'admin/backup'))) ?? { copies: [], folders: [] }
	}
	async function run(done: string, f: () => Promise<unknown>) {
		busy = true
		const ok = await live.try(f)
		await onchange()
		busy = false
		if (!ok) return
		close()
		live.say(done)
	}
	const use = (f: string) => run(t(f ? 'b_done' : 'b_is_off'), () => api('PUT', 'admin/backup', { folder: f }))
</script>

<section class="stack">
	<h2>{t('b_title')}</h2>
	<p class="soft">{t('b_hint')}</p>
	{#if backup.folder}
		<div>
			<p class="path">{backup.folder}</p>
			<p class="soft">{t('b_last', { date: backup.at ? dateTime(backup.at) : '–' })}</p>
		</div>
		{#if backup.error}<p class="bad" role="alert">{errorText(backup.error)}</p>{/if}
		<div class="buttons">
			<button disabled={busy} onclick={() => run(t('b_done'), () => api('POST', 'admin/backup'))}>{t('b_now')}</button>
			<button disabled={busy} onclick={() => show('restore')}>{t('b_restore')}</button>
			<button disabled={busy} onclick={() => show('folder')}>{t('b_change')}</button>
		</div>
	{:else}
		<div><button class="main" onclick={() => show('folder')}>{t('b_choose')}</button></div>
	{/if}
</section>

{#if open === 'folder'}
	<Sheet title={t('b_folder')} onclose={close}>
		{#if !found}<p class="soft" role="status">{t('b_looking')}</p>{/if}
		{#if found?.folders.length}
			<p class="soft">{t('b_found')}</p>
			{#each found.folders as f (f)}<button class="path left" disabled={busy} onclick={() => use(f)}>{f}</button>{/each}
		{/if}
		<form class="stack" onsubmit={(e) => (e.preventDefault(), use(folder))}>
			<label class="stack"><span class="soft">{t('b_path')}</span><input bind:value={folder} autocapitalize="off" autocomplete="off" spellcheck="false" /></label>
			<button class="main" disabled={busy || !folder.trim()}>{t(busy ? 'b_working' : 'b_use')}</button>
		</form>
		{#if backup.folder}<button class="plain" disabled={busy} onclick={() => use('')}>{t('b_off')}</button>{/if}
	</Sheet>
{:else if open === 'restore'}
	<Sheet title={t('b_restore')} onclose={close}>
		{#if chosen}
			{const c = $derived(chosen)}
			<p>{t('b_restore_ask', { date: dateTime(c.at) })}</p>
			<p class="soft">{t('b_restore_hint')}</p>
			<button class="danger" disabled={busy} onclick={() => run(t('b_restored'), () => api('POST', 'admin/backup/restore', { file: c.file }))}>{t(busy ? 'b_working' : 'b_restore')}</button>
			<button class="plain" disabled={busy} onclick={() => (chosen = null)}>{t('back')}</button>
		{:else if !found}
			<p class="soft" role="status">{t('b_looking')}</p>
		{:else}
			{#each found.copies as c (c.file)}
				<button class="row left" onclick={() => (chosen = c)}><span class="grow">{dateTime(c.at)}</span><span class="soft clip">{c.file}</span></button>
			{:else}
				<p class="soft">{t('b_none')}</p>
			{/each}
		{/if}
	</Sheet>
{/if}

<style>
	section {
		margin-top: 24px;
	}
	.path {
		overflow-wrap: anywhere;
	}
	.left {
		text-align: left;
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}
	.bad {
		color: var(--off);
		font-weight: 600;
	}
</style>

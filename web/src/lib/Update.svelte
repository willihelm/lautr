<script lang="ts" module>
	const SEEN = 'monmix.update'
	/** It opens by itself once for each version, later only from its button. */
	export const isNew = (u: Release) => localStorage.getItem(SEEN) !== u.version
</script>

<script lang="ts">
	import { onDestroy } from 'svelte'
	import { t, type TextKey } from './i18n.svelte.ts'
	import { api, live } from './live.svelte.ts'
	import { parseNotes } from './notes.ts'
	import Sheet from './Sheet.svelte'
	import type { Release } from './types.ts'

	/** What a new version brings, and the button that installs it. */
	let { update, onclose }: { update: Release; onclose: () => void } = $props()

	/** The page loads itself again as soon as the new server answers (live.svelte.ts). After this time something is wrong. */
	const PATIENCE = 45_000
	const HEADINGS: Record<string, TextKey> = { New: 'u_new', Fixed: 'u_fixed', Faster: 'u_faster' }
	let step = $state<'ask' | 'load' | 'restart' | 'lost'>('ask')
	let timer = 0
	const lines = $derived(parseNotes(update.notes))
	const busy = $derived(step === 'load' || step === 'restart')

	function close() {
		if (busy) return
		localStorage.setItem(SEEN, update.version)
		onclose()
	}
	async function install() {
		step = 'load'
		const ok = await live.try(() => api('POST', 'admin/update', { version: update.version }))
		step = ok ? 'restart' : 'ask'
		if (ok) timer = window.setTimeout(() => (step = 'lost'), PATIENCE)
	}
	onDestroy(() => clearTimeout(timer))
</script>

<Sheet title={t('u_title', { version: update.version })} onclose={close}>
	<p class="soft">{t('u_current', { version: live.server })}</p>
	<div>
		{#each lines as l, i (i)}
			{#if l.kind === 'heading'}<h3>{l.text in HEADINGS ? t(HEADINGS[l.text]) : l.text}</h3>
			{:else}<p class={l.kind}>{l.text}</p>{/if}
		{/each}
	</div>
	{#if step === 'lost'}
		<p class="bad" role="alert">{t('u_lost')}</p>
	{:else}
		<p role="status">{t(step === 'load' ? 'u_loading' : step === 'restart' ? 'u_restarting' : 'u_hint')}</p>
	{/if}
	{#if step !== 'lost'}
		<button class="main" disabled={busy} onclick={install}>{t('u_install')}</button>
		<button class="plain" disabled={busy} onclick={close}>{t('u_later')}</button>
	{/if}
</Sheet>

<style>
	h3 {
		margin: 12px 0 4px;
		font-size: 17px;
	}
	.item {
		position: relative;
		margin: 4px 0;
		padding-left: 16px;
	}
	.item::before {
		content: '•';
		position: absolute;
		left: 2px;
	}
	.bad {
		color: var(--off);
		font-weight: 600;
	}
</style>

<script lang="ts">
	import { t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'

	let fresh = $state(false)
	let name = $state('')
	let busy = $state(false)
	async function choose(p: { id?: number; name?: string }) {
		busy = true
		await live.try(() => live.setPerson(p))
		busy = false
	}
</script>

{#if fresh || !live.people.length}
	<form class="stack" onsubmit={(e) => (e.preventDefault(), choose({ name }))}>
		<!-- svelte-ignore a11y_autofocus -->
		<input bind:value={name} placeholder={t('your_name')} aria-label={t('your_name')} maxlength="40" autocomplete="given-name" autofocus />
		<button class="main" disabled={busy || !name.trim()}>{t('go')}</button>
		{#if live.people.length}<button type="button" class="plain" onclick={() => (fresh = false)}>{t('back')}</button>{/if}
	</form>
{:else}
	<div class="grid">
		{#each live.people as p (p.id)}
			{#if p.id !== live.device?.person?.id}<button disabled={busy} onclick={() => choose({ id: p.id })}>{p.name}</button>{/if}
		{/each}
	</div>
	<button class="main" onclick={() => (fresh = true)}>{t('new_person')}</button>
{/if}

<style>
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
		gap: 8px;
	}
	.grid button {
		min-height: 60px;
	}
</style>

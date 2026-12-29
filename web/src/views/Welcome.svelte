<script lang="ts">
	import AuxPick from '../lib/AuxPick.svelte'
	import { t } from '../lib/i18n.svelte.ts'
	import { live } from '../lib/live.svelte.ts'
	import PersonPick from '../lib/PersonPick.svelte'
	import { TILES } from '../lib/route.ts'

	let busy = $state(false)
	const person = $derived(live.device?.person)
	const none = $derived(!live.auxes.some((a) => a.mix))

	async function forget() {
		busy = true
		await live.try(() => live.setPerson(null))
		busy = false
	}
</script>

<div class="page">
	{#if !person}
		<div class="stack">
			<h1>{t('who')}</h1>
			<p class="soft">{t('who_hint')}</p>
			<PersonPick />
		</div>
	{:else}
		<div class="stack">
			<div>
				<h1>{t('hello', { name: person.name })}</h1>
				<p class="soft">{t('which_aux')}</p>
			</div>
			{#if !live.desk.connected && none}
				<h2>{t('no_desk')}</h2>
				<p class="soft">{t('no_desk_hint')}</p>
			{:else if none}
				<p>{t('no_aux')}</p>
			{/if}
			<AuxPick />
			<button class="plain" disabled={busy} onclick={() => forget()}>{t('not_you', { name: person.name })}</button>
		</div>
	{/if}
	<p class="foot"><button class="plain" onclick={() => (location.hash = TILES)}>{t('admin_link')}</button></p>
</div>

<style>
	.page {
		padding-top: max(36px, env(safe-area-inset-top));
	}
	.foot {
		text-align: center;
		margin-top: 24px;
	}
</style>

<script lang="ts">
	import { onMount } from 'svelte'
	import { t } from './i18n.svelte.ts'
	import { api, live } from './live.svelte.ts'

	/** The way to this app for others. `all`: every address at once, otherwise the one that works on this phone. */
	let { all = false }: { all?: boolean } = $props()
	let codes = $state.raw<{ url: string; svg: string }[] | null>(null)
	let at = $state(0)
	onMount(async () => {
		const list = (await live.try(() => api<{ url: string; svg: string }[]>('GET', 'join'))) ?? []
		at = Math.max(0, list.findIndex((c) => c.url === location.origin))
		codes = list
	})
	const shown = $derived(!codes || all ? (codes ?? []) : codes.slice(at, at + 1))
</script>

{#if !all}<p class="soft">{t('share_text')}</p>{/if}
<div class="codes">
	{#each shown as c (c.url)}
		<figure>
			<!-- SVG comes from our own server -->
			{@html c.svg}
			<figcaption>{c.url}</figcaption>
		</figure>
	{/each}
</div>
{#if codes && !codes.length}<p>{t('share_none')}</p>{/if}
{#if !all && codes && codes.length > 1}<button class="plain" onclick={() => (at = (at + 1) % codes!.length)}>{t('share_other')}</button>{/if}

<style>
	.codes {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 16px;
	}
	figure {
		width: 240px;
	}
	figure :global(svg) {
		display: block;
		width: 100%;
		height: auto;
		border-radius: 10px;
	}
	figcaption {
		margin-top: 6px;
		text-align: center;
		overflow-wrap: anywhere;
	}
</style>

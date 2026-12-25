<script lang="ts">
	import { onMount } from 'svelte'
	import { isIp, lasting, link, reachable, type Phone } from './home.ts'
	import { t, type TextKey } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import Sheet from './Sheet.svelte'

	let { phone, onclose }: { phone: Phone; onclose: () => void } = $props()
	let ready = $state(false)

	onMount(() => {
		let gone = false
		const d = live.device
		// At the other address this is a new device: it would lose the lock or the rights of the engineer.
		const to = d?.person && !d.locked && !d.admin ? lasting(live.address, location) : null
		if (!to) ready = true
		else
			reachable(to).then((ok) => {
				if (gone) return
				if (ok && d?.person) location.replace(link(to, d.person.id))
				else ready = true
			})
		return () => (gone = true)
	})
</script>

{#if ready}
	<Sheet title={t('home')} {onclose}>
		<p class="soft">{t('home_why')}</p>
		<ol>
			{#each [1, 2, 3] as n (n)}
				<li>
					<svg viewBox="0 0 64 64" aria-hidden="true">
						{#if n === 1 && phone === 'ios'}
							<path d="M24 27h-6v24h28V27h-6M32 40V12M23 20l9-9 9 9" />
						{:else if n === 1}
							<path class="dots" d="M32 16h.01M32 32h.01M32 48h.01" />
						{:else if n === 2}
							<rect x="14" y="14" width="36" height="36" rx="8" /><path d="M32 23v18M23 32h18" />
						{:else}
							<image href="/icon-192.png" x="10" y="10" width="44" height="44" />
						{/if}
					</svg>
					<p>{t(`home_${phone}_${n}` as TextKey)}</p>
				</li>
			{/each}
		</ol>
		{#if phone === 'ios'}<p class="soft">{t('home_name')}</p>{/if}
		{#if isIp(location.hostname)}<p class="soft">{t('home_ip')}</p>{/if}
		<p class="soft">{t('home_later')}</p>
		<button class="main" onclick={onclose}>{t('home_done')}</button>
	</Sheet>
{/if}

<style>
	ol {
		display: grid;
		grid-row-gap: 10px;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		display: grid;
		grid-template-columns: 64px minmax(0, 1fr);
		grid-column-gap: 14px;
		align-items: center;
	}
	li p {
		margin: 0;
	}
	svg {
		display: block;
		width: 64px;
		height: 64px;
		border-radius: 10px;
		background: var(--ground);
		fill: none;
		stroke: var(--ink);
		stroke-width: 3;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.dots {
		stroke-width: 7;
	}
</style>

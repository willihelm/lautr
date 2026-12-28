<script lang="ts">
	import { inkOn, meterPos } from './fader.ts'
	import { t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import { lit, type Heard } from './find.ts'
	import type { Key } from './types.ts'

	/** "Which channel are you?" Whoever does not know the names plays a note and sees which one lights up. */
	let { onpick }: { onpick: (k: Key | null) => void } = $props()
	const inputs = $derived(live.layout.all.filter((k) => k.startsWith('0.')))

	let heard = $state.raw<Record<Key, Heard>>({})
	$effect(() => {
		const timer = setInterval(() => {
			if (live.metering) heard = lit(heard, live.meters, inputs, Date.now())
		}, 125)
		return () => clearInterval(timer)
	})
	function choose(k: Key | null) {
		live.setPrefs({ mine: k ? { key: k, name: live.name(k) } : null })
		onpick(k)
	}
</script>

<p class="soft">{t(live.metering ? 'find_hint' : 'find_hint_silent')}</p>
<div class="tiles">
	{#each inputs as k (k)}
		{const signal = $derived(live.meter([k]))}
		<button class={{ lit: heard[k]?.on }} style:--c={live.color(k)} style:--on-c={inkOn(live.color(k))} onclick={() => choose(k)}>
			{#if signal !== null}<span class="level" style:width="{meterPos(signal) * 100}%"></span>{/if}
			<span class="name">{live.name(k)}</span>
		</button>
	{/each}
</div>
<button class="plain" onclick={() => choose(null)}>{t('find_none')}</button>

<style>
	.tiles {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(98px, 1fr));
		gap: 8px;
	}
	.tiles button {
		position: relative;
		overflow: hidden;
		min-height: 58px;
		padding: 4px 8px 9px;
		border-bottom: 5px solid var(--c);
		line-height: 1.1;
		overflow-wrap: anywhere;
	}
	.lit {
		background: var(--c);
		color: var(--on-c);
		font-weight: 600;
		box-shadow: 0 0 0 2px var(--ink);
	}
	.level {
		position: absolute;
		left: 0;
		bottom: 0;
		height: 5px;
		background: #35c26b;
	}
	.lit .level {
		background: var(--on-c);
	}
</style>

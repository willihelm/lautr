<script lang="ts">
	import { inkOn, meterPos } from './fader.ts'
	import { t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import { lit, type Heard } from './find.ts'
	import type { GroupRef, Key, Ref } from './types.ts'

	/** "Who are you?" A channel or a whole group. Whoever does not know the names plays a note and sees which one lights up. */
	let { onpick }: { onpick: () => void } = $props()
	const inputs = $derived(live.layout.all.filter((k) => k.startsWith('0.')))
	const groups = $derived(live.layout.groups.filter((g) => g.members.length > 1))

	let heard = $state.raw<Record<Key, Heard>>({})
	$effect(() => {
		const timer = setInterval(() => {
			if (live.metering) heard = lit(heard, live.meters, inputs, Date.now())
		}, 125)
		return () => clearInterval(timer)
	})
	function choose(mine: Ref | GroupRef | null) {
		live.setPrefs({ mine })
		onpick()
	}
</script>

{#snippet tile(name: string, color: string, srcs: Key[], mine: Ref | GroupRef)}
	{const signal = $derived(live.meter(srcs))}
	<button class={{ lit: srcs.some((k) => heard[k]?.on) }} style:--c={color} style:--on-c={inkOn(color)} onclick={() => choose(mine)}>
		{#if signal !== null}<span class="level" style:width="{meterPos(signal) * 100}%"></span>{/if}
		<span class="name">{name}</span>
	</button>
{/snippet}

<p class="soft">{t(live.metering ? 'find_hint' : 'find_hint_silent')}</p>
{#if groups.length}
	<h3>{t('find_groups')}</h3>
	<p class="soft">{t('find_groups_hint')}</p>
	<div class="tiles">
		{#each groups as g (g.id)}{@render tile(g.name, g.color, g.members, { group: g.id, name: g.name })}{/each}
	</div>
	<h3>{t('find_channels')}</h3>
{/if}
<div class="tiles">
	{#each inputs as k (k)}{@render tile(live.name(k), live.color(k), [k], { key: k, name: live.name(k) })}{/each}
</div>
<button class="plain" onclick={() => choose(null)}>{t('find_none')}</button>

<style>
	h3 {
		font-size: 17px;
	}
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

<script lang="ts">
	import ChannelSheet from '../lib/ChannelSheet.svelte'
	import { groupState } from '../lib/groups.ts'
	import { t } from '../lib/i18n.svelte.ts'
	import { live } from '../lib/live.svelte.ts'
	import Strip from '../lib/Strip.svelte'
	import type { Key } from '../lib/types.ts'

	let { open = $bindable() }: { open: string | null } = $props()
	let detail = $state<Key | null>(null)
	const l = $derived(live.layout)
	const group = $derived(l.groups.find((g) => g.id === open) ?? null)
	const mine = $derived(l.mine ? live.sends[l.mine] : null)
</script>

{#snippet channel(k: Key)}
	{const s = $derived(live.sends[k])}
	{#if s}<Strip name={live.name(k)} color={live.color(k)} level={s.level} on={s.on} srcs={[k]} mine={k === l.mine} onname={() => (detail = k)} />{/if}
{/snippet}

<div class="desk">
	{#if l.mine && mine}
		<div class="pinned">{@render channel(l.mine)}</div>
	{/if}
	{#if group}
		{const s = $derived(groupState(group.members, live.sends))}
		<div class="pinned">
			<Strip name={group.name} color={group.color} level={s.level} on={s.on} srcs={group.members} group current onname={() => (open = null)} />
		</div>
	{/if}
	<div class="strips">
		{#if group}
			{#each group.members as k (k)}{@render channel(k)}{/each}
		{:else}
			{#each l.groups as g (g.id)}
				{#if g.members.length === 1 && !g.own}
					{@render channel(g.members[0])}
				{:else}
					{const s = $derived(groupState(g.members, live.sends))}
					<Strip name={g.name} color={g.color} level={s.level} on={s.on} srcs={g.members} group onname={() => (open = g.id)} />
				{/if}
			{:else}
				<p class="soft empty">{t('nothing_here')}</p>
			{/each}
		{/if}
	</div>
</div>
{#if group}
	<button class="back" onclick={() => (open = null)}>
		<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2.400" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 5l-7 7 7 7" /></svg>
		{t('overview')}
	</button>
{/if}
{#if detail}<ChannelSheet src={detail} onclose={() => (detail = null)} />{/if}

<style>
	.desk {
		flex: 1;
		min-height: 0;
		display: flex;
		gap: var(--gap);
		padding: 8px 8px 4px;
	}
	/* A width of its own: Safari would only make it as wide as the text in it, and the strip sticks out. */
	.pinned {
		flex: none;
		width: var(--strip, 74px);
		display: flex;
	}
	.pinned + .strips {
		border-left: 1px solid var(--raised);
		padding-left: var(--gap);
		scroll-padding-left: var(--gap); /* or snapping scrolls the gap away */
	}
	.strips {
		flex: 1;
		min-width: 0;
		display: flex;
		gap: var(--gap);
		overflow-x: auto;
		overscroll-behavior-x: contain;
		scroll-snap-type: x proximity;
		scrollbar-width: none;
	}
	.empty {
		margin: auto;
		padding: 24px;
		max-width: 320px;
		text-align: center;
	}
	.back {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 6px;
		margin: 2px 8px 6px;
		min-height: 42px;
	}
	@media (min-width: 900px) {
		.desk {
			--strip: 86px;
		}
	}
</style>

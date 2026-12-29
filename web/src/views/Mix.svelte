<script lang="ts">
	import { untrack } from 'svelte'
	import ChannelSheet from '../lib/ChannelSheet.svelte'
	import FindMe from '../lib/FindMe.svelte'
	import { groupState, overview, type Group } from '../lib/groups.ts'
	import Icon from '../lib/Icon.svelte'
	import { t } from '../lib/i18n.svelte.ts'
	import { live } from '../lib/live.svelte.ts'
	import Sheet from '../lib/Sheet.svelte'
	import { snap } from '../lib/snap.ts'
	import Strip from '../lib/Strip.svelte'
	import type { Key, Visit } from '../lib/types.ts'

	let { open = $bindable(), left = $bindable(), onpan }: { open: string | null; left: number; onpan: (v: Visit) => void } = $props()
	let detail = $state<Key | null>(null)
	const l = $derived(live.layout)
	const group = $derived(l.groups.find((g) => g.id === open) ?? null)
	const mine = $derived(l.mine ? live.sends[l.mine] : null)
	/** On a vocal position the engineer has set who "me" is. */
	const slotMine = $derived(live.cfg.slots.some((s) => s.aux === live.auxKey))
	const isMe = $derived(!!group && group === l.myGroup)
	/** Without an own channel "more me" is hard to find: ask, until there is an answer. */
	const unknown = $derived(!l.mine && !l.myGroup && !live.guest && live.prefs.mine !== null && l.groups.length > 0)
	let finding = $state(false)

	let strips = $state<HTMLElement>()
	const place = (id: string | null, srcs: Key[]) => onpan({ id, srcs, open: group?.id ?? null, left: strips?.scrollLeft ?? 0 })
	const full = () => live.hintPlus()
	/** Back from the 360° view: as it was. Only once, the next time it starts at the left again. */
	const restore = (node: HTMLElement) =>
		untrack(() => {
			node.scrollLeft = left
			left = 0
		})
</script>

<!-- `id` is what the 360° view calls it: there a channel alone in its group is the group. -->
{#snippet channel(k: Key, id: string = k)}
	{const s = $derived(live.sends[k])}
	{#if s}<Strip name={live.name(k)} color={live.color(k)} level={s.level} on={s.on} srcs={[k]} mine={k === l.mine} onname={() => (detail = k)} onfull={full} onpan={() => place(id, [k])} />{/if}
{/snippet}

{#snippet whole(g: Group, mine = false)}
	{const s = $derived(groupState(g.members, live.sends))}
	<Strip name={g.name} color={g.color} level={s.level} on={s.on} srcs={g.members} group {mine} onname={() => (open = g.id)} onfull={full} onpan={() => place(g.id, g.members)} />
{/snippet}

<div class="desk">
	<!-- In an open group the space belongs to the group. -->
	{#if l.mine && mine && !group}
		<div class="pinned">{@render channel(l.mine)}</div>
	{:else if l.myGroup && !group}
		<div class="pinned">{@render whole(l.myGroup, true)}</div>
	{:else if unknown && !group}
		<div class="pinned"><button class="who" onclick={() => (finding = true)}><Icon name="person" size={30} />{t('find_short')}</button></div>
	{/if}
	{#if group}
		{const s = $derived(groupState(group.members, live.sends))}
		<div class="pinned">
			<Strip name={group.name} color={group.color} level={s.level} on={s.on} srcs={group.members} group current mine={isMe} onname={() => (open = null)} onfull={full} onpan={() => place(null, group.members)} />
		</div>
	{/if}
	<div class="strips" bind:this={strips} {@attach restore} {@attach snap}>
		{#if group}
			{#each group.members as k (k)}{@render channel(k)}{/each}
		{:else}
			{#each l.favorites as k (k)}{@render channel(k)}{/each}
			{#each overview(l) as g (g.id)}
				{#if g.members.length === 1 && !g.own}
					{@render channel(g.members[0], g.id)}
				{:else}
					{@render whole(g)}
				{/if}
			{/each}
			{#if !l.groups.length}<p class="soft empty">{t('nothing_here')}</p>{/if}
		{/if}
	</div>
</div>
{#if group}
	<div class="below">
		<button onclick={() => (open = null)}>
			<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2.400" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 5l-7 7 7 7" /></svg>
			{t('overview')}
		</button>
		{#if !live.guest && !slotMine}
			<button class="toggle" aria-pressed={isMe} onclick={() => live.setPrefs({ mine: isMe ? null : { group: group.id, name: group.name } })}><Icon name="person" size={20} />{t('set_mine')}</button>
		{/if}
	</div>
{/if}
{#if finding}<Sheet title={t('find_title')} onclose={() => (finding = false)}><FindMe onpick={() => (finding = false)} /></Sheet>{/if}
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
	}
	.strips {
		flex: 1;
		min-width: 0;
		display: flex;
		gap: var(--gap);
		overflow-x: auto;
		overscroll-behavior-x: none;
		scrollbar-width: none;
	}
	.who {
		width: 100%;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		row-gap: 10px;
		padding: 0 4px;
		border: 2px dashed #56616f;
		border-radius: 10px;
		background: none;
		color: var(--soft);
		font-weight: 600;
		line-height: 1.15;
	}
	.empty {
		margin: auto;
		padding: 24px;
		max-width: 320px;
		text-align: center;
	}
	.below {
		display: flex;
		gap: 8px;
		margin: 2px 8px 6px;
	}
	.below button {
		flex: 1;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 6px;
		min-height: 42px;
	}
	@media (min-width: 900px) {
		.desk {
			--strip: 86px;
		}
	}
</style>

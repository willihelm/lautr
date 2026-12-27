<script lang="ts">
	import ChannelSheet from '../lib/ChannelSheet.svelte'
	import { overview } from '../lib/groups.ts'
	import { t } from '../lib/i18n.svelte.ts'
	import { live } from '../lib/live.svelte.ts'
	import { anglesOf, dotOf, makeDot, middle, turn, type Angles, type Dot } from '../lib/pan.ts'
	import Ring from '../lib/Ring.svelte'
	import type { Key } from '../lib/types.ts'

	let { open = $bindable() }: { open: string | null } = $props()
	let detail = $state<Key | null>(null)

	const nx = $derived(live.aux?.kind === 'nx')
	const l = $derived(live.layout)
	const group = $derived(l.groups.find((g) => g.id === open) ?? null)

	const dots: Dot[] = $derived.by(() => {
		if (group) return group.members.map(dotOf)
		// In the overview silent groups would only be in the way.
		const list: Dot[] = overview(l).filter((g) => !g.own).map((g) => makeDot(g.id, g.name, g.color, g.members)).map((d) => ({ ...d, idle: !d.on }))
		list.unshift(...l.favorites.map(dotOf))
		if (l.mine && live.sends[l.mine]) list.unshift({ ...dotOf(l.mine), name: t('me') })
		return list
	})

	function enter(d: Dot) {
		if (d.srcs.length === 1) detail = d.srcs[0]
		else open = d.id
	}
	/** Stereo: a group keeps the distances it had when the finger came down. */
	let line: Angles = {}
	function slide(d: Dot, to: number) {
		if (!d.srcs.every((k) => k in line)) line = anglesOf(d.srcs)
		turn(line, to - middle(d.srcs, line))
	}
	const side = (a: number) => (Math.abs(a) < 1 ? t('center') : `${Math.round(Math.abs(a) / 2)} ${t(a < 0 ? 'left' : 'right')}`)
</script>

<div class="view">
	<div class="chips">
		<button class={{ active: !group }} onclick={() => (open = null)}>{t('overview')}</button>
		{#each l.groups.filter((g) => g.members.length > 1) as g (g.id)}
			<button class={{ active: g.id === open }} onclick={() => (open = g.id)}><span class="swatch" style:background={g.color}></span>{g.name}</button>
		{/each}
	</div>
	{#if nx}
	<div class="space">
		<Ring items={dots} label={t('tab_stage')} onenter={enter} />
	</div>
	{:else}
		<!-- Plain stereo has no front and back: one line per source says it better than a circle. -->
		<div class="lines">
			{#each dots.filter((d) => !d.idle) as d (d.id)}
				<span class="swatch" style:background={d.color}></span>
				<button class="plain clip" onclick={() => enter(d)}>{d.name}</button>
				<input
					type="range"
					min="-90"
					max="90"
					step="2"
					value={d.angle}
					disabled={!live.canEdit}
					aria-label={d.name}
					aria-valuetext={side(d.angle)}
					onpointerdown={() => (line = anglesOf(d.srcs))}
					oninput={(e) => slide(d, e.currentTarget.valueAsNumber)}
					ondblclick={() => turn(anglesOf(d.srcs), -d.angle)}
				/>
				<span class="soft">{side(d.angle)}</span>
			{/each}
		</div>
	{/if}
	<p class="soft hint">{t(nx ? 'stage_hint' : 'stage_hint_stereo')}</p>
</div>
{#if detail}<ChannelSheet src={detail} onclose={() => (detail = null)} />{/if}

<style>
	.view {
		flex: 1;
		min-height: 0;
		display: flex;
		flex-direction: column;
	}
	.chips {
		display: flex;
		flex: none;
		gap: 6px;
		overflow-x: auto;
		padding: 8px;
		scrollbar-width: none;
	}
	.chips button {
		display: flex;
		align-items: center;
		gap: 7px;
		flex: none;
		min-height: 42px;
		padding: 0 12px;
	}
	.chips .active {
		box-shadow: inset 0 0 0 2px var(--ink);
	}
	.space {
		flex: 1;
		min-height: 0;
		position: relative;
	}
	.space > :global(svg) {
		position: absolute;
		inset: 0;
		margin: auto;
		max-width: 760px;
	}
	.lines {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		display: grid;
		grid-template-columns: auto minmax(60px, 90px) minmax(0, 1fr) 64px;
		align-items: center;
		align-content: start;
		gap: 0 10px;
		padding: 0 14px;
		width: 100%;
		max-width: 760px;
		margin: 0 auto;
	}
	.lines button {
		text-align: left;
		padding: 0;
		color: var(--ink);
	}
	.lines .soft {
		text-align: right;
		font-size: 15px;
	}
	.hint {
		padding: 4px 16px 10px;
		text-align: center;
		font-size: 15px;
	}
	@media (max-height: 480px) {
		.hint {
			display: none;
		}
	}
	/* Phone held sideways: the groups go to the side, the ring gets the full height. */
	@media (max-height: 480px) and (orientation: landscape) {
		.view {
			flex-direction: row;
		}
		.chips {
			flex-direction: column;
			width: 132px;
			overflow: hidden auto;
		}
		.chips button {
			overflow-wrap: anywhere;
			text-align: left;
		}
	}
</style>

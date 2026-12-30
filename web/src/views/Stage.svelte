<script lang="ts">
	import { untrack } from 'svelte'
	import ChannelSheet from '../lib/ChannelSheet.svelte'
	import { dB, FLOOR } from '../lib/fader.ts'
	import { isBus, overview } from '../lib/groups.ts'
	import { hold } from '../lib/hold.ts'
	import MiniRing from '../lib/MiniRing.svelte'
	import Icon from '../lib/Icon.svelte'
	import { t } from '../lib/i18n.svelte.ts'
	import { live } from '../lib/live.svelte.ts'
	import { anglesOf, dotOf, makeDot, middle, placeText, turn, widthOf, type Angles, type Dot } from '../lib/pan.ts'
	import Ring from '../lib/Ring.svelte'
	import Sheet from '../lib/Sheet.svelte'
	import type { Key, Visit } from '../lib/types.ts'
	import WidthKnob from '../lib/WidthKnob.svelte'

	let { open = $bindable(), visit, onback }: { open: string | null; visit: Visit | null; onback: () => void } = $props()
	let detail = $state<Key | null>(null)
	let chosen = $state<string | null>(untrack(() => visit?.id ?? null))
	let held = $state<string | null>(null)
	let help = $state(false)

	const nx = $derived(live.aux?.kind === 'nx')
	const depth = $derived(live.prefs.depth !== false)
	/** Who comes from the pan of a strip wants the direction only. That does not change the setting. */
	let visitLock = $state(true)
	const locked = $derived(depth && (visit ? visitLock : !!live.prefs.level_lock))
	const toggleLock = () => (visit ? (visitLock = !visitLock) : live.setPrefs({ level_lock: !locked }))
	const l = $derived(live.layout)
	const group = $derived(l.groups.find((g) => g.id === open) ?? null)

	// In the room everything silent waits outside.
	const inside = (srcs: Key[]): Dot[] => srcs.map(dotOf).map((d) => ({ ...d, name: d.id === l.mine ? t('me') : d.name, idle: depth && !d.on }))
	const all: Dot[] = $derived.by(() => {
		// In the overview silent groups would only be in the way.
		const list: Dot[] = overview(l).filter((g) => !g.own).map((g) => makeDot(g.id, g.name, g.color, g.members)).map((d) => ({ ...d, idle: !d.on }))
		list.unshift(...l.favorites.map(dotOf).map((d) => ({ ...d, idle: depth && !d.on })))
		if (l.mine && live.sends[l.mine]) list.unshift({ ...dotOf(l.mine), name: t('me') })
		if (l.myGroup) list.unshift(makeDot(l.myGroup.id, t('me'), l.myGroup.color, l.myGroup.members))
		return list
	})
	/** What somebody came for can be moved even while it is silent. */
	const wanted = (d: Dot) => !!visit && (d.id === visit.id || (!!group && visit.srcs.includes(d.srcs[0])))
	const dots = $derived((group ? inside(group.members) : all).map((d) => (d.idle && wanted(d) ? { ...d, idle: false } : d)))
	const pick = $derived(dots.find((d) => d.id === chosen) ?? null)
	const outside = $derived(dots.filter((d) => d.idle && d.id !== held))
	const value = (d: Dot) => `${d.on ? `${dB(d.level)} dB` : t('muted_value')}, ${placeText(d.angle)}`

	/** A group of the desk, not one of our own. */
	const sum = (d: Dot) => d.srcs.length === 1 && isBus(d.srcs[0])

	function enter(d: Dot) {
		if (d.srcs.length === 1) detail = d.srcs[0]
		else open = d.id
	}
	function mute(d: Dot) {
		// Pushed over the edge there is no level to go back to.
		if (!d.on && !d.srcs.some((k) => live.sends[k].level > FLOOR)) live.plus(d.srcs)
		else if (d.srcs.length > 1) live.muteGroup(d.srcs, !d.on)
		else live.set({ [d.srcs[0]]: { on: !d.on } })
	}
	/** Quietly, to be pulled closer from there. */
	function bring(d: Dot) {
		chosen = d.id
		live.plus(d.srcs)
	}
	const show = (node: HTMLElement) => node.scrollIntoView({ block: 'nearest' })
	/** Stereo: a group keeps the distances it had when the finger came down. */
	let line: Angles = {}
	function slide(d: Dot, to: number) {
		if (!d.srcs.every((k) => k in line)) line = anglesOf(d.srcs)
		turn(line, to - middle(d.srcs, line))
	}
</script>

{#snippet back()}
	{#if visit}<button class="corner back" aria-label={t('back_to_faders')} title={t('back_to_faders')} onclick={onback}><Icon name="back" size={22} />{t('faders')}</button>{/if}
{/snippet}

<div class="view">
	<div class="chips">
		<button class={{ active: !group }} onclick={() => (open = null)}>{t('overview')}</button>
		{#each l.groups.filter((g) => g.members.length > 1) as g (g.id)}
			<button class={{ active: g.id === open }} onclick={() => (open = g.id)}><span class="swatch" style:background={g.color}></span>{g.name}</button>
		{/each}
	</div>
	{#if nx || depth}
		<div class="space">
			<Ring items={dots} label={t(nx ? 'tab_stage' : 'tab_pan')} {depth} {locked} half={!nx} onenter={enter} onselect={(d) => (chosen = d.id)} selected={pick?.id} bind:held />
			{@render back()}
			{#if depth}
				<button class="corner lock toggle" aria-pressed={locked} aria-label={t('level_lock')} title={t('level_lock')} onclick={toggleLock}><Icon name={locked ? 'lock' : 'unlock'} size={22} />{t('level')}</button>
			{/if}
			<button class="corner help" aria-label={t('help')} title={t('help')} onclick={() => (help = true)}><Icon name="help" size={24} /></button>
			<!-- In the same corner: into the chosen group, and back again. The picture shows what comes. -->
			{#if group}
				<button class="jump" aria-label={t('overview')} title={t('overview')} onclick={() => (open = null)}><MiniRing items={all} {depth} half={!nx} /></button>
			{:else if pick && pick.srcs.length > 1}
				{const d = $derived(pick)}
				<button class="jump" aria-label={t('open_group', { name: d.name })} onclick={() => enter(d)}><MiniRing items={inside(d.srcs)} {depth} half={!nx} /></button>
			{/if}
			{#if pick && widthOf(pick.srcs) !== null}
				{#key pick.id}<div class="width"><WidthKnob src={pick.srcs[0]} name={pick.name} /></div>{/key}
			{/if}
			<!-- Below the finger nobody can read. -->
			{#if held && pick}<p class="big" aria-hidden="true"><strong>{pick.name}</strong> {value(pick)}</p>{/if}
		</div>
	{:else}
		<!-- Plain stereo has no front and back: one line per source says it better than a circle. -->
		{@render back()}
		<div class="lines">
			{#each dots.filter((d) => !d.idle) as d (d.id)}
				<span class="swatch" style:background={d.color}></span>
				<button class={['plain clip', { chosen: d.id === chosen }]} onclick={() => enter(d)} {@attach d.id === chosen && show}>{d.name}</button>
				<input
					type="range"
					min="-90"
					max="90"
					step="2"
					value={d.angle}
					disabled={!live.canEdit}
					aria-label={d.name}
					aria-valuetext={placeText(d.angle)}
					onpointerdown={() => (line = anglesOf(d.srcs))}
					oninput={(e) => slide(d, e.currentTarget.valueAsNumber)}
					ondblclick={() => turn(anglesOf(d.srcs), -d.angle)}
				/>
				<span class="soft">{placeText(d.angle)}</span>
			{/each}
		</div>
	{/if}
	<div class="foot">
		{#if depth && outside.length}
			<div class="chips out">
				<span class="soft">{t('outside')}</span>
				{#each outside as d (d.id)}
					<button disabled={!live.canEdit} aria-label={t('bring_in', { name: d.name })} onclick={() => bring(d)}><span class="swatch" style:background={d.color}></span>{d.name}{#if sum(d)}<span class="soft">{t('sum')}</span>{/if}<Icon name="plus" size={18} /></button>
				{/each}
			</div>
		{/if}
		<!-- Always the same height: the ring must not move while a finger is on it. -->
		{#if !nx && !depth}
			<p class="tools soft">{t('stage_hint_stereo')}</p>
		{:else if !pick}
			<div class="tools empty"></div>
		{:else}
			{const d = $derived(pick)}
			<div class="tools">
				<span class="swatch" style:background={d.color}></span>
				<span class="grow"><strong class="clip">{d.name}{sum(d) ? ` (${t('sum')})` : ''}</strong><span class="soft clip">{value(d)}</span></span>
				<button disabled={!live.canEdit} aria-label={t('less_of', { name: d.name })} {@attach hold(() => live.minus(d.srcs))}><Icon name="minus" /></button>
				<button disabled={!live.canEdit} aria-label={t('more_of', { name: d.name })} {@attach hold((held) => live.plus(d.srcs, held))}><Icon name="plus" /></button>
				<button class="mute" disabled={!live.canEdit} aria-pressed={!d.on} aria-label={t(d.on ? 'mute' : 'unmute', { name: d.name })} onclick={() => mute(d)}><Icon name={d.on ? 'sound' : 'muted'} /></button>
				{#if d.srcs.length > 1}
					<button disabled={!live.canEdit} aria-label={t(nx ? 'to_front' : 'to_center')} title={t(nx ? 'to_front' : 'to_center')} onclick={() => turn(anglesOf(d.srcs), -d.angle)}><Icon name={nx ? 'front' : 'center'} /></button>
				{:else}
					<button aria-label={t('details_of', { name: d.name })} onclick={() => enter(d)}><Icon name="dots" /></button>
				{/if}
			</div>
		{/if}
	</div>
</div>
{#if detail}<ChannelSheet src={detail} onclose={() => (detail = null)} />{/if}
{#if help}
	<Sheet title={t('help')} onclose={() => (help = false)}>
		<p>{t(locked ? 'room_hint_locked' : depth ? 'room_hint' : 'stage_hint')}</p>
	</Sheet>
{/if}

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
		align-items: center;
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
	/* In the corner beside the circle. */
	.corner {
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 2px;
		min-width: 54px;
		min-height: 54px;
		padding: 0 6px;
		font-size: 13px;
		line-height: 1;
	}
	.space > .corner {
		position: absolute;
		top: 0;
	}
	.help {
		left: 8px;
	}
	/* The way back has the corner, the help goes below it. */
	.space > .back ~ .help {
		top: 58px;
	}
	.lock {
		right: 8px;
	}
	.back {
		left: 8px;
	}
	.view > .back {
		align-self: flex-start;
		flex: none;
		margin: 0 8px 8px;
	}
	/* The ring itself is the button. */
	.jump {
		position: absolute;
		bottom: 0;
		right: 6px;
		width: 76px;
		padding: 0;
		border-radius: 38px;
		background: none;
	}
	.jump:active:not(:disabled) {
		background: none;
		filter: brightness(1.3);
	}
	.width {
		position: absolute;
		bottom: 0;
		left: 8px;
	}
	.big {
		position: absolute;
		top: 0;
		left: 0;
		right: 0;
		padding: 0 68px;
		text-align: center;
		font-size: 22px;
		pointer-events: none;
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
	.lines .chosen {
		font-weight: 700;
		text-decoration: underline;
		text-underline-offset: 4px;
	}
	.lines .soft {
		text-align: right;
		font-size: 15px;
	}
	.foot {
		flex: none;
		width: 100%;
		max-width: 760px;
		margin: 0 auto;
	}
	.out {
		padding: 4px 8px 8px;
		font-size: 16px;
	}
	.out > .soft {
		flex: none;
		padding: 0 4px;
	}
	.tools {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) repeat(4, 50px);
		align-items: center;
		gap: 6px;
		height: 62px;
		margin: 0 8px 8px;
		padding: 6px 6px 6px 12px;
		border-radius: 12px;
		background: var(--panel);
	}
	.tools .grow {
		display: grid;
		padding-left: 4px;
		line-height: 1.2;
	}
	.tools .soft {
		font-size: 15px;
	}
	.tools button {
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		min-height: 50px;
		padding: 0;
	}
	.empty {
		background: none;
	}
	p.tools {
		grid-template-columns: 1fr;
		line-height: 1.25;
	}
	@media (max-width: 380px) {
		.tools {
			grid-template-columns: auto minmax(0, 1fr) repeat(4, 46px);
		}
		.tools .grow {
			line-height: 1.1;
		}
		.tools .grow .soft {
			white-space: normal;
		}
	}
	/* Phone held sideways: the groups go to the side, the ring gets the full height. */
	@media (max-height: 480px) and (orientation: landscape) {
		.view {
			flex-direction: row;
		}
		.chips:not(.out) {
			flex-direction: column;
			align-items: stretch;
			width: 124px;
			overflow: hidden auto;
		}
		.chips:not(.out) button {
			overflow-wrap: anywhere;
			text-align: left;
		}
		.foot {
			display: flex;
			flex-direction: column;
			width: 200px;
			margin: 0;
			padding: 8px 8px 8px 0;
		}
		.out {
			flex-wrap: wrap;
			overflow: hidden auto;
			padding: 0 0 8px;
			flex: 0 1 auto;
		}
		.tools {
			grid-template-columns: auto minmax(0, 1fr) minmax(0, 1fr);
			align-content: center;
			flex: none;
			height: 180px;
			margin: auto 0 0;
			padding: 8px;
		}
		.empty {
			display: none;
		}
		.tools .grow {
			grid-column: 2 / 4;
		}
		.tools button:nth-of-type(odd) {
			grid-column: 1 / 3;
		}
	}
</style>

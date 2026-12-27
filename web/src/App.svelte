<script lang="ts">
	import { onMount } from 'svelte'
	import { date, errorText, t, type TextKey } from './lib/i18n.svelte.ts'
	import { ApiError, live } from './lib/live.svelte.ts'
	import AuxPick from './lib/AuxPick.svelte'
	import Glance from './lib/Glance.svelte'
	import Home from './lib/Home.svelte'
	import { wanted } from './lib/home.ts'
	import Icon from './lib/Icon.svelte'
	import Intro from './lib/Intro.svelte'
	import PersonPick from './lib/PersonPick.svelte'
	import Preview from './lib/Preview.svelte'
	import Sheet from './lib/Sheet.svelte'
	import type { Preset } from './lib/types.ts'
	import Admin from './views/Admin.svelte'
	import Mix from './views/Mix.svelte'
	import More from './views/More.svelte'
	import Output from './views/Output.svelte'
	import Presets from './views/Presets.svelte'
	import Stage from './views/Stage.svelte'
	import Welcome from './views/Welcome.svelte'

	const TABS = [
		['mix', 'tab_mix', 'M5 4v16M12 4v16M19 4v16M2.500 14h5M9.500 8h5M16.500 16h5'],
		['stage', 'tab_stage', 'M12 3a9 9 0 100 18 9 9 0 000-18M12 9.500a2.500 2.500 0 100 5 2.500 2.500 0 000-5'],
		['presets', 'tab_presets', 'M6 3h12v18l-6-5-6 5z'],
		['out', 'tab_out', 'M4 14v-2a8 8 0 0116 0v2M4 14h3v6H4zM17 14h3v6h-3z'],
		['more', 'tab_more', 'M5.500 12a.5.5 0 10-1 0 .5.5 0 001 0M12.500 12a.5.5 0 10-1 0 .5.5 0 001 0M19.500 12a.5.5 0 10-1 0 .5.5 0 001 0'],
	] as const
	/** Arrows to the sides, for auxes without 360°. */
	const SIDES = 'M3 12h18M7 8l-4 4 4 4M17 8l4 4-4 4'
	let tab = $state<(typeof TABS)[number][0]>('mix')
	let open = $state<string | null>(null)
	let hash = $state(location.hash)
	let failed = $state('')
	let locked = $state(false)
	let offered = $state<Preset | null>(null)
	let choice = $state<number | null>(null)
	const presetName = (p: Preset) => (p.kind === 'auto' ? t('last_state') : p.name)
	let change = $state<'aux' | 'person' | null>(null)
	let unlock = 0
	let holding = $state(false)

	const phone = wanted()
	// By itself only while no mix is open: there it would cover the faders.
	const showHome = $derived(live.home || (!live.aux && !!live.device?.person && !live.prefs.home))
	function closeHome() {
		live.home = false
		if (!live.prefs.home) live.setPrefs({ home: true })
	}

	async function start() {
		failed = ''
		try {
			await live.start()
		} catch (e) {
			failed = e instanceof ApiError ? e.message : errorText('internal')
			setTimeout(start, 3000)
		}
	}
	onMount(start)
	$effect(() => {
		// A new mix starts at the overview.
		void live.auxKey
		open = change = null
		tab = 'mix'
	})
	// Each offer starts at the newest mix again, not at what was picked the last time.
	$effect(() => {
		if (!live.offer) choice = null
	})
	const kind = $derived(live.aux?.kind)
	// Another aux can be mono: nothing to place there.
	$effect(() => {
		if (kind === 'mono' && tab === 'stage') tab = 'mix'
	})
	const banner = $derived(
		!live.online || !live.hearing ? t('reconnecting') : !live.desk.connected ? t('desk_gone') : !live.canEdit ? t('mix_locked') : live.guest ? t('a_guest', { aux: live.aux?.name ?? '' }) : '',
	)
	function press() {
		holding = true
		unlock = window.setTimeout(() => (locked = holding = false), 900)
	}
	function release() {
		holding = false
		clearTimeout(unlock)
	}
</script>

{#snippet chevron()}<svg viewBox="0 0 12 8" width="12" height="8" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2 2l4 4 4-4" /></svg>{/snippet}

<svelte:window onhashchange={() => (hash = location.hash)} />

{#if !live.ready || !live.seen}
	<div class="wait"><p>{failed || t('connecting')}</p></div>
{:else if hash === '#/admin'}
	<Admin />
{:else if !live.aux}
	<Welcome />
{:else}
	<div class="app">
		<header>
			{#if live.guest}
				<strong class="clip">{live.aux.name}</strong>
			{:else}
				<button class="plain aux" aria-label="{live.aux.name}, {t('more_aux')}" onclick={() => (change = 'aux')}><strong class="clip">{live.aux.name}</strong>{@render chevron()}</button>
				<button class="plain" aria-label="{live.device?.person?.name}, {t('more_person')}" onclick={() => (change = 'person')}><span class="clip">{live.device?.person?.name}</span>{@render chevron()}</button>
			{/if}
			<span class="space"></span>
			<Glance onclick={() => (tab = 'out')} />
		</header>
		{#if banner}<p class={['banner', { calm: live.guest && live.canEdit }]} role="status">{banner}</p>
		{:else if live.demo}<p class="soft demo">{t('demo')}</p>{/if}
		<main>
			{#if tab === 'mix'}<Mix bind:open />
			{:else if tab === 'stage'}<Stage bind:open />
			{:else if tab === 'presets'}<Presets />
			{:else if tab === 'out'}<Output />
			{:else}<More onlock={() => ((locked = true), (tab = 'mix'))} />{/if}
		</main>
		<nav>
			{#each TABS as [id, label, icon] (id)}
				{#if !(id === 'presets' && live.guest) && !(id === 'stage' && kind !== 'nx' && kind !== 'stereo')}
					<button class={{ active: tab === id }} aria-current={tab === id ? 'page' : undefined} onclick={() => (tab === id && (open = null), (tab = id))}>
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d={id === 'stage' && kind === 'stereo' ? SIDES : icon} /></svg>
						{t((id === 'stage' && kind === 'stereo' ? 'tab_pan' : label) as TextKey)}
					</button>
				{/if}
			{/each}
			{#if live.guest}<button onclick={() => (live.leave(), (location.hash = '#/admin'))}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M14 5l-7 7 7 7" /></svg>{t('admin')}</button>{/if}
		</nav>
	</div>

	{#if live.offer && live.presets.length && !offered}
		{const list = $derived(live.presets.slice(0, 5))}
		{const picked = $derived(list.find((p) => p.id === choice) ?? list[0])}
		<Sheet title={t('load_offer', { aux: live.aux.name })} onclose={() => (live.offer = false)}>
			<p class="soft">{t('load_offer_hint')}</p>
			{#if !live.canRecall}<p>{t('recall_locked')}</p>{/if}
			<div class="choices" role="radiogroup" aria-label={t('load_offer_pick')}>
				{#each list as p (p.id)}
					<label class={['choice', { on: p.id === picked.id }]}>
						<input type="radio" name="offer" value={p.id} checked={p.id === picked.id} onchange={() => (choice = p.id)} />
						<span class="grow">
							<strong class="clip">{presetName(p)}</strong>
							<span class="soft clip">{p.kind === 'auto' ? `${t('last_state_hint')}, ` : p.note ? `${p.note}, ` : ''}{t('from_aux', { aux: p.aux, date: date(p.updated) })}</span>
						</span>
					</label>
				{/each}
			</div>
			<button class="main" disabled={!live.canRecall} onclick={() => (offered = picked)}><span class="clip">{t('load_this', { name: presetName(picked) })}</span></button>
			<button onclick={() => (live.offer = false)}>{t('keep_current')}</button>
		</Sheet>
	{/if}
	{#if offered}<Preview preset={offered} aux={live.aux} onclose={() => (offered = null)} ondone={() => (live.offer = false)} />{/if}

	{#if change}
		<Sheet title={t(change === 'aux' ? 'which_aux' : 'who')} onclose={() => (change = null)}>
			{#if change === 'aux'}<AuxPick onpick={() => (change = null)} />{:else}<PersonPick />{/if}
		</Sheet>
	{/if}
	{#if !live.guest && !live.offer && !offered && !live.prefs.intro}<Intro onclose={() => live.setPrefs({ intro: true })} />{/if}

	{#if locked}
		<div class="lock" data-touch="none">
			<button class={{ holding }} onpointerdown={press} onpointerup={release} onpointerleave={release} onpointercancel={release} oncontextmenu={(e) => e.preventDefault()} onkeydown={(e) => e.key === 'Enter' && (locked = false)}>
				<Icon name="lock" size={28} /><strong>{t('locked')}</strong>{t('unlock')}
			</button>
		</div>
	{/if}
{/if}

{#if phone && showHome && live.ready && live.seen && hash !== '#/admin'}<Home {phone} onclose={closeHome} />{/if}

{#key live.toast}{#if live.toast}
	{const x = $derived(live.toast)}
	<!-- As a popover it is above open sheets, too. -->
	<div class={['toast', { bad: x.bad }]} role="status" popover="manual" {@attach (n) => n.showPopover?.()}>
		<span class="grow">{x.text}</span>
		{#if x.action}<button onclick={() => (x.action?.run(), (live.toast = null))}>{x.action.label}</button>{/if}
	</div>
{/if}{/key}

<style>
	.wait {
		height: 100%;
		display: grid;
		place-items: center;
		padding: 24px;
		text-align: center;
	}
	.app {
		height: 100%;
		height: 100dvh;
		display: grid;
		grid-template: auto auto minmax(0, 1fr) auto / minmax(0, 1fr);
		grid-template-areas: 'head' 'banner' 'main' 'nav';
	}
	header {
		grid-area: head;
		display: flex;
		align-items: center;
		gap: 4px;
		min-height: calc(44px + env(safe-area-inset-top));
		padding: env(safe-area-inset-top) 14px 0;
	}
	header strong {
		font-size: 20px;
		color: var(--ink);
	}
	header button {
		display: flex;
		align-items: center;
		gap: 7px;
		min-width: 0;
		min-height: 44px;
	}
	header .aux {
		margin-left: -10px;
		/* When it gets tight, the own name gives way first. */
		flex-shrink: 0.2;
	}
	header svg {
		flex: none;
	}
	.space {
		flex: 1;
	}
	.demo {
		grid-area: banner;
		font-size: 14px;
		line-height: 20px;
		text-align: center;
	}
	.banner {
		grid-area: banner;
		margin: 6px 8px 0;
		padding: 7px 12px;
		border-radius: 8px;
		background: var(--off);
		color: #1a0503;
		font-weight: 600;
	}
	.banner.calm {
		background: var(--raised);
		color: inherit;
	}
	main {
		grid-area: main;
		display: flex;
		flex-direction: column;
		min-height: 0;
	}
	nav {
		grid-area: nav;
		display: flex;
		/* Only the line of iOS has to stay free, not all of its safe area. */
		padding: 2px 6px max(0px, calc(env(safe-area-inset-bottom) - 16px));
		background: var(--panel);
	}
	nav button {
		flex: 1;
		min-width: 0;
		padding: 5px 0;
		min-height: 56px;
		background: none;
		color: var(--soft);
		font-size: 14px;
	}
	nav svg {
		display: block;
		width: 24px;
		height: 24px;
		margin: 0 auto 1px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	nav .active {
		color: var(--ink);
		font-weight: 600;
	}
	.choices {
		display: grid;
		gap: 8px;
	}
	.choice {
		display: flex;
		align-items: center;
		gap: 14px;
		min-height: 64px;
		padding: 8px 14px;
		border-radius: 10px;
		background: var(--raised);
		cursor: pointer;
	}
	.choice.on {
		box-shadow: inset 0 0 0 2px var(--ink);
	}
	.choice .grow {
		display: grid;
	}
	.choice .soft {
		font-size: 15px;
	}
	/* A round mark: one of them, not a switch. */
	.choice input {
		appearance: none;
		flex: none;
		width: 24px;
		height: 24px;
		min-height: 0;
		margin: 0;
		padding: 0;
		border-radius: 50%;
		border: 2px solid var(--soft);
		background: none;
	}
	.choice input:checked {
		border-color: var(--ink);
		background: radial-gradient(circle, var(--ink) 0 5px, transparent 6px);
	}
	.toast {
		position: fixed;
		z-index: 6;
		/* Written out: the build does not take an inset with env() apart for old browsers. */
		top: auto;
		left: 10px;
		right: 10px;
		bottom: calc(72px + env(safe-area-inset-bottom));
		width: calc(100% - 20px);
		max-width: 520px;
		margin: 0 auto;
		border: 0;
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 56px;
		padding: 6px 8px 6px 16px;
		border-radius: 10px;
		background: var(--ink);
		color: #15191e;
	}
	.toast button {
		background: #15191e;
		color: var(--ink);
	}
	.toast.bad {
		background: var(--off);
		color: #1a0503;
	}
	.lock {
		position: fixed;
		inset: 0;
		z-index: 4;
		display: grid;
		align-items: end;
		padding: 0 10px calc(72px + env(safe-area-inset-bottom));
		touch-action: none;
	}
	.lock button {
		display: grid;
		justify-items: center;
		gap: 2px;
		padding: 12px;
		max-width: 520px;
		width: 100%;
		margin-inline: auto;
		background: var(--ink);
		color: #15191e;
		transition: scale 0.9s linear;
	}
	.lock .holding {
		scale: 0.92;
	}
	/* Phone held sideways: height is precious, the tabs go to the side. */
	@media (max-height: 480px) and (orientation: landscape) {
		.app {
			grid-template: auto auto minmax(0, 1fr) / 72px minmax(0, 1fr);
			grid-template-areas: 'nav banner' 'nav head' 'nav main';
			padding-left: env(safe-area-inset-left);
		}
		header {
			display: none;
		}
		nav {
			flex-direction: column;
			padding: 4px;
		}
		nav button {
			min-height: 0;
			font-size: 13px;
		}
	}
</style>

<script lang="ts">
	import { onMount, untrack } from 'svelte'
	import { dB } from './lib/fader.ts'
	import { errorText, presetFrom, presetName, t, type TextKey } from './lib/i18n.svelte.ts'
	import { ApiError, live } from './lib/live.svelte.ts'
	import AuxPick from './lib/AuxPick.svelte'
	import Glance from './lib/Glance.svelte'
	import Home from './lib/Home.svelte'
	import { wanted } from './lib/home.ts'
	import Icon from './lib/Icon.svelte'
	import Intro from './lib/Intro.svelte'
	import PersonPick from './lib/PersonPick.svelte'
	import Preview from './lib/Preview.svelte'
	import { isMix, isTech, mixOf, setTech, SETTINGS, TILES, toTiles, wasTech } from './lib/route.ts'
	import Sheet from './lib/Sheet.svelte'
	import { describe } from './lib/steps.ts'
	import Steps from './lib/Steps.svelte'
	import type { Preset, Step, Visit } from './lib/types.ts'
	import Admin from './views/Admin.svelte'
	import Build from './views/Build.svelte'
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
	/** Came to the 360° view from the pan of a strip, and goes back to where that was. */
	let visit = $state.raw<Visit | null>(null)
	/** Where the strips are scrolled to when they come back. */
	let left = $state(0)
	let hash = $state(location.hash)
	const tech = $derived(isTech(hash))
	let started = $state(false)
	let failed = $state('')
	let locked = $state(false)
	let offered = $state<Preset | null>(null)
	let choice = $state<number | null>(null)
	/** The newest ones. Of the days stored by themselves only two, or they would push out what has a name. */
	const offers = $derived.by(() => {
		let days = 0
		return live.presets.filter((p) => p.kind !== 'auto' || days++ < 2).slice(0, 5)
	})
	let change = $state<'aux' | 'person' | null>(null)
	/** Building a mix step by step takes the whole screen. */
	let building = $state(false)
	let steps = $state(false)
	let copying = $state(false)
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
			// An engineer without a mix of their own has nothing else to do here, anybody else goes on where they were.
			if (live.device?.admin && !tech && (!live.device.person || wasTech())) location.replace(TILES)
			started = true
		} catch (e) {
			failed = e instanceof ApiError ? e.message : errorText('internal')
			setTimeout(start, 3000)
		}
	}
	onMount(start)
	/** On its own: `live.me` is a new one each time the server says something about the desk. */
	const admin = $derived(live.seen && live.me.admin)
	$effect(() => {
		if (started && admin) setTech(tech)
	})
	// The address says whose mix the engineer looks into. The own one waits meanwhile.
	$effect(() => {
		const to = admin && isMix(hash) ? hash : null
		untrack(() => {
			const aux = to && live.auxes.find((a) => mixOf(a) === to)
			if (aux) return live.open(aux, true)
			if (live.guest) locked = false
			live.endVisit()
		})
	})
	// That monitor is gone, or it is another show file now.
	$effect(() => {
		if (admin && isMix(hash) && !live.guest) location.replace(TILES)
	})
	$effect(() => {
		// A new mix starts at the overview.
		void live.auxKey
		open = change = null
		building = steps = copying = false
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
	$effect(() => {
		if (tab !== 'stage') visit = null
	})
	function toFaders() {
		if (!visit) return
		open = visit.open
		left = visit.left
		tab = 'mix'
	}
	const banner = $derived(
		!live.online || !live.hearing ? t('reconnecting') : !live.desk.connected ? t('desk_gone') : !live.canEdit ? t('mix_locked') : '',
	)
	function build() {
		live.offer = steps = false
		building = true
	}
	const what = (s: Step, to: 0 | 1) => describe(s, live.layout, live.name, t).title + (s.level && s.kind !== 'reset' ? ` ${dB(s.level[to])} dB` : '')
	function travel(key: 'undo_step' | 'redo_step') {
		const s = key === 'undo_step' ? live.undoStep : live.redoStep
		if (!s || !(key === 'undo_step' ? live.back() : live.forward())) return
		live.say(t(key, { what: what(s, key === 'undo_step' ? 0 : 1) }), { time: 2500, action: { label: t('steps_title'), run: () => (steps = true) } })
	}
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

{#snippet cue()}{#if live.master.solo}<span class="cue" role="img" aria-label={t('on_cue')} title={t('on_cue')}><Icon name="headphones" size={20} /></span>{/if}{/snippet}

{#snippet arrows()}
	<button class="plain arrow" disabled={!live.undoStep || !live.canEdit} aria-label={t('undo')} onclick={() => travel('undo_step')}><Icon name="undo" size={22} /></button>
	<button class="plain arrow" disabled={!live.redoStep || !live.canEdit} aria-label={t('redo')} onclick={() => travel('redo_step')}><Icon name="redo" size={22} /></button>
{/snippet}

<svelte:window onhashchange={() => (hash = location.hash)} />

{#if !live.ready || !live.seen}
	<div class="wait"><p>{failed || t('connecting')}</p></div>
{:else if tech && !(isMix(hash) && live.guest)}
	<Admin settings={hash === SETTINGS} />
{:else if !live.aux}
	<Welcome />
{:else}
	<div class={['app', { building, visit: live.guest }]}>
		<header>
			{#if live.guest}
				<button class="back" onclick={toTiles}><Icon name="back" size={20} /><span>{t('a_monitors')}</span></button>
				<div class="whose">{@render cue()}<strong class="clip">{live.aux.name}</strong><span class="soft clip">{live.aux.users.join(', ')}</span></div>
			{:else}
				<button class="plain aux" aria-label="{live.aux.name}, {t('more_aux')}" onclick={() => (change = 'aux')}><strong class="clip">{live.aux.name}</strong>{@render chevron()}</button>
				<button class="plain person" aria-label="{live.device?.person?.name}, {t('more_person')}" onclick={() => (change = 'person')}><span class="clip name">{live.device?.person?.name}</span><span class="face"><Icon name="person" size={22} /></span>{@render chevron()}</button>
			{/if}
			<span class="space"></span>
			{@render arrows()}
			<Glance onclick={() => (tab = 'out')} />
		</header>
		{#if banner}<p class="banner" role="status">{banner}</p>
		{:else if live.demo}<p class="soft demo">{t('demo')}</p>{/if}
		<main>
			{#if building}<Build onclose={() => (building = false)} />
			{:else if tab === 'mix'}<Mix bind:open bind:left onpan={(v) => ((visit = v), (tab = 'stage'))} />
			{:else if tab === 'stage'}<Stage bind:open {visit} onback={toFaders} />
			{:else if tab === 'presets'}<Presets bind:choosing={copying} onbuild={build} onsteps={() => (steps = true)} />
			{:else if tab === 'out'}<Output />
			{:else}<More onlock={() => ((locked = true), (tab = 'mix'))} />{/if}
		</main>
		<nav>
			{#if live.guest}<div class="side"><button class="back" onclick={toTiles}><Icon name="back" size={16} />{t('a_monitors')}</button></div>{/if}
			<div class="side">
				{#if live.guest}<div class="here">{@render cue()}<strong class="clip">{live.aux.name}</strong></div>
				{:else}<button class="plain here" aria-label="{live.aux.name}, {t('more_aux')}" onclick={() => (change = 'aux')}><strong class="clip">{live.aux.name}</strong></button>{/if}
			</div>
			<div class="side">{@render arrows()}</div>
			{#each TABS as [id, label, icon] (id)}
				{#if !(id === 'presets' && live.guest) && !(id === 'stage' && kind !== 'nx' && kind !== 'stereo')}
					<button class={{ active: tab === id }} aria-current={tab === id ? 'page' : undefined} onclick={() => (tab === id && (open = visit = null), (tab = id))}>
						<span class="pic">
							<svg viewBox="0 0 24 24" aria-hidden="true"><path d={id === 'stage' && kind === 'stereo' ? SIDES : icon} /></svg>
							{#if id === 'out' && live.master.gain !== null}<strong class={['volume', { gone: live.master.mute }]}>{live.master.mute ? t('out_muted') : `${dB(live.master.gain)} dB`}</strong>{/if}
						</span>
						{t((id === 'stage' && kind === 'stereo' ? 'tab_pan' : label) as TextKey)}
					</button>
				{/if}
			{/each}
		</nav>
	</div>

	{#if live.offer && live.presets.length && !offered}
		{const list = $derived(offers)}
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
							<span class="soft clip">{presetFrom(p)}</span>
							{#if p.note && p.kind !== 'auto'}<span class="soft clip">{p.note}</span>{/if}
						</span>
					</label>
				{/each}
			</div>
			<button class="main" disabled={!live.canRecall} onclick={() => (offered = picked)}><span class="clip">{t('load_this', { name: presetName(picked) })}</span></button>
			<button onclick={() => (live.offer = false)}>{t('keep_current')}</button>
			<button class="plain icon" disabled={!live.canEdit} onclick={build}><Icon name="build" />{t('start_build')}</button>
		</Sheet>
	{:else if live.offer && !live.presets.length && live.prefs.intro}
		<Sheet title={t('start_title')} onclose={() => (live.offer = false)}>
			<div class="choices">
				<button class="choice" disabled={!live.canEdit} onclick={build}><Icon name="build" size={28} /><span class="grow"><strong>{t('start_build')}</strong><span class="soft">{t('start_build_hint')}</span></span></button>
				<button class="choice" disabled={!live.canRecall} onclick={() => ((live.offer = false), (tab = 'presets'), (copying = true))}><Icon name="copy" size={28} /><span class="grow"><strong>{t('copy_title')}</strong><span class="soft">{t('start_copy_hint')}</span></span></button>
				<button class="choice" onclick={() => (live.offer = false)}><Icon name="sound" size={28} /><span class="grow"><strong>{t('keep_current')}</strong><span class="soft">{t('start_keep_hint')}</span></span></button>
			</div>
		</Sheet>
	{/if}
	{#if offered}<Preview preset={offered} aux={live.aux} onclose={() => (offered = null)} ondone={() => (live.offer = false)} />{/if}

	{#if change}
		<Sheet title={t(change === 'aux' ? 'which_aux' : 'who')} onclose={() => (change = null)}>
			{#if change === 'aux'}<AuxPick onpick={() => (change = null)} />{:else}<PersonPick />{/if}
		</Sheet>
	{/if}
	{#if steps}<Steps onclose={() => (steps = false)} />{/if}
	{#if !live.guest && !(live.offer && live.presets.length) && !offered && !building && !live.prefs.intro}<Intro onclose={() => live.setPrefs({ intro: true })} />{/if}

	{#if locked}
		<div class="lock" data-touch="none">
			<button class={{ holding }} onpointerdown={press} onpointerup={release} onpointerleave={release} onpointercancel={release} oncontextmenu={(e) => e.preventDefault()} onkeydown={(e) => e.key === 'Enter' && (locked = false)}>
				<Icon name="lock" size={28} /><strong>{t('locked')}</strong>{t('unlock')}
			</button>
		</div>
	{/if}
{/if}

{#if phone && showHome && live.ready && live.seen && !tech}<Home {phone} onclose={closeHome} />{/if}

{#if live.listening || live.listenOver}<div class="only" role="status" popover="manual" {@attach (n) => n.showPopover?.()}><Icon name="headphones" size={22} /><span class="clip">{live.listening ? t('listening_to', { name: live.listeningTo }) : t('listen_over')}</span></div>{/if}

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
	/* The way out of somebody's mix, on a phone in a line of its own. */
	header .back {
		flex: none;
		background: var(--raised);
	}
	.whose {
		/* Not 0: with that it would still fit into the full line of the way out. */
		flex: 1 1 40px;
		min-width: 0;
		display: flex;
		align-items: baseline;
		margin-left: 8px;
	}
	.whose strong {
		flex: none;
		max-width: calc(100% - 28px);
	}
	.cue {
		flex: none;
		align-self: center;
		margin-right: 8px;
		color: var(--ink);
	}
	.whose span {
		margin-left: 10px;
	}
	.visit .space {
		display: none;
	}
	@media (max-width: 600px) {
		header .back {
			flex: 1 0 100%;
			padding-left: 10px;
		}
		.visit header {
			flex-wrap: wrap;
			padding-top: max(6px, env(safe-area-inset-top));
		}
		.whose {
			margin-left: 0;
		}
	}
	.face {
		display: none;
	}
	/* On a phone the monitor matters more: people know who they are. */
	@media (max-width: 480px) {
		header {
			gap: 0;
		}
		.name,
		.person > :global(svg) {
			display: none;
		}
		header .arrow {
			width: 38px;
		}
		.face {
			display: block;
			flex: none;
		}
	}
	.arrow {
		flex: none;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		width: 40px;
		min-height: 44px;
		padding: 0;
		color: var(--ink);
	}
	.arrow:disabled {
		opacity: 0.25;
	}
	.side,
	.volume {
		display: none;
	}
	/* One thing at a time: no tabs, nothing to leave by accident. */
	.building header,
	.building nav {
		display: none;
	}
	.building main {
		padding-top: env(safe-area-inset-top);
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
	button.choice {
		text-align: left;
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
	/* Where nothing is to be touched, and over everything: this is why the rest is silent. */
	.only {
		position: fixed;
		z-index: 6;
		top: calc(6px + env(safe-area-inset-top));
		right: 10px;
		bottom: auto;
		left: 10px;
		width: calc(100% - 20px);
		max-width: 360px;
		height: 44px;
		margin: 0 auto;
		border: 0;
		padding: 0 16px;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 10px;
		border-radius: 22px;
		background: var(--ink);
		color: #15191e;
		font-weight: 600;
		pointer-events: none;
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
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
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
			grid-template: auto auto minmax(0, 1fr) / 88px minmax(0, 1fr);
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
		.side {
			display: flex;
		}
		nav .back {
			display: flex;
			align-items: center;
			justify-content: center;
			min-height: 44px;
			background: var(--raised);
			color: var(--ink);
			font-size: 15px;
			font-weight: 600;
		}
		nav .back :global(svg) {
			margin: 0 4px 0 -4px;
		}
		/* What the header says otherwise: whose mix this is, and how loud or muted. */
		nav .here {
			flex: 1;
			display: flex;
			align-items: center;
			justify-content: center;
			min-width: 0;
			min-height: 30px;
			padding: 0 4px;
			color: var(--ink);
			font-size: 15px;
			line-height: 30px;
			text-align: center;
		}
		.here .clip {
			display: block;
		}
		.here .cue {
			margin-right: 5px;
		}
		.pic {
			display: flex;
			align-items: center;
			justify-content: center;
		}
		.pic svg {
			margin: 0;
		}
		.volume {
			display: block;
			margin-left: 5px;
			color: var(--ink);
			white-space: nowrap;
		}
		.gone {
			color: var(--off);
		}
		nav .arrow {
			flex: 1;
			width: auto;
			min-height: 40px;
			color: var(--ink);
		}
		.building {
			grid-template-columns: 0 minmax(0, 1fr);
		}
	}
</style>

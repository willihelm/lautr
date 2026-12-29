<script lang="ts" module>
	interface Info {
		suggested_slots: Slot[]
		devices: Device[]
		online: { device: number; aux: Key | null }[]
		people: Person[]
		presets: Preset[]
		/** null: this server cannot do it */
		autostart: boolean | null
		/** Whether this server can be updated from here. */
		updates: boolean
		update: Release | null
		backup: BackupState
	}
	/** Kept for the way back from a mix, so that the tiles are complete at once. */
	let known: Info | null = null
</script>

<script lang="ts">
	import { onMount } from 'svelte'
	import Backup from '../lib/Backup.svelte'
	import Changes from '../lib/Changes.svelte'
	import Board from '../lib/Board.svelte'
	import { dB } from '../lib/fader.ts'
	import { PALETTE, isBus, layout } from '../lib/groups.ts'
	import { date, presetFrom, presetName, t, type TextKey } from '../lib/i18n.svelte.ts'
	import Icon from '../lib/Icon.svelte'
	import { api, live } from '../lib/live.svelte.ts'
	import Join from '../lib/Join.svelte'
	import Preview from '../lib/Preview.svelte'
	import { toTiles } from '../lib/route.ts'
	import Sheet from '../lib/Sheet.svelte'
	import Update, { isNew } from '../lib/Update.svelte'
	import type { Aux, BackupState, Config, Device, Key, Person, Preset, Release, Slot } from '../lib/types.ts'

	/** The tiles come first, `settings` is what lies behind them. */
	let { settings }: { settings: boolean } = $props()

	const TABS = [['general', 'a_general'], ['people', 'a_people'], ['places', 'a_places'], ['groups', 'a_groups']] as const
	let tab = $state<(typeof TABS)[number][0]>('general')
	let info = $state.raw(known)
	let pin = $state('')
	let newPin = $state('')
	let ask = $state<{ text: string; run: () => Promise<unknown> } | null>(null)
	let rename = $state<Person | null>(null)
	let newName = $state('')
	let loading = $state<Preset | null>(null)
	let target = $state<Aux | null>(null)
	/** Stays as it is while it is open, whatever the server finds meanwhile. */
	let update = $state.raw<Release | null>(null)
	let showNews = $state(false)

	const cfg = $derived(live.cfg)
	const mixes = $derived(live.auxes.filter((a) => a.mix))
	const inputs = $derived(Object.keys(live.tracks).filter((k) => k.startsWith('0.')).sort((a, b) => Number(a.slice(2)) - Number(b.slice(2))))
	const sources = $derived(
		[...inputs, ...Object.keys(live.tracks).filter((k) => /^[128]\./.test(k) && !live.auxes.some((a) => a.in_ear && a.key === k)).sort()],
	)
	/** Groups as a musician sees them, with every source in it. */
	const groups = $derived(
		layout({
			tracks: live.tracks, auxes: live.auxes, cfg, prefs: {}, aux: null,
			sends: Object.fromEntries(sources.map((k) => [k, { level: 0, on: false, pan: 0, width: 1 }])),
		}).groups,
	)
	const groupOf = $derived(new Map(groups.flatMap((g) => g.members.map((m) => [m, g.id]))))

	const load = () => live.try(async () => (info = known = await api<Info>('GET', 'admin')))
	$effect(() => {
		if (live.me.admin && info?.update && isNew(info.update)) update ??= info.update
	})
	async function check() {
		const r = await live.try(() => api<{ update: Release | null }>('POST', 'admin/update/check'))
		if (r?.update) update = r.update
		else if (r) live.say(t('a_newest'))
	}
	async function login(e: Event) {
		e.preventDefault()
		await live.try(() => api('POST', 'admin/login', { pin }))
		pin = ''
	}
	$effect(() => {
		if (live.me.admin) load()
	})
	onMount(() => {
		const timer = setInterval(() => live.me.admin && document.visibilityState === 'visible' && load(), 5000)
		return () => clearInterval(timer)
	})

	const save = (c: Partial<Config>) => live.try(() => api('PUT', 'admin/config', c))
	const saveGroups = (g: Partial<Config['groups']>) => save({ groups: { ...cfg.groups, ...g } })
	async function act(f: () => Promise<unknown>) {
		if (await live.try(f)) await load()
		ask = null
	}

	function place(aux: Key, vocal: Key, me: Key | null) {
		const rest = cfg.slots.filter((s) => s.aux !== aux)
		save({ slots: vocal ? [...rest, { aux, vocal, me }] : rest })
	}
	const text = (s: Slot) => `${live.name(s.aux)}: ${live.name(s.vocal)}, ${s.me ? live.name(s.me) : t('a_none')}`
	const news = $derived((info?.suggested_slots ?? []).filter((s) => !cfg.slots.some((c) => c.aux === s.aux && c.vocal === s.vocal && c.me === s.me)))
	const suggest = () => save({ slots: [...cfg.slots.filter((s) => !news.some((n) => n.aux === s.aux)), ...news] })

	function shift(id: string, by: number) {
		const o = groups.map((g) => g.id)
		const i = o.indexOf(id)
		const j = i + by
		if (j < 0 || j >= o.length) return
		;[o[i], o[j]] = [o[j], o[i]]
		saveGroups({ order: o })
	}
	function assign(k: Key, to: string) {
		if (to === 'hidden') return save({ hidden: [...new Set([...cfg.hidden, k])] })
		const a = { ...cfg.groups.assign }
		delete a[k]
		const color = `c${live.tracks[k].color_id}`
		if (to && to !== color) a[k] = to
		save({ hidden: cfg.hidden.filter((h) => h !== k), groups: { ...cfg.groups, assign: a } })
	}
	function addGroup() {
		saveGroups({ custom: [...cfg.groups.custom, { id: `x${Date.now().toString(36)}`, name: t('new_group'), color: PALETTE[0] }] })
	}
	const groupChoices = $derived([
		...groups.map((g) => ({ id: g.id, name: g.name })),
		...cfg.groups.custom.filter((c) => !groups.some((g) => g.id === c.id)).map((c) => ({ id: c.id, name: cfg.groups.names[c.id] ?? c.name })),
	])
	const auxOf = (d: Device) => info?.online.find((o) => o.device === d.id)
	const auxName = (k: Key | null | undefined) => (k ? live.name(k) : '')
</script>

{#snippet toggle(label: TextKey, hint: TextKey, on: boolean, set: (v: boolean) => void)}
	<label class="row card">
		<span class="grow"><strong>{t(label)}</strong><br /><span class="soft">{t(hint)}</span></span>
		<input type="checkbox" checked={on} onchange={(e) => set(e.currentTarget.checked)} />
	</label>
{/snippet}
{#snippet number(label: TextKey, hint: TextKey | null, value: number, min: number, max: number, step: number, set: (v: number) => void)}
	<label class="row card">
		<span class="grow"><strong>{t(label)}</strong>{#if hint}<br /><span class="soft">{t(hint)}</span>{/if}</span>
		<select class="num" value={String(value)} onchange={(e) => set(Number(e.currentTarget.value))}>
			{#each [...new Set([value, ...Array.from({ length: Math.round((max - min) / step) + 1 }, (_, i) => Math.round((max - i * step) * 10) / 10)])].sort((a, b) => b - a) as v (v)}
				<option value={String(v)}>{dB(v)} dB</option>
			{/each}
		</select>
	</label>
{/snippet}
{#snippet channelPick(value: Key | null, label: string, set: (k: Key) => void)}
	<select value={value ?? ''} aria-label={label} onchange={(e) => set(e.currentTarget.value)}>
		<option value="">{t('a_none')}</option>
		{#each inputs as k (k)}<option value={k}>{Number(k.slice(2)) + 1} {live.name(k)}</option>{/each}
	</select>
{/snippet}

{#if live.me.admin && !settings}
	<Board {mixes} devices={info?.devices ?? []} update={info?.update ?? null} onupdate={() => (update = info?.update ?? null)} />
{:else}
	<div class="page">
		{#if !live.me.admin}
			<form class="stack login" onsubmit={login}>
				<h1>{t('pin_title')}</h1>
				<input type="password" inputmode="numeric" autocomplete="current-password" bind:value={pin} placeholder={t('pin')} aria-label={t('pin')} />
				<button class="main" disabled={!pin}>{t('login')}</button>
				<button type="button" class="plain" onclick={() => (location.hash = '')}>{t('back')}</button>
			</form>
		{:else}
			<header class="row">
				<button class="icon" onclick={toTiles}><Icon name="back" size={20} /><span>{t('a_monitors')}</span></button>
				<h1 class="grow clip">{t('a_settings')}</h1>
			</header>
			<nav>
				{#each TABS as [id, label] (id)}<button class={{ main: tab === id }} onclick={() => (tab = id)}>{t(label)}</button>{/each}
			</nav>

			{#if tab === 'general'}
				<section class="stack">
					{@render toggle('a_lock_mix', 'a_lock_mix_hint', cfg.mix_locked, (v) => save({ mix_locked: v }))}
					{@render toggle('a_lock_recall', 'a_lock_recall_hint', cfg.recall_locked, (v) => save({ recall_locked: v }))}
				</section>
				<section class="stack">
					{@render toggle('a_cue', 'a_cue_hint', live.cue, (v) => live.setCue(v))}
				</section>
				<section class="stack">
					{@render number('a_step', null, cfg.step, 0.5, 3, 0.5, (step) => save({ step }))}
					{@render number('a_max', 'a_max_hint', cfg.max_level, -10, 10, 1, (max_level) => save({ max_level }))}
					{@render number('a_max_master', 'a_max_master_hint', cfg.max_master, -10, 10, 1, (max_master) => save({ max_master }))}
					{@render number('a_quiet', 'a_quiet_hint', cfg.quiet_default, -40, -5, 1, (quiet_default) => save({ quiet_default }))}
					{#if info && info.autostart !== null}{@render toggle('a_autostart', 'a_autostart_hint', info.autostart, (on) => act(() => api('PUT', 'admin/autostart', { on })))}{/if}
				</section>
				<section class="stack">
					<h2>{t('a_mix_auxes')}</h2>
					<p class="soft">{t('a_mix_auxes_hint')}</p>
					<div>
						{#each live.auxes as a (a.key)}
							<label class="row line"><span class="swatch" style:background={live.color(a.key)}></span><span class="grow">{a.name}</span><input type="checkbox" checked={a.mix} onchange={(e) => save({ hidden_auxes: e.currentTarget.checked ? cfg.hidden_auxes.filter((k) => k !== a.key) : [...cfg.hidden_auxes, a.key] })} /></label>
						{/each}
					</div>
				</section>
				{#if info}<Backup backup={info.backup} onchange={load} />{/if}
				<form class="stack section" onsubmit={(e) => (e.preventDefault(), act(async () => (await api('PUT', 'admin/pin', { pin: newPin }), (newPin = ''), live.say(t('saved')), true)))}>
					<h2>{t('a_new_pin')}</h2>
					<p class="soft">{t('a_new_pin_hint')}</p>
					<div class="row"><input type="password" autocomplete="new-password" bind:value={newPin} aria-label={t('a_new_pin')} minlength="4" maxlength="32" /><button disabled={newPin.length < 4}>{t('save')}</button></div>
				</form>
				<section class="stack">
					<h2>{t('a_updates')}</h2>
					<div class="row">
						<span class="grow">{t('a_version', { version: live.server })}</span>
						{#if info?.update}<button class="main" onclick={() => (update = info?.update ?? null)}>{t('u_button', { version: info.update.version })}</button>
						{:else if info?.updates}<button onclick={check}>{t('a_check')}</button>{/if}
					</div>
					{#if __CHANGELOG__.length}<button onclick={() => (showNews = true)}>{t('a_news')}</button>{/if}
				</section>
				<section><button onclick={() => live.try(() => api('POST', 'admin/logout'))}>{t('logout')}</button></section>
			{:else if tab === 'places'}
				<section class="stack">
					<p class="soft">{t('a_places_hint')}</p>
					{#if news.length}
						<div class="card stack">
							<p>{t('a_suggest_hint')}</p>
							<p class="soft">{#each news as s (s.aux)}{text(s)}<br />{/each}</p>
							<button class="main" onclick={suggest}>{t('a_suggest')}</button>
						</div>
					{/if}
					<div class="places">
						<strong></strong><strong>{t('a_vocal')}</strong><strong>{t('a_me')}</strong>
						{#each mixes as a (a.key)}
							{const s = $derived(cfg.slots.find((x) => x.aux === a.key))}
							<span class="clip">{a.name}</span>
							{@render channelPick(s?.vocal ?? null, `${a.name}: ${t('a_vocal')}`, (k) => place(a.key, k, s?.me ?? null))}
							{#if s}{@render channelPick(s.me, `${a.name}: ${t('a_me')}`, (k) => place(a.key, s.vocal, k || null))}{:else}<span></span>{/if}
						{/each}
					</div>
				</section>
			{:else if tab === 'groups'}
				<section class="stack">
					<p class="soft">{t('a_groups_hint')}</p>
					<div>
						{#each groups as g, i (g.id)}
							<div class="row line">
								<span class="swatch" style:background={g.color}></span>
								<input value={g.name} aria-label={t('group_name')} maxlength="24" onchange={(e) => saveGroups({ names: { ...cfg.groups.names, [g.id]: e.currentTarget.value.trim() || g.name } })} />
								<button class="arrow" disabled={i === 0} aria-label={t('a_up', { name: g.name })} onclick={() => shift(g.id, -1)}>↑</button>
								<button class="arrow" disabled={i === groups.length - 1} aria-label={t('a_down', { name: g.name })} onclick={() => shift(g.id, 1)}>↓</button>
							</div>
						{/each}
					</div>
					<button onclick={addGroup}>{t('new_group')}</button>
				</section>
				<section class="stack">
					<h2>{t('members')}</h2>
					<div>
						{#each sources as k (k)}
							<div class="row line">
								<span class="swatch" style:background={live.color(k)}></span>
								<span class="grow clip">{live.name(k)}</span>
								{#if isBus(k)}<span class="soft">{t('sum')}</span>{/if}
								<select class="wide" aria-label="{t('a_group')}: {live.name(k)}" value={cfg.hidden.includes(k) ? 'hidden' : (cfg.groups.assign[k] ?? groupOf.get(k) ?? '')} onchange={(e) => assign(k, e.currentTarget.value)}>
									<option value="">{t('a_by_color')}</option>
									{#each groupChoices as g (g.id)}<option value={g.id}>{g.name}</option>{/each}
									<option value="hidden">{t('a_hidden')}</option>
								</select>
							</div>
						{/each}
					</div>
				</section>
			{:else}
				<section class="stack">
					<h2>{t('a_join')}</h2>
					<p class="soft">{t('a_join_hint')}</p>
					<Join all />
				</section>
				<section class="stack">
					<h2>{t('a_people')}</h2>
					<div>
						{#each info?.people ?? [] as p (p.id)}
							<div class="row line">
								<button class="plain grow left" onclick={() => ((rename = p), (newName = p.name))}>{p.name}</button>
								<button class="danger" onclick={() => (ask = { text: t('a_forget_ask', { name: p.name }), run: () => api('DELETE', `admin/people/${p.id}`) })}>{t('a_forget')}</button>
							</div>
						{/each}
					</div>
				</section>
				<section class="stack">
					<h2>{t('a_devices')}</h2>
					<div>
						{#each info?.devices ?? [] as d (d.id)}
							<div class="row line">
								<span class="grow clip"><strong>{d.person?.name ?? t('admin')}</strong> <span class="soft">{d.label}, {auxOf(d) ? auxName(auxOf(d)?.aux) || t('a_online') : date(d.last_seen)}</span></span>
								<label class="row soft">{t('a_lock_device')}<input type="checkbox" checked={d.locked} onchange={(e) => act(() => api('PUT', `admin/devices/${d.id}`, { locked: e.currentTarget.checked }))} /></label>
								<button class="danger" onclick={() => (ask = { text: t('a_forget_device'), run: () => api('DELETE', `admin/devices/${d.id}`) })}>{t('a_forget')}</button>
							</div>
						{/each}
					</div>
				</section>
				<section class="stack">
					<h2>{t('a_all_mixes')}</h2>
					<div>
						{#each info?.presets ?? [] as p (p.id)}
							<div class="row line">
								<span class="grow clip"><strong>{p.person}</strong> {presetName(p)} <span class="soft">{presetFrom(p)}</span></span>
								<button onclick={() => ((loading = p), (target = null))}>{t('load')}</button>
							</div>
						{/each}
					</div>
				</section>
			{/if}
		{/if}
	</div>
{/if}

{#if update && live.me.admin}<Update {update} onclose={() => (update = null)} />{/if}
{#if showNews}<Sheet title={t('a_news')} onclose={() => (showNews = false)}><Changes changes={__CHANGELOG__} /></Sheet>{/if}
{#if ask}
	{const a = $derived(ask)}
	<Sheet title={t('a_forget')} onclose={() => (ask = null)}>
		<p>{a.text}</p>
		<button class="danger" onclick={() => act(a.run)}>{t('a_forget')}</button>
		<button class="plain" onclick={() => (ask = null)}>{t('cancel')}</button>
	</Sheet>
{/if}
{#if rename}
	{const p = $derived(rename)}
	<Sheet title={t('rename')} onclose={() => (rename = null)}>
		<input bind:value={newName} maxlength="40" aria-label={t('your_name')} />
		<button class="main" disabled={!newName.trim()} onclick={() => act(async () => (await api('PUT', `admin/people/${p.id}`, { name: newName }), (rename = null), true))}>{t('save')}</button>
	</Sheet>
{/if}
{#if loading && !target}
	<Sheet title={t('load')} onclose={() => (loading = null)}>
		{#each mixes as a (a.key)}<button class="row left" onclick={() => (target = a)}><span class="swatch" style:background={live.color(a.key)}></span><span class="grow">{a.name}</span><span class="soft">{a.users.join(', ')}</span></button>{/each}
	</Sheet>
{:else if loading && target}
	<Preview preset={loading} aux={target} onclose={() => (loading = target = null)} />
{/if}

<style>
	.page {
		padding-top: max(20px, calc(env(safe-area-inset-top) + 12px));
	}
	.page > :global(*) {
		max-width: 760px;
	}
	.login {
		max-width: 360px !important;
		padding-top: 15vh;
	}
	nav {
		display: flex;
		gap: 6px;
		margin-top: 16px;
		overflow-x: auto;
		scrollbar-width: none;
	}
	nav button {
		flex: none;
		padding: 0 12px;
	}
	section,
	.section {
		margin-top: 24px;
	}
	.card {
		background: var(--panel);
		border-radius: 10px;
		padding: 12px 14px;
	}
	.line {
		min-height: 56px;
		border-bottom: 1px solid var(--raised);
	}
	.line button {
		min-height: 42px;
	}
	.left {
		text-align: left;
	}
	.num {
		width: 120px;
	}
	.wide {
		width: 46%;
	}
	.arrow {
		padding: 0;
		width: 44px;
		flex: none;
	}
	.places {
		display: grid;
		grid-template-columns: minmax(70px, 0.7fr) minmax(0, 1fr) minmax(0, 1fr);
		gap: 8px;
		align-items: center;
	}
</style>

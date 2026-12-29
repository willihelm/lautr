<script lang="ts">
	import { lang, setLang, t } from '../lib/i18n.svelte.ts'
	import { live } from '../lib/live.svelte.ts'
	import { PALETTE, isBus, resolve } from '../lib/groups.ts'
	import { wanted } from '../lib/home.ts'
	import Icon, { type IconName } from '../lib/Icon.svelte'
	import Intro from '../lib/Intro.svelte'
	import Join from '../lib/Join.svelte'
	import { TILES } from '../lib/route.ts'
	import Sheet from '../lib/Sheet.svelte'
	import type { Key, OwnGroup } from '../lib/types.ts'

	let { onlock }: { onlock: () => void } = $props()
	let sheet = $state<'channels' | 'share' | null>(null)
	let intro = $state(false)
	let group = $state<OwnGroup | null>(null)

	const hidden = $derived(new Set((live.prefs.hidden ?? []).map((r) => resolve(r, live.tracks))))
	const refs = (keys: Key[]) => keys.map((key) => ({ key, name: live.name(key) }))
	function toggle(k: Key, show: boolean) {
		const rest = (live.prefs.hidden ?? []).filter((r) => resolve(r, live.tracks) !== k)
		live.setPrefs({ hidden: show ? rest : [...rest, ...refs([k])] })
	}

	/** Link DCAs of the desk with the channels of this mix. */
	const links = $derived(
		Object.keys(live.tracks)
			.filter((k) => k.startsWith('12.'))
			.map((k) => ({ key: k, members: live.layout.all.filter((m) => (live.tracks[m].links >> Number(k.slice(3))) & 1) }))
			.filter((l) => l.members.length > 1),
	)
	const newGroup = (name = '', color = PALETTE[0], members: Key[] = []) => (group = { id: `p${Date.now().toString(36)}`, name, color, members: refs(members) })
	const inGroup = $derived(new Set(group?.members.map((r) => resolve(r, live.tracks))))
	function member(k: Key, on: boolean) {
		if (!group) return
		const rest = group.members.filter((r) => resolve(r, live.tracks) !== k)
		group = { ...group, members: on ? [...rest, ...refs([k])] : rest }
	}
	function saveGroup() {
		const g = $state.snapshot(group)
		if (!g) return
		const list = live.prefs.groups ?? []
		live.setPrefs({ groups: list.some((x) => x.id === g.id) ? list.map((x) => (x.id === g.id ? g : x)) : [...list, g] })
		group = null
	}
	function language(l: 'de' | 'en') {
		setLang(l)
		live.setPrefs({ lang: l })
	}
</script>

{#snippet channels(on: (k: Key) => boolean, set: (k: Key, v: boolean) => void)}
	{#each live.layout.all as k (k)}
		<label class="row line"><span class="swatch" style:background={live.color(k)}></span><span class="grow clip">{live.name(k)}</span>{#if isBus(k)}<span class="soft">{t('sum')}</span>{/if}<input type="checkbox" checked={on(k)} onchange={(e) => set(k, e.currentTarget.checked)} /></label>
	{/each}
{/snippet}

{#snippet item(icon: IconName, title: string, sub: string, run: () => void)}
	<button class="item" onclick={run}>
		<Icon name={icon} />
		<span class="grow"><strong class="clip">{title}</strong><span class="soft">{sub}</span></span>
		<span class="soft"><Icon name="next" size={20} /></span>
	</button>
{/snippet}

<div class="page">
	<div class="list">
		{@render item('lock', t('lock_screen'), t('lock_screen_hint'), onlock)}
		{#if !live.guest}
			{@render item('headphones', t('more_aux'), t('more_aux_hint', { aux: live.aux?.name ?? '' }), () => live.leave())}
			{@render item('person', t('more_person'), t('more_person_hint', { name: live.device?.person?.name ?? '' }), () => live.try(() => live.setPerson(null)))}
			{@render item('hide', t('more_channels'), hidden.size ? t('more_channels_count', { n: hidden.size }) : t('more_channels_hint'), () => (sheet = 'channels'))}
		{/if}
		{#if !live.guest && wanted()}{@render item('home', t('home'), t('home_hint'), () => (live.home = true))}{/if}
		{@render item('qr', t('share'), t('share_hint'), () => (sheet = 'share'))}
		{#if live.aux?.kind !== 'mono'}
			<label class="item">
				<Icon name="front" />
				<span class="grow"><strong>{t('depth')}</strong><span class="soft">{t('depth_hint')}</span></span>
				<input type="checkbox" checked={live.prefs.depth !== false} onchange={(e) => live.setPrefs({ depth: e.currentTarget.checked })} />
			</label>
		{/if}
		{@render item('help', t('intro'), t('intro_hint'), () => (intro = true))}
	</div>

	{#if !live.guest}
		<section class="stack">
			<div>
				<h2>{t('more_groups')}</h2>
				<p class="soft">{t('more_groups_hint')}</p>
			</div>
			{#each live.prefs.groups ?? [] as g (g.id)}
				<button class="row own" onclick={() => (group = g)}><span class="swatch" style:background={g.color}></span><span class="grow clip">{g.name}</span><span class="soft">{t('group_count', { n: g.members.length })}</span><Icon name="edit" size={20} /></button>
			{/each}
			<button class="icon" onclick={() => newGroup()}><Icon name="plus" />{t('new_group')}</button>
		</section>
	{/if}

	<section class="stack">
		<h2>{t('language')}</h2>
		<div class="row">
			<button class={['grow', { main: lang.now === 'de' }]} onclick={() => language('de')}>Deutsch</button>
			<button class={['grow', { main: lang.now === 'en' }]} onclick={() => language('en')}>English</button>
		</div>
	</section>
	{#if !live.guest}<section><button class="plain icon admin" onclick={() => (location.hash = TILES)}><Icon name="tools" size={20} />{t('admin_link')}</button></section>{/if}
</div>

{#if intro}<Intro onclose={() => (intro = false)} />{/if}
{#if sheet === 'share'}
	<Sheet title={t('share')} onclose={() => (sheet = null)}><Join /></Sheet>
{:else if sheet === 'channels'}
	<Sheet title={t('more_channels')} onclose={() => (sheet = null)}>
		<p class="soft">{t('more_channels_hint')}</p>
		<div>{@render channels((k) => !hidden.has(k), toggle)}</div>
	</Sheet>
{/if}
{#if group}
	{const g = $derived(group)}
	{const known = $derived(live.prefs.groups?.some((x) => x.id === g.id))}
	<Sheet title={g.name || t('new_group')} color={g.color} onclose={() => (group = null)}>
		{#if !known && links.length}
			<p class="soft">{t('from_desk')}</p>
			<div class="chips">
				{#each links as l (l.key)}<button onclick={() => newGroup(live.name(l.key), live.color(l.key), l.members)}><span class="swatch" style:background={live.color(l.key)}></span>{live.name(l.key)}</button>{/each}
			</div>
		{/if}
		<input value={g.name} maxlength="24" placeholder={t('group_name')} aria-label={t('group_name')} oninput={(e) => (group = { ...g, name: e.currentTarget.value })} />
		<!-- A color from the desk stays until another one is chosen, then none of these is pressed. -->
		<div class="palette" role="group" aria-label={t('group_color')}>
			{#each PALETTE as c, i (c)}<button style:background={c} aria-label="{t('group_color')} {i + 1}" aria-pressed={c === g.color} onclick={() => (group = { ...g, color: c })}></button>{/each}
		</div>
		<div>{@render channels((k) => inGroup.has(k), member)}</div>
		<div class="row foot">
			{#if known}<button class="danger" onclick={() => (live.setPrefs({ groups: live.prefs.groups?.filter((x) => x.id !== g.id) }), (group = null))}>{t('delete')}</button>{/if}
			<button class="main grow" disabled={!g.name.trim() || !g.members.length} onclick={saveGroup}>{t('save')}</button>
		</div>
	</Sheet>
{/if}

<style>
	.list {
		display: grid;
		border-radius: 12px;
		overflow: hidden;
		background: var(--panel);
	}
	.item {
		display: flex;
		align-items: center;
		gap: 14px;
		min-height: 68px;
		padding: 10px 12px 10px 16px;
		border-radius: 0;
		background: none;
		text-align: left;
	}
	.item + .item {
		border-top: 1px solid var(--raised);
	}
	.item .grow {
		display: grid;
	}
	.item .grow .soft {
		font-size: 15px;
		line-height: 1.25;
	}
	.admin {
		justify-content: flex-start;
	}
	section {
		margin-top: 32px;
	}
	.own {
		text-align: left;
	}
	.line {
		min-height: 46px;
		border-bottom: 1px solid var(--raised);
	}
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.chips button {
		display: flex;
		align-items: center;
		gap: 7px;
		min-height: 40px;
		padding: 0 12px;
	}
	.palette {
		display: grid;
		grid-template-columns: repeat(6, 1fr);
		gap: 8px;
	}
	.palette button {
		padding: 0;
	}
	.palette button[aria-pressed='true'] {
		box-shadow: 0 0 0 2px var(--panel), 0 0 0 4px var(--ink);
	}
	.foot {
		position: sticky;
		bottom: 0;
		padding: 10px 0;
		background: var(--panel);
	}
</style>

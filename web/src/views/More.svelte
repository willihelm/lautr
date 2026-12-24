<script lang="ts">
	import { lang, setLang, t } from '../lib/i18n.svelte.ts'
	import { live } from '../lib/live.svelte.ts'
	import { resolve } from '../lib/groups.ts'
	import Intro from '../lib/Intro.svelte'
	import Sheet from '../lib/Sheet.svelte'
	import type { Key, OwnGroup } from '../lib/types.ts'

	let { onlock }: { onlock: () => void } = $props()
	let sheet = $state<'channels' | null>(null)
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
	const newGroup = (name = '', color = '#dfe5ea', members: Key[] = []) => (group = { id: `p${Date.now().toString(36)}`, name, color, members: refs(members) })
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
		<label class="row line"><span class="swatch" style:background={live.color(k)}></span><span class="grow clip">{live.name(k)}</span><input type="checkbox" checked={on(k)} onchange={(e) => set(k, e.currentTarget.checked)} /></label>
	{/each}
{/snippet}

<div class="page">
	<div class="stack">
		<button onclick={onlock}>{t('lock_screen')}</button>
		<button onclick={() => live.leave()}>{t('more_aux')}</button>
		{#if !live.guest}
			<button onclick={() => live.try(() => live.setPerson(null))}>{t('more_person')}</button>
			<button onclick={() => (sheet = 'channels')}>{t('more_channels')}</button>
		{/if}
		<button onclick={() => (intro = true)}>{t('intro')}</button>
	</div>

	{#if !live.guest}
		<section class="stack">
			<div>
				<h2>{t('more_groups')}</h2>
				<p class="soft">{t('more_groups_hint')}</p>
			</div>
			{#each live.prefs.groups ?? [] as g (g.id)}
				<button class="row own" onclick={() => (group = g)}><span class="swatch" style:background={g.color}></span><span class="grow clip">{g.name}</span><span class="soft">{g.members.length}</span></button>
			{/each}
			<button onclick={() => newGroup()}>{t('new_group')}</button>
		</section>
	{/if}

	<section class="stack">
		<h2>{t('language')}</h2>
		<div class="row">
			<button class={['grow', { main: lang.now === 'de' }]} onclick={() => language('de')}>Deutsch</button>
			<button class={['grow', { main: lang.now === 'en' }]} onclick={() => language('en')}>English</button>
		</div>
	</section>
	<section><button class="plain" onclick={() => (location.hash = '#/admin')}>{t('admin')}</button></section>
</div>

{#if intro}<Intro onclose={() => (intro = false)} />{/if}
{#if sheet === 'channels'}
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
		<div class="row">
			<input class="color" type="color" value={g.color} aria-label="Farbe" onchange={(e) => (group = { ...g, color: e.currentTarget.value })} />
			<input value={g.name} maxlength="24" placeholder={t('group_name')} aria-label={t('group_name')} oninput={(e) => (group = { ...g, name: e.currentTarget.value })} />
		</div>
		<div>{@render channels((k) => inGroup.has(k), member)}</div>
		<div class="row foot">
			{#if known}<button class="danger" onclick={() => (live.setPrefs({ groups: live.prefs.groups?.filter((x) => x.id !== g.id) }), (group = null))}>{t('delete')}</button>{/if}
			<button class="main grow" disabled={!g.name.trim() || !g.members.length} onclick={saveGroup}>{t('save')}</button>
		</div>
	</Sheet>
{/if}

<style>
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
	.color {
		flex: 0 0 56px;
		width: 56px !important;
		padding: 4px !important;
	}
	.foot {
		position: sticky;
		bottom: 0;
		padding: 10px 0;
		background: var(--panel);
	}
</style>

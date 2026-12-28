<script lang="ts">
	import { untrack } from 'svelte'
	import { enter, leaveOut, parts, silence, type Part } from '../lib/build.ts'
	import { dB } from '../lib/fader.ts'
	import FindMe from '../lib/FindMe.svelte'
	import { myId } from '../lib/groups.ts'
	import { hold } from '../lib/hold.ts'
	import Icon from '../lib/Icon.svelte'
	import { t } from '../lib/i18n.svelte.ts'
	import { api, live } from '../lib/live.svelte.ts'
	import Meter from '../lib/Meter.svelte'
	import { makeDot, placeText } from '../lib/pan.ts'
	import Ring from '../lib/Ring.svelte'
	import Strip from '../lib/Strip.svelte'

	/** A mix from silence: one source after the other comes in quietly and is pulled closer until it is right. */
	let { onclose }: { onclose: () => void } = $props()

	const own = $derived(myId(live.layout))
	let phase = $state<'me' | 'ready' | 'parts' | 'save'>(untrack(() => (myId(live.layout) || live.prefs.mine === null ? 'ready' : 'me')))
	let list = $state.raw<Part[]>([])
	/** Not in the mix so far: offered at the end. */
	let rest = $state.raw<Part[]>([])
	let at = $state(0)
	/** The way back: the last step before we started. */
	let before: number | null = null
	let name = $state('')
	let busy = $state(false)

	const kind = $derived(live.aux?.kind)
	const part = $derived(phase === 'parts' ? list[at] : null)
	const dots = $derived(list.slice(0, at + 1).map((p) => makeDot(p.id, p.name, p.color, p.srcs)).filter((d) => d.on || d.id === part?.id))
	const now = $derived(part && makeDot(part.id, part.name, part.color, part.srcs))
	const signal = $derived(part ? live.meter(part.srcs) : null)

	// Another scene: all levels are others now, there is nothing left of what was built.
	let scene: number | null = null
	$effect(() => {
		const now = live.scene
		if (scene === null || now === scene) return
		live.say(t('build_broken'), { bad: true })
		onclose()
	})

	function start() {
		before = live.undoStep?.id ?? null
		scene = live.scene
		;({ list, rest } = parts(live.layout, live.sends, { name: t('me'), color: live.layout.myGroup?.color ?? (own ? live.color(own) : '') }))
		live.set(silence(list, live.sends))
		phase = 'parts'
		visit(0)
	}
	function visit(n: number) {
		if (n >= list.length) return void (phase = 'save')
		at = n
		const p = list[n]
		if (p.visited) return
		list = list.map((x) => (x === p ? { ...p, visited: true } : x))
		live.set(enter(p, Math.min(live.cfg.quiet_default, live.cfg.max_level)))
	}
	function add(p: Part) {
		rest = rest.filter((x) => x !== p)
		list = [...list, p]
		phase = 'parts'
		visit(list.length - 1)
	}
	function skip() {
		if (part) live.set(leaveOut(part))
		visit(at + 1)
	}
	function cancel() {
		// Only if something has happened. The way forward stays open, too.
		if (list.length && live.jump(before)) live.say(t('build_undone'))
		onclose()
	}
	async function save(e: Event) {
		e.preventDefault()
		busy = true
		const ok = await live.try(() => api('POST', 'presets', { aux: live.auxKey, name, note: '' }))
		busy = false
		if (!ok) return
		live.say(t('saved'))
		onclose()
		await live.try(() => live.loadPresets())
	}
</script>

<div class="builder">
	<div class="top">
		{#if phase === 'parts'}
			<ol class="way" aria-label={t('intro_step', { n: at + 1, of: list.length })}>
				{#each list as p, i (p.id)}<li class={{ done: i < at, now: i === at }} style:--c={p.color}></li>{/each}
			</ol>
		{:else}<span></span>{/if}
		<button class="plain" onclick={cancel}>{t('cancel')}</button>
	</div>

	{#if phase === 'me'}
		<div class="page">
			<div class="stack">
				<h1>{t('find_title')}</h1>
				<FindMe onpick={() => (phase = 'ready')} />
			</div>
		</div>
	{:else if phase === 'ready'}
		<div class="page">
			<div class="stack">
				<h1>{t('build_title')}</h1>
				<p>{t(own ? 'build_text' : 'build_text_none')}</p>
				<p class="soft">{t('build_safe')}</p>
				<button class="main" disabled={!live.canEdit || !live.layout.groups.length} onclick={start}>{t('build_start')}</button>
			</div>
		</div>
	{:else if phase === 'save'}
		<div class="page">
			<form class="stack" onsubmit={save}>
				<h1>{t('build_done')}</h1>
				<p>{t('build_done_text')}</p>
				<input bind:value={name} placeholder={t('save_name')} aria-label={t('save_name')} maxlength="40" />
				<button class="main icon" disabled={busy || !name.trim() || !live.desk.connected}><Icon name="plus" />{t('save')}</button>
				<div class="two">
					<button type="button" onclick={() => ((phase = 'parts'), visit(list.length - 1))}>{t('back')}</button>
					<button type="button" onclick={onclose}>{t('build_no_save')}</button>
				</div>
			</form>
			{#if rest.length}
				<section class="stack">
					<div>
						<h2>{t('build_rest')}</h2>
						<p class="soft">{t('build_rest_hint')}</p>
					</div>
					<div class="chips">
						{#each rest as p (p.id)}<button disabled={!live.canEdit} onclick={() => add(p)}><span class="swatch" style:background={p.color}></span>{p.name}<Icon name="plus" size={18} /></button>{/each}
					</div>
				</section>
			{/if}
		</div>
	{:else if part && now}
		<div class="head">
			<h1><span class="swatch" style:background={part.color}></span><span class="clip">{part.name}</span></h1>
			<strong>{now.on ? `${dB(now.level)} dB` : t('muted_value')}</strong>
			<p class="soft">{t(part.mine ? 'build_me' : kind === 'mono' ? 'build_other_mono' : 'build_other')}</p>
			<span class="soft">{now.on && kind !== 'mono' ? placeText(now.angle) : ''}</span>
			{#if signal !== null}<div class="signal"><Meter db={signal} flat /></div>{/if}
		</div>
		<div class="space">
			{#if kind === 'mono'}
				<div class="fader"><Strip name={part.name} color={part.color} level={now.level} on={now.on} srcs={part.srcs} group={part.srcs.length > 1} onpan={() => {}} /></div>
			{:else}
				<Ring items={dots} label={t('build_title')} depth half={kind !== 'nx'} focus={part.id} selected={part.id} onenter={() => {}} onselect={() => {}} />
			{/if}
		</div>
		<div class="buttons">
			{#if kind !== 'mono'}
				<button disabled={!live.canEdit} aria-label={t('less_of', { name: part.name })} {@attach hold(() => live.minus(part.srcs))}><Icon name="minus" size={30} /></button>
				<button disabled={!live.canEdit} aria-label={t('more_of', { name: part.name })} {@attach hold((held) => live.plus(part.srcs, held))}><Icon name="plus" size={30} /></button>
			{/if}
			{#if at}<button class="small" onclick={() => visit(at - 1)}>{t('back')}</button>{/if}
			{#if !part.mine}<button class="small" disabled={!live.canEdit} onclick={skip}>{t('build_skip')}</button>{/if}
			<button class="main small" disabled={!live.canEdit} onclick={() => visit(at + 1)}>{t(at < list.length - 1 ? 'intro_next' : 'done')}</button>
		</div>
	{/if}
</div>

<style>
	.builder {
		flex: 1;
		min-height: 0;
		display: flex;
		flex-direction: column;
		padding-bottom: env(safe-area-inset-bottom);
	}
	.page {
		width: 100%;
	}
	section {
		margin-top: 32px;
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
		padding: 0 12px;
	}
	.top {
		flex: none;
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: center;
		gap: 8px;
		padding: 0 6px 0 16px;
	}
	.way {
		display: flex;
		list-style: none;
		padding: 0;
	}
	.way li {
		flex: 1;
		height: 6px;
		margin-right: 4px;
		border-radius: 3px;
		background: var(--raised);
	}
	.way .done {
		background: var(--c);
	}
	.way .now {
		background: var(--c);
		box-shadow: 0 0 0 2px var(--ground), 0 0 0 4px var(--ink);
	}
	.head {
		flex: none;
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: center;
		gap: 2px 12px;
		width: 100%;
		max-width: 760px;
		margin: 0 auto;
		padding: 4px 16px 0;
	}
	h1 {
		display: flex;
		align-items: center;
	}
	h1 .swatch {
		margin-right: 10px;
	}
	.head strong {
		font-size: 24px;
		text-align: right;
	}
	.head span.soft {
		text-align: right;
	}
	.signal {
		grid-column: 1 / 3;
		height: 6px;
		margin-top: 4px;
	}
	.space {
		flex: 1;
		min-height: 0;
		position: relative;
		margin: 6px 0;
	}
	.space > :global(svg) {
		position: absolute;
		inset: 0;
		margin: auto;
		max-width: 760px;
	}
	.fader {
		--strip: 150px;
		display: flex;
		justify-content: center;
		height: 100%;
	}
	.buttons {
		flex: none;
		display: flex;
		flex-wrap: wrap;
		width: 100%;
		max-width: 760px;
		margin: 0 auto;
		padding: 0 5px 8px;
	}
	.buttons button {
		flex: 1 0 40%;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		min-height: 66px;
		margin: 3px;
		padding: 0 8px;
	}
	.buttons .small {
		flex: 1 0 20%;
		min-height: 54px;
	}
	.two {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 10px;
	}
	@media (max-height: 480px) and (orientation: landscape) {
		.builder {
			display: grid;
			grid-template: auto auto minmax(0, 1fr) / minmax(0, 1fr) minmax(0, 1fr);
			grid-template-areas: 'top top' 'space head' 'space buttons';
		}
		.top {
			grid-area: top;
		}
		.page {
			grid-column: 1 / 3;
			grid-row: 2 / 4;
		}
		.head {
			grid-area: head;
		}
		.space {
			grid-area: space;
			margin: 0;
		}
		.buttons {
			grid-area: buttons;
			align-content: end;
		}
	}
</style>

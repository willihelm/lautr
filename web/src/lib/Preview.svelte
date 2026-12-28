<script lang="ts">
	import { untrack } from 'svelte'
	import { dB } from './fader.ts'
	import { myKeys } from './groups.ts'
	import { t } from './i18n.svelte.ts'
	import { api, live } from './live.svelte.ts'
	import Sheet from './Sheet.svelte'
	import type { Aux, Copy, Key, Plan, PlanRow, Preset, Send } from './types.ts'

	let { preset, copy, aux, onclose, ondone }: { preset?: Preset; copy?: Copy; aux: Aux; onclose: () => void; ondone?: () => void } = $props()
	const title = $derived(copy ? copy.title : preset?.kind === 'auto' ? t('last_state') : preset?.name ?? '')
	const from = $derived(copy ? copy.from : { preset: preset?.id })
	// As it was when the preview opened: the layout is a new one with every fader that moves.
	const own = untrack(() => myKeys(live.layout))

	let plan = $state.raw<Plan | null>(null)
	let manual = $state.raw<Record<Key, Key | null>>({})
	let busy = $state(false)
	let all = $state(false)

	$effect(() => {
		const body = { aux: aux.key, ...from, manual, own }
		live.try(() => api<Plan>('POST', 'preview', body)).then((p) => (p ? (plan = p) : onclose()))
	})

	const same = (a: Send, b: Send) => (!a.on && !b.on) || (a.on === b.on && Math.abs(a.level - b.level) < 0.1 && Math.abs(a.pan - b.pan) < 0.1)
	const changes = $derived(plan?.rows.filter((r) => !same(r.from, r.to)) ?? [])
	const numbered = $derived(plan?.rows.filter((r) => r.via === 'number' && (r.to.on || r.from.on)) ?? [])
	const special = $derived(plan?.rows.filter((r) => r.via === 'quiet' || (r.via === 'swap' && r.to.on)) ?? [])
	/** Sources of the stored mix the musician placed by hand or should have a look at. */
	const open = $derived.by(() => {
		const list = new Map<Key, { name: string; at: Key | null }>()
		for (const s of plan?.unplaced ?? []) list.set(s.key, { name: s.name, at: null })
		for (const r of [...numbered, ...(plan?.rows.filter((r) => r.via === 'manual') ?? [])]) if (r.source) list.set(r.source, { name: r.saved ?? '', at: r.key })
		for (const [k, at] of Object.entries(manual)) if (at === null) list.set(k, { name: names[k] ?? k, at: null })
		return [...list]
	})
	let names: Record<Key, string> = {}
	function assign(source: Key, name: string, at: string) {
		names[source] = name
		manual = { ...manual, [source]: at || null }
	}
	const unused = $derived(live.layout.all.filter((k) => !plan?.rows.some((r) => r.key === k)))
	const choices = $derived(plan ? [...new Set([...plan.untouched, ...plan.rows.filter((r) => r.via === 'number' || r.via === 'manual').map((r) => r.key), ...unused])] : [])

	const show = (s: Send) => (s.on ? dB(s.level) : t('muted_value'))
	const why = (r: PlanRow) => (r.via === 'quiet' ? t('via_quiet') : t('via_swap', { name: r.saved ?? '' }))

	async function apply() {
		const n = changes.length
		busy = true
		live.ownRecall()
		const r = await live.try(() => api<{ changed: number; failed: Key[] }>('POST', 'recall', { aux: aux.key, ...from, manual, own }))
		busy = false
		if (!r) return
		live.undoable = aux.key
		const action = { label: t('undo'), run: () => live.undo(aux.key) }
		if (r.failed.length) live.say(t('apply_failed', { n: r.failed.length, names: r.failed.map(live.name).join(', ') }), { bad: true, action })
		else live.say(t('applied', { n }), { action })
		onclose()
		ondone?.()
	}
</script>

<Sheet title={t('preview_title', { name: title, aux: aux.name })} {onclose}>
	{#if !plan}
		<p class="soft">…</p>
	{:else}
		{#if plan.moved}<p>{t(copy ? 'preview_swap_copy' : 'preview_swap')}</p>{/if}
		{#if plan.kept.length}<p>{t('preview_kept', { names: plan.kept.map(live.name).join(', ') })}</p>{/if}
		{#if plan.slot_missing}<p class="warn">{t('preview_slot')}</p>{/if}
		{#if special.length}
			<ul>
				{#each special as r (r.key)}
					<li><span class="swatch" style:background={live.color(r.key)}></span><strong>{live.name(r.key)}</strong><span class="grow soft">{why(r)}</span>{show(r.to)}</li>
				{/each}
			</ul>
		{/if}
		{#if open.length}
			<h3>{t('preview_check')}</h3>
			<ul>
				{#each open as [k, o] (k)}
					<li class="pick">
						<span class="grow">{o.at ? t('via_number', { name: o.name }) : t('preview_unplaced', { name: o.name })}</span>
						<select value={o.at ?? ''} aria-label={o.name} onchange={(e) => assign(k, o.name, e.currentTarget.value)}>
							<option value="">{t('leave_out')}</option>
							{#each choices as c (c)}<option value={c}>{live.name(c)}</option>{/each}
						</select>
					</li>
				{/each}
			</ul>
		{/if}
		{#if plan.untouched.length}
			<p class="soft">{t(copy ? 'preview_untouched_copy' : 'preview_untouched', { names: plan.untouched.map(live.name).join(', ') })}</p>
		{/if}
		{#if changes.length}
			<button class="plain list" aria-expanded={all} onclick={() => (all = !all)}>{t('preview_count', { n: changes.length })}</button>
			{#if all}
				<ul>
					{#each changes as r (r.key)}
						<li><span class="swatch" style:background={live.color(r.key)}></span><span class="grow">{live.name(r.key)}</span><span class="soft">{show(r.from)}</span><strong class="to">{show(r.to)}</strong></li>
					{/each}
				</ul>
			{/if}
		{:else}
			<p>{t('preview_none')}</p>
		{/if}
		{#if !live.canRecall}<p class="warn">{t('recall_locked')}</p>{/if}
		<button class="main" disabled={busy || !live.canRecall || !changes.length} onclick={apply}>{busy ? '…' : t('apply')}</button>
		<button class="plain" onclick={onclose}>{t('cancel')}</button>
	{/if}
</Sheet>

<style>
	ul {
		list-style: none;
		padding: 0;
		display: grid;
	}
	li {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 40px;
		border-bottom: 1px solid var(--raised);
	}
	h3 {
		font-size: 17px;
	}
	.pick select {
		width: 48%;
	}
	.warn {
		color: var(--off);
	}
	.list {
		text-align: left;
		text-decoration: underline;
		text-underline-offset: 4px;
		padding: 0;
	}
	.to {
		min-width: 52px;
		text-align: right;
	}
</style>

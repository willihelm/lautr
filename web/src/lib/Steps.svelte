<script lang="ts">
	import { ago, t } from './i18n.svelte.ts'
	import Icon from './Icon.svelte'
	import { api, live } from './live.svelte.ts'
	import Sheet from './Sheet.svelte'
	import { describe } from './steps.ts'
	import type { Step } from './types.ts'

	/** Everything that was changed on this mix. A tap goes back to how it was at that time. */
	let { onclose }: { onclose: () => void } = $props()
	let all = $state.raw<{ at: number; steps: Step[] } | null>(null)
	let now = $state(Date.now() / 1000)
	$effect(() => {
		void [live.undoStep, live.redoStep]
		now = Date.now() / 1000
		live.try(() => api<{ at: number; steps: Step[] }>('GET', `history/${live.auxKey}`)).then((h) => (h ? (all = h) : onclose()))
	})
	const rows = $derived(all ? all.steps.map((s, i) => ({ s, n: i + 1, ...describe(s, live.layout, live.name, t) })).reverse() : [])
	const locked = $derived(!live.canRecall && (all?.steps.some((s) => s.kind === 'load' || s.kind === 'unload') ?? false))
</script>

<Sheet title={t('steps_title')} {onclose}>
	{#if all}
		<p class="soft">{t(locked ? 'recall_locked' : rows.length ? 'steps_hint' : 'steps_none')}</p>
		{#if rows.length}
			<div class="list">
				{#each rows as r (r.s.id)}
					<button class={{ here: r.n === all.at, undone: r.n > all.at }} aria-current={r.n === all.at || undefined} disabled={!live.canEdit} onclick={() => live.jump(r.s.id)}>
						<span class="grow"><strong class="clip">{r.title}</strong><span class="soft clip">{r.detail}</span></span>
						{#if r.n === all.at}<span class="now">{t('steps_here')}</span>{:else}<span class="soft">{ago(r.s.time, now)}</span>{/if}
					</button>
				{/each}
				<button class={{ here: !all.at }} aria-current={!all.at || undefined} disabled={!live.canEdit} onclick={() => live.jump(null)}>
					<Icon name="reset" size={20} />
					<span class="grow first">{t('steps_first')}</span>
					{#if !all.at}<span class="now">{t('steps_here')}</span>{/if}
				</button>
			</div>
		{/if}
	{:else}
		<p class="soft">…</p>
	{/if}
</Sheet>

<style>
	.list {
		display: grid;
		gap: 4px;
	}
	button {
		display: flex;
		align-items: center;
		min-height: 56px;
		padding: 6px 14px;
		text-align: left;
	}
	.grow {
		display: grid;
	}
	.first {
		margin-left: 12px;
	}
	.soft {
		font-size: 15px;
	}
	.here {
		box-shadow: inset 0 0 0 2px var(--ink);
	}
	.undone {
		background: none;
		box-shadow: inset 0 0 0 1px var(--raised);
		color: var(--soft);
	}
	.now {
		font-weight: 600;
	}
</style>

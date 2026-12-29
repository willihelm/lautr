<script lang="ts">
	import { day, t, type TextKey } from './i18n.svelte.ts'
	import { parseNotes } from './notes.ts'
	import type { Change } from './types.ts'

	/** What is new in these versions, newest first. Only the first one is open. */
	let { changes }: { changes: Change[] } = $props()
	const HEADINGS: Record<string, TextKey> = { New: 'u_new', Fixed: 'u_fixed', Faster: 'u_faster' }
</script>

{#snippet list(c: Change)}
	{#each parseNotes(c.notes) as l, i (i)}
		{#if l.kind === 'heading'}<h3>{l.text in HEADINGS ? t(HEADINGS[l.text]) : l.text}</h3>
		{:else}<p class={l.kind}>{l.text}</p>{/if}
	{/each}
{/snippet}

{#if changes.length === 1}
	<div>{@render list(changes[0])}</div>
{:else}
	<div>
		{#each changes as c, i (c.version)}
			<details open={i === 0}>
				<summary><strong>{t('a_version', { version: c.version })}</strong>{#if c.date}{' '}<span class="soft">{day(c.date)}</span>{/if}</summary>
				{@render list(c)}
			</details>
		{/each}
	</div>
{/if}

<style>
	details {
		border-bottom: 1px solid var(--raised);
		padding-bottom: 8px;
	}
	summary {
		padding: 12px 0;
		cursor: pointer;
	}
	h3 {
		margin: 12px 0 4px;
		font-size: 17px;
	}
	summary + h3 {
		margin-top: 0;
	}
	.item {
		position: relative;
		margin: 4px 0;
		padding-left: 16px;
	}
	.item::before {
		content: '•';
		position: absolute;
		left: 2px;
	}
</style>

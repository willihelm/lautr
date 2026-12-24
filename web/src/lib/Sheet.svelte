<script lang="ts">
	import type { Snippet } from 'svelte'
	import { t } from './i18n.svelte.ts'
	let { title, onclose, children, color }: { title: string; onclose: () => void; children: Snippet; color?: string } = $props()
	let dialog: HTMLDialogElement
	$effect(() => {
		dialog.showModal()
		return () => dialog.close()
	})
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} aria-label={title} oncancel={(e) => (e.preventDefault(), onclose())} onclick={(e) => e.target === dialog && onclose()}>
	<div class="body stack">
		<header class="row">
			{#if color}<span class="swatch" style:background={color}></span>{/if}
			<h2 class="grow">{title}</h2>
			<button class="plain" onclick={onclose} aria-label={t('close')}>
				<svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="2.200" stroke-linecap="round" aria-hidden="true"><path d="M5 5l14 14M19 5L5 19" /></svg>
			</button>
		</header>
		{@render children()}
	</div>
</dialog>

<style>
	dialog {
		width: 100%;
		max-width: 560px;
		max-height: 88dvh;
		margin: auto auto 0;
		padding: 0;
		border: 0;
		border-radius: 16px 16px 0 0;
		background: var(--panel);
		color: inherit;
		overflow-y: auto;
		overscroll-behavior: contain;
	}
	dialog::backdrop {
		background: #0d1014a6;
	}
	dialog[open] {
		animation: rise 0.16s ease-out;
	}
	@keyframes rise {
		from {
			translate: 0 32px;
			opacity: 0;
		}
	}
	.body {
		padding: 8px 16px calc(20px + env(safe-area-inset-bottom));
	}
	header button {
		margin-right: -10px;
	}
	@media (min-width: 700px) {
		dialog {
			margin: auto;
			border-radius: 16px;
		}
	}
</style>

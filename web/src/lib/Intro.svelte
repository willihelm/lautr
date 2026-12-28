<script lang="ts">
	import { t, type TextKey } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import PanDial from './PanDial.svelte'
	import Sheet from './Sheet.svelte'

	let { onclose }: { onclose: () => void } = $props()
	let at = $state(0)
	const kind = $derived(live.aux?.kind)
	const steps = $derived<string[]>(['fader', 'plus', 'groups', ...(kind === 'mono' ? [] : [kind === 'stereo' ? 'pan' : 'around']), 'safe', 'save'])
	const step = $derived(steps[Math.min(at, steps.length - 1)])
	const text = (part: string) => t(`intro_${step}${part}` as TextKey)
	const next = () => (at < steps.length - 1 ? at++ : onclose())
</script>

<Sheet title={text('')} {onclose}>
	<div class="picture" aria-hidden="true">
		{#if step === 'around' || step === 'pan'}
			<PanDial angles={step === 'pan' ? [50] : [50, -120]} nx={step === 'around'} />
		{:else}
			<svg viewBox="0 0 200 120">
				{#if step === 'fader'}
					<rect class="groove" x="74" y="4" width="52" height="112" rx="5" />
					<path class="fill" d="M74 52h52v59a5 5 0 01-5 5H79a5 5 0 01-5-5z" />
					<path class="edge" d="M74 52h52" />
					<path class="arrow" d="M150 36v52M142 44l8-8 8 8M142 80l8 8 8-8" />
				{:else if step === 'plus'}
					{#each [30, 77, 124] as x, i (x)}
						<rect class="groove" {x} y="4" width="44" height="112" rx="5" />
						<rect class="fill" {x} y={i ? 62 : 30} width="44" height={i ? 54 : 86} />
						<path class="edge" d="M{x} {i ? 62 : 30}h44" />
						<path class="arrow" d={i ? `M${x + 15} 78l7 7 7-7` : `M${x + 22} 48v18M${x + 13} 57h18`} />
					{/each}
				{:else if step === 'groups'}
					<rect class="fill" x="22" y="49" width="60" height="30" rx="5" />
					<path class="edge thin" d="M26 85h52M30 91h44" />
					<path class="arrow" d="M96 64h16M106 57l7 7-7 7" />
					{#each [12, 48, 84] as y (y)}<rect class="fill" x="126" {y} width="52" height="26" rx="5" />{/each}
				{:else if step === 'safe'}
					<path class="arrow" d="M62 78L34 52l28-26M36 52h50a26 26 0 010 52H72" />
					<rect class="fill" x="128" y="40" width="52" height="40" rx="5" />
					<circle class="arrow" cx="154" cy="60" r="12" />
					<circle class="arrow" cx="154" cy="60" r="32" stroke-dasharray="5 7" />
				{:else}
					<path class="fill" d="M76 10h48v96l-24-20-24 20z" />
				{/if}
			</svg>
		{/if}
	</div>
	<p class="text">{text('_text')}</p>
	<p class="soft count">{t('intro_step', { n: at + 1, of: steps.length })}</p>
	<div class="row">
		{#if at}<button class="grow" onclick={() => at--}>{t('back')}</button>{:else}<button class="plain grow" onclick={onclose}>{t('intro_skip')}</button>{/if}
		<button class="main grow" onclick={next}>{t(at < steps.length - 1 ? 'intro_next' : 'go')}</button>
	</div>
</Sheet>

<style>
	.picture {
		height: 150px;
		padding: 14px;
		border-radius: 10px;
		background: var(--ground);
		--dial-ground: var(--ground);
	}
	svg {
		display: block;
		height: 100%;
		margin: auto;
	}
	.groove {
		fill: var(--groove);
	}
	.fill {
		fill: #7a8694;
	}
	.edge,
	.arrow {
		fill: none;
		stroke: var(--ink);
		stroke-width: 3;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.thin {
		stroke: #7a8694;
	}
	/* The same height for all steps, so that the buttons stay under the thumb. */
	.text {
		min-height: 5.400em;
	}
	.count {
		text-align: center;
		font-size: 15px;
	}
</style>

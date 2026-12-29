<script lang="ts">
	import { dB } from './fader.ts'
	import { ago, t } from './i18n.svelte.ts'
	import { live } from './live.svelte.ts'
	import Meter from './Meter.svelte'
	import type { Aux, Device } from './types.ts'

	/** Every monitor as a tile: who is there, is there a signal, is it muted. */
	let { mixes, devices, onopen }: { mixes: Aux[]; devices: Device[]; onopen: (a: Aux) => void } = $props()
	/** After this time it was another band. */
	const TODAY = 6 * 3600

	const now = $derived((void devices, Date.now() / 1000))
	const here = (a: Aux) => [...a.users, ...(a.key === live.auxKey && !live.guest && live.device?.person ? [live.device.person.name] : [])]
	/** A phone in the pocket has no connection: who was here last says more than "nobody". */
	const last = (a: Aux) => devices.filter((d) => d.person && d.last_aux === a.name && now - d.last_seen < TODAY).sort((x, y) => y.last_seen - x.last_seen)[0]
</script>

<div class="tiles">
	{#each mixes as a (a.key)}
		{const users = $derived(here(a))}
		{const gone = $derived(users.length ? undefined : last(a))}
		{const [gain, mute, signal] = $derived(live.board[a.key] ?? [null, null, -60])}
		<button class={['tile', { muted: mute }]} onclick={() => onopen(a)}>
			<span class="line"><span class="swatch" style:background={live.color(a.key)}></span><strong class="grow clip">{a.name}</strong></span>
			<span class={['line who', { soft: !users.length }]}>
				{#if users.length}<span class="dot"></span>{/if}
				<span class="grow clip">{users.length ? users.join(', ') : gone ? t('a_last', { name: gone.person!.name, time: ago(gone.last_seen, now) }) : t('a_nobody')}</span>
			</span>
			<span class="line">
				<span class="signal grow"><Meter db={signal} flat /></span>
				{#if mute}<strong class="level">{t('out_muted')}</strong>{:else if gain !== null}<span class="level soft">{dB(gain)} dB</span>{/if}
			</span>
		</button>
	{/each}
</div>

<style>
	.tiles {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(158px, 1fr));
		gap: 8px;
	}
	/* Not a grid: Safari 12 has none inside a button. */
	.tile {
		display: flex;
		flex-direction: column;
		align-items: stretch;
		min-width: 0;
		padding: 10px 12px;
		border-radius: 10px;
		background: var(--panel);
		text-align: left;
	}
	.muted {
		box-shadow: inset 0 0 0 2px var(--off);
	}
	.line {
		display: flex;
		align-items: center;
		min-width: 0;
	}
	.line + .line {
		margin-top: 6px;
	}
	.swatch {
		height: 18px;
		margin-right: 8px;
	}
	.who {
		font-size: 15px;
	}
	.dot {
		flex: none;
		width: 8px;
		height: 8px;
		margin-right: 6px;
		border-radius: 50%;
		background: #35c26b;
	}
	.signal {
		height: 6px;
	}
	/* As wide as the longest value, so that the meters stand still. */
	.level {
		width: 62px;
		font-size: 15px;
		text-align: right;
	}
	strong.level {
		color: var(--off);
	}
</style>

<script lang="ts" module>
	/** Where the tiles were left, for the way back. */
	const place = { top: 0, key: null as Key | null }
</script>

<script lang="ts">
	import { onMount, untrack } from 'svelte'
	import { dB } from './fader.ts'
	import { ago, t } from './i18n.svelte.ts'
	import Icon from './Icon.svelte'
	import { live } from './live.svelte.ts'
	import Meter from './Meter.svelte'
	import { go, mixOf, SETTINGS } from './route.ts'
	import type { Aux, Device, Key, Release } from './types.ts'

	/** The main view of the engineer. Every monitor as a tile: who is there, is there a signal, is it muted. */
	let { mixes, devices, update, onupdate }: { mixes: Aux[]; devices: Device[]; update: Release | null; onupdate: () => void } = $props()
	/** After this time it was another band. */
	const TODAY = 6 * 3600

	const now = $derived((void devices, Date.now() / 1000))
	const here = (a: Aux) => [...a.users, ...(a.key === live.auxKey && !live.guest && live.device?.person ? [live.device.person.name] : [])]
	/** A phone in the pocket has no connection: who was here last says more than "nobody". */
	const last = (a: Aux) => devices.filter((d) => d.person && d.last_aux === a.name && now - d.last_seen < TODAY).sort((x, y) => y.last_seen - x.last_seen)[0]
	const connected = $derived(live.online && live.hearing)
	const locks = $derived([live.cfg.mix_locked && t('a_mix_locked'), live.cfg.recall_locked && t('a_recall_locked')].filter(Boolean))

	onMount(() => {
		live.watch(true)
		return () => live.watch(false)
	})

	function enter(a: Aux) {
		place.key = a.key
		go(mixOf(a))
	}
	const restore = (node: HTMLElement) =>
		untrack(() => {
			node.scrollTop = place.top
			const tile = node.querySelector<HTMLElement>(`[data-key="${place.key}"]`)
			place.key = null
			if (!tile) return
			// The phone was turned meanwhile: the same tile is in another row now.
			const [all, one] = [node.getBoundingClientRect(), tile.getBoundingClientRect()]
			if (one.top < all.top || one.bottom > all.bottom) node.scrollTop += one.top - all.top - (all.height - one.height) / 2
		})
</script>

<div class="board">
	<header class="row">
		<div class="grow">
			<h1 class="clip">{t('a_monitors')}</h1>
			<p class={['clip', connected && live.desk.connected ? 'soft' : 'bad']} role="status">
				{!connected ? t('reconnecting') : !live.desk.connected ? t('no_desk') : `${live.desk.scene || live.desk.host}, LV1 ${live.desk.version}`}
			</p>
		</div>
		<button class={{ main: live.cue }} aria-pressed={live.cue} aria-label={t('a_cue')} title={t('a_cue_hint')} onclick={() => live.setCue(!live.cue)}><Icon name="headphones" />{t('cue')}</button>
		<button aria-label={t('to_app')} title={t('to_app')} onclick={() => (location.hash = '')}><Icon name="person" />{t('to_app_short')}</button>
		<button onclick={() => go(SETTINGS)}><Icon name="gear" />{t('a_settings')}</button>
	</header>
	{#if locks.length}<button class="locks" onclick={() => go(SETTINGS)}><Icon name="lock" size={20} /><span class="clip">{locks.join(', ')}</span></button>{/if}
	{#if update}<button class="locks" onclick={onupdate}><Icon name="update" size={20} /><span class="clip">{t('u_button', { version: update.version })}</span></button>{/if}
	{#if !mixes.length}<p class="soft">{live.desk.connected ? t('no_aux') : t('no_desk_hint')}</p>{/if}
	<div class={['tiles', { few: mixes.length <= 20 }]} onscroll={(e) => (place.top = e.currentTarget.scrollTop)} {@attach restore}>
		{#each mixes as a (a.key)}
			{const users = $derived(here(a))}
			{const gone = $derived(users.length ? undefined : last(a))}
			{const [gain, mute, signal] = $derived((connected && live.board[a.key]) || [null, null, -60])}
			<button class={['tile', { muted: mute }]} data-key={a.key} onclick={() => enter(a)}>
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
</div>

<style>
	.board {
		height: 100%;
		display: flex;
		flex-direction: column;
		padding-top: max(10px, env(safe-area-inset-top));
	}
	/* The sides one by one: phones held sideways have a notch there. */
	header,
	.tiles {
		padding-left: max(12px, env(safe-area-inset-left));
		padding-right: max(12px, env(safe-area-inset-right));
	}
	header {
		padding-bottom: 8px;
	}
	h1 {
		font-size: 24px;
	}
	header p {
		font-size: 15px;
	}
	.bad {
		color: var(--off);
		font-weight: 600;
	}
	/* Symbol above text like the tabs of a mix: both fit beside the title on a phone. */
	header button {
		flex: none;
		padding: 3px 8px;
		font-size: 14px;
		line-height: 1.2;
	}
	header button :global(svg) {
		margin: 0 auto 1px;
	}
	.board > p,
	.locks {
		margin: 0 12px 8px;
	}
	.locks {
		flex: none;
		display: flex;
		align-items: center;
		min-height: 40px;
		padding: 0 12px;
		text-align: left;
	}
	.locks span {
		margin-left: 8px;
	}
	/* Large where there is room, and never so low that a finger hits the wrong one. */
	.tiles {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		-webkit-overflow-scrolling: touch;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
		grid-auto-rows: minmax(106px, 180px);
		gap: 8px;
		padding-top: 4px;
		padding-bottom: max(12px, env(safe-area-inset-bottom));
	}
	@media (max-width: 480px) {
		.tiles {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
	@media (max-width: 350px) {
		h1 {
			font-size: 19px;
		}
	}
	/* Not a grid: Safari 12 has none inside a button. */
	.tile {
		display: flex;
		flex-direction: column;
		align-items: stretch;
		justify-content: space-between;
		min-width: 0;
		padding: 12px;
		border-radius: 10px;
		background: var(--panel);
		text-align: left;
	}
	.muted {
		box-shadow: inset 0 0 0 2px var(--off);
	}
	/* As high as with a level: the row must not jump when the values arrive. */
	.line {
		display: flex;
		align-items: center;
		min-width: 0;
		min-height: 22px;
	}
	.line strong {
		font-size: 20px;
		line-height: 1.2;
	}
	.swatch {
		height: 20px;
		margin-right: 8px;
	}
	.dot {
		flex: none;
		width: 9px;
		height: 9px;
		margin-right: 7px;
		border-radius: 50%;
		background: #35c26b;
	}
	.signal {
		height: 7px;
	}
	/* As wide as the longest value, so that the meters stand still. */
	.level {
		width: 64px;
		font-size: 16px;
		text-align: right;
	}
	.line strong.level {
		color: var(--off);
		font-size: 16px;
	}
	/* On a tablet it is a board to look at from further away. */
	@media (min-width: 700px) and (min-height: 481px) {
		.few {
			grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
		}
		.tile .line {
			font-size: 19px;
		}
		.line strong {
			font-size: 23px;
		}
	}
	/* A phone held sideways: three rows at once. */
	@media (max-height: 480px) {
		.tiles {
			grid-auto-rows: minmax(98px, 180px);
		}
	}
</style>

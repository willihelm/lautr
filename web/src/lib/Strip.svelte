<script lang="ts">
	import { dB, FLOOR, inkOn, levelAt, position } from './fader.ts'
	import { isBus } from './groups.ts'
	import { hold, SLIP } from './hold.ts'
	import { t } from './i18n.svelte.ts'
	import { listen, LISTEN_AFTER } from './listen.ts'
	import { live } from './live.svelte.ts'
	import Meter from './Meter.svelte'
	import { angleOf, anglesOf, heard, middle, placeText, turn, widthOf, type Angles } from './pan.ts'
	import PanDial from './PanDial.svelte'
	import type { Key } from './types.ts'

	interface Props {
		name: string
		color: string
		level: number
		on: boolean
		srcs: Key[]
		group?: boolean
		mine?: boolean
		/** Tap on the name: open the group or the details. */
		onname?: () => void
		/** Tap on the small picture of the position. Dragging it moves the channel right here. */
		onpan: () => void
		/** Pulled up or held until it stopped at 0 dB. */
		onfull?: () => void
		current?: boolean
	}
	let { name, color, level, on, srcs, group = false, mine = false, onname, onpan, onfull, current = false }: Props = $props()

	const nx = $derived(live.aux?.kind === 'nx')
	const placed = $derived(nx || live.aux?.kind === 'stereo')
	/** A group shows all its members that can be heard. */
	const angles = $derived(heard(srcs).map(angleOf))
	const max = $derived(live.cfg.max_level)
	const pos = $derived(position(level))
	/** From 0 dB on + lowers everything else (`plus_limit` in the server), only the fader goes above. */
	const full = $derived(on && level >= Math.min(max, 0) - 0.05)
	/** What comes in on the channel, not how loud it is in this mix. */
	const signal = $derived(live.meter(srcs))
	const ducked = $derived(srcs.some((k) => live.ducked.has(k)))
	const label = $derived(mine ? t('me') : name)
	const bus = $derived(!group && isBus(srcs[0]))
	const spoken = $derived(bus ? `${label}, ${t('sum')}` : label)
	/** Silent for a moment, because somebody listens to another one. */
	const waiting = $derived(!!live.listening && !srcs.some((k) => live.listening?.has(k)))
	/** A long word gets smaller type instead of a break in the middle. */
	const long = $derived(label.split(/[\s/-]/).some((w) => w.length > 8))

	// The whole strip is the fader. It moves relative to the finger: touching it never makes a jump.
	// + and − lie on it: a tap there is a step, a drag that starts there moves the fader too.
	// Coming from below it stops at 0 dB, only the next drag goes above (`below`).
	let drag: { id: number; y: number; pos: number; height: number; slack: number; moving: boolean; below: boolean; from: number; turn: number } | null = null
	let dragging = $state(false)

	function down(e: PointerEvent) {
		if (!live.canEdit || e.button !== 0 || drag?.moving) return
		const el = e.currentTarget as HTMLElement
		const button = !!(e.target as Element).closest('button')
		drag = { id: e.pointerId, y: e.clientY, pos, height: el.clientHeight, slack: button ? SLIP : 5, moving: false, below: level < -0.05, from: level, turn: live.turn }
		// Captured at once the button would never get its click.
		if (!button) el.setPointerCapture(e.pointerId)
	}
	function move(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.id) return
		if (e.pointerType === 'mouse' && !e.buttons) return up(e) // let go somewhere else
		if (drag.turn !== live.turn) return up(e) // the levels are others now, do not pull them back
		const dy = drag.y - e.clientY
		if (!drag.moving) {
			if (Math.abs(dy) < drag.slack) return
			;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
			drag.moving = dragging = true
			drag.y = e.clientY
			// A held + or − may have changed it since the touch.
			drag.pos = pos
			drag.below = level < -0.05
			drag.from = level
			if (group) live.grip(srcs)
			return
		}
		const l = levelAt(Math.max(0, Math.min(1, drag.pos + dy / drag.height)))
		if (l < 0) drag.below = true
		to(drag.below ? Math.min(0, l) : l)
	}
	function to(l: number) {
		const v = Math.min(max, l)
		if (group) live.moveGroup(v)
		else live.set({ [srcs[0]]: { level: v } })
	}
	function up(e: PointerEvent) {
		if (e.pointerId !== drag?.id) return
		if (drag.moving && drag.turn === live.turn && full && drag.from < level) onfull?.()
		drag = null
		dragging = false
	}
	function plus(held: boolean) {
		if (full && held) onfull?.()
		else if (full && !live.guest && !live.prefs.plus) live.setPrefs({ plus: true })
		live.plus(srcs, held)
	}
	function key(e: KeyboardEvent) {
		if (e.key === 'ArrowUp') live.plus(srcs, e.repeat)
		else if (e.key === 'ArrowDown') live.minus(srcs)
		else return
		e.preventDefault()
	}

	// The small picture is a second fader: up turns to the right, down to the left, one degree for each pixel.
	let pull: { id: number; y: number; start: Angles; moving: boolean; turn: number } | null = null
	let pullTimer = 0
	/** Held or dragged: the place is shown above the finger, and letting go is no tap. */
	let placing = $state(false)
	let pulled = false

	function panDown(e: PointerEvent) {
		pulled = false
		if (!live.canEdit || e.button !== 0 || pull) return
		;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
		pull = { id: e.pointerId, y: e.clientY, start: anglesOf(srcs), moving: false, turn: live.turn }
		pullTimer = window.setTimeout(() => (placing = pulled = true), LISTEN_AFTER)
	}
	function panMove(e: PointerEvent) {
		if (!pull || e.pointerId !== pull.id) return
		if (pull.turn !== live.turn || !live.canEdit) return panEnd()
		if (!pull.moving) {
			if (Math.abs(pull.y - e.clientY) < 5) return
			clearTimeout(pullTimer)
			pull.moving = placing = pulled = true
			pull.y = e.clientY
			return
		}
		turn(pull.start, pull.y - e.clientY)
	}
	function panUp(e: PointerEvent) {
		if (e.pointerId === pull?.id) panEnd()
	}
	function panEnd() {
		clearTimeout(pullTimer)
		pull = null
		placing = false
	}
	$effect(() => () => clearTimeout(pullTimer))
	/** Once it pans the row must not scroll. `touch-action` cannot change during a touch, and `ontouchmove` would be passive. */
	const keepRow = (node: HTMLElement) => {
		const stay = (e: TouchEvent) => {
			if (pull && pulled && e.cancelable) e.preventDefault()
		}
		node.addEventListener('touchmove', stay, { passive: false, capture: true })
		return () => node.removeEventListener('touchmove', stay, { capture: true })
	}
	function panKey(e: KeyboardEvent) {
		pulled = false
		const by = { ArrowUp: 5, ArrowRight: 5, ArrowDown: -5, ArrowLeft: -5 }[e.key]
		if (!by) return
		e.preventDefault()
		if (live.canEdit) turn(anglesOf(srcs), by)
	}
	function mute() {
		if (group) live.muteGroup(srcs, !on)
		else live.set({ [srcs[0]]: { on: !on } })
	}
</script>

<div class={['strip', { off: !on, mine, current, placed, waiting }]} style:--c={color} style:--on-c={inkOn(color)}>
	<div
		class={['fader', { dragging }]}
		role="group"
		aria-label={spoken}
		data-touch="pan-x"
		onpointerdown={down}
		onpointermove={move}
		onpointerup={up}
		onpointercancel={up}
	>
		<div
			class="travel"
			role="slider"
			tabindex="0"
			aria-label={spoken}
			aria-orientation="vertical"
			aria-valuemin={FLOOR}
			aria-valuemax={max}
			aria-valuenow={Math.max(FLOOR, level)}
			aria-valuetext={on ? `${dB(level)} dB` : t('muted_value')}
			onkeydown={key}
		>
			<div class="fill" style:height="{pos * 100}%"></div>
			<div class="zero" style:bottom="{position(0) * 100}%"></div>
			{#if max < 10}<div class="limit" style:height="{(1 - position(max)) * 100}%"></div>{/if}
			{#if !placing}<span class="value">{on ? dB(level) : t('muted_value')}</span>{/if}
			{#if ducked}<svg class="duck" viewBox="0 0 24 14" aria-hidden="true"><path d="M3 3l9 8 9-8" /></svg>{/if}
		</div>
		<button class={['plus', { full }]} disabled={!live.canEdit} aria-label={t(full ? 'others_down' : 'more_of', { name: label })} {@attach hold(plus, true)}>
			<svg viewBox="0 0 24 24" aria-hidden="true">
				{#if full}<path d="M3 5h18" />{/if}
				<path d="M12 {full ? 9 : 4}v{full ? 12 : 16}M{full ? 6 : 4} {full ? 15 : 12}h{full ? 12 : 16}" />
			</svg>
		</button>
		<button class="minus" disabled={!live.canEdit} aria-label={t('less_of', { name: label })} {@attach hold(() => live.minus(srcs), true)}>
			<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 12h16" /></svg>
		</button>
		{#if placing}
			<div class="place"><PanDial {angles} {nx} width={widthOf(srcs)} />{placeText(middle(srcs, anglesOf(srcs)))}</div>
		{/if}
	</div>

	<button class="mute" disabled={!live.canEdit} aria-pressed={!on} aria-label={t(on ? 'mute' : 'unmute', { name: label })} onclick={mute}>
		<svg viewBox="0 0 24 24" aria-hidden="true">
			<path d="M4 9v6h4l5 4V5L8 9z" />
			{#if on}<path d="M16.500 9a4 4 0 010 6" />{:else}<path d="M16.500 9.500l5 5m0-5l-5 5" />{/if}
		</svg>
	</button>
	{#if placed}
		<button
			class={['pan', { placing }]}
			data-touch="pan-x"
			aria-label={t('position_of', { name: label })}
			onclick={() => !pulled && onpan()}
			onpointerdown={panDown}
			onpointermove={panMove}
			onpointerup={panUp}
			onpointercancel={panUp}
			onkeydown={panKey}
			oncontextmenu={(e) => e.preventDefault()}
			{@attach keepRow}
		><PanDial {angles} {nx} width={widthOf(srcs)} /></button>
	{/if}
	<button class={['name', { group, bus, metered: signal !== null }]} onclick={onname} {@attach listen(() => srcs, () => label)} aria-label={onname ? t(group ? 'open_group' : 'details_of', { name: spoken }) : spoken}>
		{#if signal !== null}<span class="signal"><Meter db={signal} flat /></span>{/if}
		<span class={['text', { long }]}>{label.replaceAll('/', '/\u200b')}</span>
		{#if mine}<span class="sub clip">{name}</span>{:else if bus}<span class="sub clip">{t('sum')}</span>{/if}
	</button>
</div>

<style>
	.strip {
		flex: 0 0 var(--strip, 74px);
		display: grid;
		--key: 44px;
		--signal: 7px;
		grid-template-rows: minmax(180px, 1fr) 40px 52px;
		gap: 3px;
		min-width: 0;
	}
	.waiting {
		opacity: 0.3;
	}
	.placed {
		grid-template-rows: minmax(180px, 1fr) 40px 54px 52px;
	}
	button {
		padding: 0;
		min-height: 0;
		border-radius: 5px;
	}
	button > svg,
	.duck {
		width: 24px;
		height: 24px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2.600;
		stroke-linecap: round;
		stroke-linejoin: round;
		display: block;
		margin: auto;
	}
	/* They lie on the fader. What can be touched is a little larger than what is seen. */
	.plus,
	.minus,
	.plus:active:not(:disabled),
	.minus:active:not(:disabled) {
		position: absolute;
		inset-inline: 0;
		height: var(--key);
		padding-inline: 4px;
		background: none;
		touch-action: pan-x;
		outline-offset: -3px;
	}
	.plus {
		top: 0;
	}
	.minus {
		bottom: 0;
	}
	.plus::before,
	.minus::before {
		content: '';
		position: absolute;
		inset: 4px;
		border-radius: 7px;
		background: #161a20a6;
	}
	/* Mostly on the empty part of the fader, where dark on dark would not be seen. */
	.plus::before {
		background: #3a434fb3;
	}
	.plus:active:not(:disabled)::before,
	.minus:active:not(:disabled)::before {
		background: #4b5664;
	}
	.plus > svg,
	.minus > svg {
		position: relative;
	}
	/* From 0 dB on the button does something else, so it looks different. */
	.plus.full,
	.plus.full:active:not(:disabled) {
		color: #15191e;
	}
	.plus.full::before {
		background: var(--ink);
	}
	.plus.full:active:not(:disabled)::before {
		background: #c6ced6;
	}
	.fader {
		position: relative;
		overflow: hidden;
		border-radius: 10px 10px 5px 5px;
		background: var(--groove);
		touch-action: pan-x;
		cursor: ns-resize;
		user-select: none;
		-webkit-user-select: none;
	}
	.travel {
		position: absolute;
		inset: 0;
		outline-offset: -2px;
	}
	.fill {
		position: absolute;
		inset: auto 0 0;
		background: var(--c);
		opacity: 0.78;
		border-top: 4px solid #fff;
		transition: height 0.06s linear;
	}
	.dragging .fill {
		opacity: 1;
		transition: none;
	}
	.off .fill {
		background: #59636f;
		border-top-color: #8b96a3;
	}
	.zero {
		position: absolute;
		inset-inline: 0;
		height: 1px;
		background: #ffffff59;
		mix-blend-mode: difference;
	}
	.limit {
		position: absolute;
		inset: 0 0 auto;
		background: repeating-linear-gradient(135deg, #ffffff14 0 4px, transparent 4px 9px);
	}
	.value {
		position: absolute;
		/* Written out, here and in .duck: the build does not take an inset with var() apart for old browsers. */
		right: 4px;
		bottom: calc(var(--key) + 1px);
		left: 4px;
		padding: 1px 0;
		text-align: center;
		font-weight: 600;
		border-radius: 4px;
		background: #161a20d9;
		pointer-events: none;
	}
	/* Above the finger, which covers the small picture. */
	.place {
		--dial-ground: #161a20;
		position: absolute;
		inset: auto 2px 2px;
		padding: 5px 0 3px;
		text-align: center;
		font-size: 14px;
		font-weight: 600;
		line-height: 1.2;
		white-space: nowrap;
		border-radius: 4px;
		background: #161a20f2;
		pointer-events: none;
	}
	.pan.placing {
		box-shadow: inset 0 0 0 2px var(--ink);
	}
	.place :global(svg) {
		height: 56px;
	}
	.pan {
		touch-action: pan-x;
		user-select: none;
		-webkit-user-select: none;
		-webkit-touch-callout: none;
		min-height: 0;
		padding: 2px 0;
		overflow: hidden;
	}
	.pan :global(svg) {
		height: 50px;
	}
	.off .pan {
		color: var(--soft);
	}
	.off .value {
		color: var(--off);
	}
	.duck {
		position: absolute;
		top: calc(var(--key) + 4px);
		right: 0;
		left: 0;
		stroke-width: 3;
		animation: duck 0.35s ease-out;
		pointer-events: none;
	}
	@keyframes duck {
		from {
			translate: 0 -8px;
			opacity: 0;
		}
	}
	.mute svg {
		width: 22px;
		stroke-width: 2;
	}
	.name {
		background: var(--c);
		color: var(--on-c);
		border-radius: 5px 5px 10px 10px;
		padding: 2px 4px;
		line-height: 1.08;
		font-weight: 600;
		font-size: 16px;
		overflow: hidden;
	}
	.name.metered {
		position: relative;
		padding-top: calc(var(--signal) + 2px);
		line-height: 1;
	}
	/* Lines this close would cut off a "y". */
	.metered .text {
		padding-bottom: 2px;
	}
	/* The upper edge of the name: at the lower one it would run into the stack of a group. */
	.signal {
		position: absolute;
		top: 0;
		right: 0;
		left: 0;
		height: var(--signal);
		overflow: hidden;
		border-radius: 5px 5px 0 0;
	}
	.signal :global(.meter) {
		border-radius: 0;
	}
	.name:active:not(:disabled) {
		background: var(--c);
		filter: brightness(1.15);
	}
	.text {
		display: -webkit-box;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		overflow: hidden;
		overflow-wrap: anywhere;
	}
	.long {
		font-size: 13px;
	}
	.sub {
		display: block;
		font-weight: 400;
		font-size: 13px;
	}
	/* A group of the desk is one finished signal: a frame, not a stack. */
	.name.bus,
	.name.bus:active:not(:disabled) {
		background: var(--groove);
		color: var(--ink);
		box-shadow: inset 0 0 0 3px var(--c);
	}
	/* A group looks like a stack of name strips. */
	.name.group {
		position: relative;
		border-radius: 5px;
		margin-bottom: 7px;
		overflow: visible;
		box-shadow:
			0 4px 0 -1px var(--ground),
			0 6px 0 -1px var(--c);
	}
	/* A shadow cannot be touched: this makes the whole stack part of the button. */
	.name.group::after {
		content: '';
		position: absolute;
		top: 100%;
		right: 0;
		left: 0;
		height: 7px;
	}
	.current .name.group {
		box-shadow: 0 0 0 2px var(--ink);
	}
	@media (max-height: 480px) {
		.strip {
			--key: 36px;
			--signal: 5px;
			grid-template-rows: minmax(132px, 1fr) 34px 42px;
		}
		.placed {
			grid-template-rows: minmax(132px, 1fr) 34px 36px 42px;
		}
		.name.metered {
			padding-block: var(--signal) 0;
		}
		/* Lower by the stack: two lines have to fit under the signal. */
		.name.group.metered {
			font-size: 14px;
		}
		.pan :global(svg),
		.place :global(svg) {
			height: 32px;
		}
	}
</style>

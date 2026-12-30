// The one place that knows the server: session, live connection, the open mix.

import { FLOOR } from './fader.ts'
import { errorText, setLang, t } from './i18n.svelte.ts'
import { arrived } from './home.ts'
import { audible, layout, resettable, type Layout } from './groups.ts'
import type { Aux, Config, Device, EqBand, Key, Master, Person, Prefs, Preset, Send, Step, Track } from './types.ts'

const NO_MASTER: Master = { gain: null, mute: null, solo: false, eq: {}, curve: [], cut: [] }
const EMPTY: Config = {
	step: 1, max_level: 10, max_master: 0, quiet_default: -25, recall_locked: false, mix_locked: false,
	hidden_auxes: [], slots: [], hidden: [], groups: { names: {}, custom: [], assign: {}, order: [] },
}
/** The server says something four times a second. Without a word for this long our picture is old. */
const SILENCE = 1000
/** After this time a phone asks again which in-ear it belongs to. */
const SAME_DAY = 8 * 3600_000
/** This device switches the headphones of the desk to the mix the engineer opens. */
const CUE = 'lautr.cue'
/** So long somebody can hear only one channel, then the whole mix is back. The server does the same, see `LONGEST` in solo.rs. */
const LISTEN_LONGEST = 10_000

export class ApiError extends Error {
	code: string
	constructor(code: string) {
		super(errorText(code))
		this.code = code
	}
}

export async function api<T = unknown>(method: string, path: string, body?: unknown): Promise<T> {
	let r: Response
	try {
		r = await fetch(`/api/${path}`, {
			method,
			headers: body === undefined ? {} : { 'content-type': 'application/json' },
			body: body === undefined ? undefined : JSON.stringify(body),
		})
	} catch {
		throw new ApiError('network')
	}
	const data = await r.json().catch(() => ({}))
	if (!r.ok) throw new ApiError(data.error ?? 'internal')
	return data
}

interface Toast {
	text: string
	bad?: boolean
	action?: { label: string; run: () => void }
	/** Shorter or longer than usual, in ms. */
	time?: number
}

class Live {
	/** Session loaded at least once. */
	ready = $state(false)
	online = $state(false)
	/** We hear from the server right now: a bad Wi-Fi connection can hang without being closed. */
	hearing = $state(false)
	device = $state.raw<Device | null>(null)
	people = $state.raw<Person[]>([])
	prefs = $state.raw<Prefs>({})
	/** Address of the server that stays the same when its IP changes. */
	address = $state.raw<string | null>(null)
	/** Show the way to the home screen, asked for by the musician. */
	home = $state(false)

	/** First picture of the desk arrived. */
	seen = $state(false)
	desk = $state.raw({ connected: false, host: '', version: '', session: '', scene: '', locked: false })
	me = $state.raw({ locked: false, admin: false, person: null as Person | null })
	auxes = $state.raw<Aux[]>([])
	tracks = $state.raw<Record<Key, Track>>({})
	cfg = $state.raw<Config>(EMPTY)
	demo = $state(false)
	/** Version of the server, and with it of this page. */
	server = $state('')

	/** Goes up when everything changed at once (scene, show file, server): a finger on a fader has to let go. */
	turn = $state(0)
	/** Goes up only when the desk really has other levels: a scene, another show file, or it was gone. */
	scene = $state(0)
	/** State of the desk the levels belong to, and the server's clock. Both go back with every command. */
	#epoch = 0
	#clock = 0
	#session = ''

	auxKey = $state<Key | null>(null)
	guest = $state(false)
	cue = $state(localStorage.getItem(CUE) !== null)
	sends = $state.raw<Record<Key, Send>>({})
	master = $state.raw<Master>(NO_MASTER)
	/** Signal of the channels and of the aux in dB. Empty until the desk sends some. */
	meters = $state.raw<Record<Key, number>>({})
	presets = $state.raw<Preset[]>([])
	/** The musician just chose an aux: ask how to start. */
	offer = $state(false)
	/** Sources that were lowered by "more me" a moment ago. */
	ducked = $state.raw<Set<Key>>(new Set())
	toast = $state.raw<Toast | null>(null)
	/** What the buttons for back and forward are about. */
	undoStep = $state.raw<Step | null>(null)
	redoStep = $state.raw<Step | null>(null)
	/** Level, mute and signal of every monitor, only while the engineer looks at them all. */
	board = $state.raw<Record<Key, [number | null, boolean | null, number]>>({})
	#watching = false
	/** The channels the finger stays on: only they are heard. */
	listening = $state.raw<Set<Key> | null>(null)
	listeningTo = $state('')
	/** It has just ended by itself, the finger may still be there. */
	listenOver = $state(false)

	aux = $derived(this.auxes.find((a) => a.key === this.auxKey) ?? null)
	metering = $derived(Object.keys(this.meters).length > 0)
	canEdit = $derived(this.online && this.hearing && this.desk.connected && (this.me.admin || !(this.cfg.mix_locked || this.me.locked || this.desk.locked)))
	canRecall = $derived(this.canEdit && (this.me.admin || !this.cfg.recall_locked))
	layout: Layout = $derived(
		layout({ tracks: this.tracks, auxes: this.auxes, cfg: this.cfg, prefs: this.prefs, sends: this.sends, aux: this.auxKey }),
	)

	#ws: WebSocket | null = null
	#retry = 0
	#heard = 0
	/** Values the finger is on: the server's (older) echo must not pull them back. */
	#held = new Map<string, number>()
	#toastTimer = 0
	#duckTimer = 0
	#plussed: { at: number; srcs: Set<Key> } | null = null

	name = (k: Key) => this.tracks[k]?.name || k
	/** The loudest of these channels, null if the desk sends no meters. */
	meter = (srcs: Key[]) => (this.metering ? Math.max(-60, ...srcs.map((k) => this.meters[k] ?? -60)) : null)
	color = (k: Key) => this.tracks[k]?.color || '#8a94a0'

	say(text: string, more: Omit<Toast, 'text'> = {}) {
		this.toast = { text, ...more }
		clearTimeout(this.#toastTimer)
		this.#toastTimer = window.setTimeout(() => (this.toast = null), more.time ?? (more.action ? 12_000 : more.bad ? 6_000 : 2_500))
	}
	/** Runs something and tells the user if it fails. */
	async try<T>(f: () => Promise<T>): Promise<T | undefined> {
		try {
			return await f()
		} catch (e) {
			this.say(e instanceof ApiError ? e.message : errorText('internal'), { bad: true })
			if (!(e instanceof ApiError)) console.error(e)
		}
	}

	async start() {
		await this.loadSession()
		await this.#arrive()
		this.connect()
		const wake = () => {
			// A phone coming out of the pocket often still holds a dead connection.
			if (document.visibilityState === 'visible' && (!this.online || Date.now() - this.#heard > 6000)) this.connect()
		}
		document.addEventListener('visibilitychange', wake)
		window.addEventListener('online', wake)
		setInterval(() => {
			const silent = Date.now() - this.#heard
			this.hearing = silent < SILENCE
			if (!this.hearing && this.metering) this.meters = Object.fromEntries(Object.keys(this.meters).map((k) => [k, -60]))
			// Browsers take their time to connect again after a few failures: do not cut that short.
			if (this.#ws && silent > (this.#ws.readyState === WebSocket.OPEN ? 4000 : 12_000)) this.connect()
		}, 250)
	}

	/** Sent here from the IP of the server (home.ts). Whoever this device already knows stays. */
	async #arrive() {
		const id = arrived(location.hash)
		if (id === null) return
		// The icon must not keep this part of the address.
		history.replaceState(null, '', location.pathname)
		this.home = true
		if (this.device?.person) return
		await this.try(async () => {
			await api('POST', 'person', { id })
			await this.loadSession()
		})
	}

	async loadSession() {
		const s = await api<{ address: string | null; device: Device; people: Person[]; prefs: Prefs }>('GET', navigator.maxTouchPoints > 1 ? 'session?touch' : 'session')
		this.address = s.address
		this.device = s.device
		this.people = s.people
		this.prefs = s.prefs
		if (s.prefs.lang) setLang(s.prefs.lang)
		this.ready = true
		await this.loadPresets()
	}
	async loadPresets() {
		this.presets = this.device?.person ? await api<Preset[]>('GET', 'presets') : []
	}

	connect() {
		const old = this.#ws
		this.#ws = null
		old?.close()
		this.online = false
		this.meters = {}
		const ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/ws`)
		this.#ws = ws
		this.#heard = Date.now()
		this.#clock = 0
		ws.onopen = () => {
			if (this.#ws !== ws) return
			this.#retry = 0
			this.online = true
			if (this.auxKey) this.#bind(this.auxKey)
			if (this.#watching) this.watch(true)
		}
		ws.onmessage = (e) => this.#ws === ws && this.#receive(JSON.parse(e.data))
		ws.onclose = () => {
			if (this.#ws !== ws) return
			this.#ws = null
			this.online = false
			this.meters = {}
			const wait = Math.min(300 * 2 ** this.#retry++, 4000)
			setTimeout(async () => {
				if (this.#ws) return
				// The server may have forgotten this device (removed by the engineer).
				if (this.#retry > 1) await this.loadSession().catch(() => {})
				if (!this.#ws) this.connect()
			}, wait)
		}
	}

	#send(m: object) {
		if (this.#ws?.readyState === WebSocket.OPEN) this.#ws.send(JSON.stringify({ ...m, e: this.#epoch, s: this.#clock }))
	}
	/** Forget what is on its way: the desk has other values now. */
	#letGo() {
		this.turn++
		this.unlisten()
		this.#held.clear()
		this.#pending = {}
		this.#group = null
		this.#groupMoved = false
		this.#masterPending = null
		this.#eqPending = {}
	}

	#receive(m: any) {
		this.#heard = Date.now()
		this.hearing = true
		switch (m.t) {
			case 'tick':
				this.#clock = m.s
				break
			case 'world': {
				// The server was updated: this page belongs to the old one.
				if (this.server && m.server !== this.server) return location.reload()
				this.server = m.server
				const other = this.#session && m.desk.session && this.#session !== m.desk.session
				this.#session = m.desk.session || this.#session
				this.desk = m.desk
				this.me = m.me
				this.auxes = m.auxes
				this.tracks = m.tracks
				this.cfg = m.cfg
				this.demo = m.demo
				this.seen = true
				if (this.device && (m.me.admin !== this.device.admin || m.me.person?.id !== this.device.person?.id || m.me.person?.name !== this.device.person?.name)) {
					this.device = { ...this.device, admin: m.me.admin, person: m.me.person }
				}
				// Another show file: channel and aux numbers mean something else now.
				if (other) this.leave()
				else if (this.auxKey && m.auxes.length && !m.auxes.some((a: Aux) => a.key === this.auxKey)) this.guest ? this.endVisit() : this.leave()
				if (!this.auxKey) this.#resume()
				break
			}
			case 'mix':
				if (m.aux !== this.auxKey) break
				if (m.reset || m.e !== this.#epoch) this.#letGo()
				if (m.e !== this.#epoch) this.scene++
				this.#epoch = m.e
				this.sends = Object.fromEntries(Object.entries<any[]>(m.sends).map(([k, r]) => [k, this.#merge(k, r)]))
				break
			case 'sends': {
				if (m.aux !== this.auxKey) break
				const next = { ...this.sends }
				for (const [k, r] of Object.entries<any[]>(m.s)) next[k] = this.#merge(k, r)
				this.#showDucked(Object.keys(m.s), next)
				this.sends = next
				break
			}
			case 'master':
				if (m.aux !== this.auxKey) break
				// The curve only comes from the desk, so it has to follow while a finger moves a band.
				this.master = this.#isHeld('master') ? { ...this.master, solo: m.solo, curve: m.curve, cut: m.cut } : m
				break
			case 'meters':
				if (m.aux === this.auxKey) this.meters = { ...this.meters, ...m.m }
				break
			case 'board':
				this.board = m.a
				break
			case 'steps':
				if (m.aux === this.auxKey) [this.undoStep, this.redoStep] = [m.undo, m.redo]
				break
			case 'no_cue':
				// Not again with the next mix: the desk may have muted all others for a moment.
				this.setCue(false)
				this.say(t('no_cue'), { bad: true, time: 15_000 })
				break
			case 'presets':
				this.loadPresets().catch(() => {})
				break
			case 'recalled':
				if (Date.now() - this.#ownRecall > 5000) this.say(t('recalled_elsewhere'))
				break
		}
	}
	/** The aux this phone loaded a mix on, as long as that can be taken back. */
	undoable = $state<Key | null>(null)
	async undo(aux: Key) {
		this.ownRecall()
		this.toast = null
		if (!(await this.try(() => api('POST', 'undo', { aux })))) return
		this.undoable = null
		this.say(t('undone'))
	}
	#ownRecall = 0
	ownRecall() {
		this.#ownRecall = Date.now()
	}

	#isHeld = (id: string) => (this.#held.get(id) ?? 0) > Date.now()
	#hold = (id: string) => this.#held.set(id, Date.now() + 400)
	#merge(k: Key, [level, on, pan, width]: any[]): Send {
		const old = this.sends[k]
		if (!old) return { level, on, pan, width }
		return {
			level: this.#isHeld(`${k}/level`) ? old.level : level,
			on: this.#isHeld(`${k}/on`) ? old.on : on,
			pan: this.#isHeld(`${k}/pan`) ? old.pan : pan,
			width: this.#isHeld(`${k}/width`) ? old.width : width,
		}
	}
	#showDucked(changed: Key[], next: Record<Key, Send>) {
		const p = this.#plussed
		if (!p || Date.now() - p.at > 400) return
		const down = changed.filter((k) => !p.srcs.has(k) && next[k].level < (this.sends[k]?.level ?? -200))
		if (!down.length) return
		this.ducked = new Set(down)
		clearTimeout(this.#duckTimer)
		this.#duckTimer = window.setTimeout(() => (this.ducked = new Set()), 500)
	}

	// ─── Which mix ───────────────────────────────────────────────────────────

	open(aux: Aux, guest = false) {
		if (this.auxKey) this.#flush() // or what is still on its way would end up in the other mix
		// The own mix was open until now, no matter since when.
		if (guest && !this.guest && this.aux) this.#remember(this.aux)
		this.auxKey = aux.key
		this.guest = guest
		this.sends = {}
		this.master = NO_MASTER
		this.meters = {}
		this.undoStep = this.redoStep = null
		this.#held.clear()
		if (!guest) this.#remember(aux)
		this.offer = !guest
		this.#bind(aux.key)
	}
	#bind(aux: Key) {
		this.#send({ t: 'bind', aux, guest: this.guest, session: this.#session, cue: this.guest && this.cue })
	}
	#remember(aux: Aux) {
		localStorage.setItem('lautr.open', JSON.stringify({ aux: aux.key, name: aux.name, person: this.device?.person?.id, at: Date.now() }))
	}
	leave() {
		this.#close()
		localStorage.removeItem('lautr.open')
	}
	/** The engineer is through with somebody's mix: back to the own one, if there was one. */
	endVisit() {
		if (!this.guest) return
		this.#flush()
		this.#close()
		this.#resume()
	}
	#close() {
		this.unlisten()
		this.auxKey = null
		this.guest = false
		this.offer = false
		this.sends = {}
		this.#send({ t: 'bind', aux: null })
	}
	setCue(on: boolean) {
		this.cue = on
		if (on) localStorage.setItem(CUE, '1')
		else localStorage.removeItem(CUE)
	}
	/** The engineer looks at all monitors at once. */
	watch(on: boolean) {
		this.#watching = on
		if (!on) this.board = {}
		this.#send({ t: 'watch', on })
	}
	/** Same phone, same day: straight back into the mix. */
	#resume() {
		try {
			const o = JSON.parse(localStorage.getItem('lautr.open') ?? 'null')
			if (!o || Date.now() - o.at > SAME_DAY || !this.device?.person || o.person !== this.device.person.id) return
			const aux = this.auxes.find((a) => a.key === o.aux && a.name === o.name && a.mix)
			if (!aux) return
			this.open(aux)
			this.offer = false
		} catch {
			localStorage.removeItem('lautr.open')
		}
	}

	async setPerson(p: { id?: number; name?: string } | null) {
		await api('POST', 'person', p ?? {})
		this.leave()
		await this.loadSession()
		this.connect()
	}
	async setPrefs(p: Partial<Prefs>) {
		this.prefs = { ...this.prefs, ...p }
		if (this.device?.person) await this.try(() => api('PUT', 'prefs', this.prefs))
	}

	// ─── Changes ─────────────────────────────────────────────────────────────

	/** `held`: stops at 0 dB, only a tap lowers the others there (`plus_held` in the server). */
	plus(srcs: Key[], held = false) {
		if (!this.canEdit) return
		this.#plussed = { at: Date.now(), srcs: new Set(srcs) }
		this.#send({ t: 'plus', srcs, held })
	}
	/** Once for each person, when a fader has arrived at 0 dB: nobody would guess what + does from there. */
	hintPlus() {
		if (this.guest || this.prefs.plus || !this.device?.person) return
		this.setPrefs({ plus: true })
		this.say(t('hint_plus'), { time: 9000, action: { label: t('home_done'), run: () => {} } })
	}
	minus(srcs: Key[]) {
		if (this.canEdit) this.#send({ t: 'minus', srcs })
	}

	#pending: Record<Key, Partial<Send>> = {}
	#flushing = 0
	/** Shows a change at once and sends it, at most 30 times a second. */
	set(changes: Record<Key, Partial<Send>>) {
		if (!this.canEdit) return
		const next = { ...this.sends }
		for (const [k, c] of Object.entries(changes)) {
			if (!next[k]) continue
			next[k] = { ...next[k], ...c }
			// The desk switches a send on when its level leaves -inf.
			if (c.level !== undefined && c.on === undefined && !this.sends[k].on && this.sends[k].level <= -144 && c.level > -144) next[k].on = true
			for (const f of Object.keys(c)) this.#hold(`${k}/${f}`)
			this.#pending[k] = { ...this.#pending[k], ...c }
		}
		this.sends = next
		this.#later()
	}

	#group: { srcs: Key[]; base: Record<Key, number>; top: number; level: number } | null = null
	grip(srcs: Key[]) {
		const on = srcs.filter((k) => this.sends[k]?.on && this.sends[k].level > -144)
		const base = Object.fromEntries(on.map((k) => [k, this.sends[k].level]))
		this.#group = { srcs, base, top: Math.max(-144, ...Object.values(base)), level: 0 }
		this.#send({ t: 'grip', srcs })
	}
	moveGroup(level: number) {
		const g = this.#group
		if (!this.canEdit || !g || g.top <= -144) return
		g.level = Math.max(FLOOR, Math.min(this.cfg.max_level, level))
		const next = { ...this.sends }
		for (const [k, l] of Object.entries(g.base)) {
			next[k] = { ...next[k], level: Math.max(-143.9, Math.round((l + g.level - g.top) * 10) / 10) }
			this.#hold(`${k}/level`)
		}
		this.sends = next
		this.#groupMoved = true
		this.#later()
	}
	#groupMoved = false

	#later() {
		if (this.#flushing) return
		this.#flushing = window.setTimeout(this.#flush, 33)
	}
	#flush = () => {
		clearTimeout(this.#flushing)
		this.#flushing = 0
		if (this.#groupMoved && this.#group) this.#send({ t: 'move', level: this.#group.level })
		this.#groupMoved = false
		if (Object.keys(this.#pending).length) this.#send({ t: 'set', c: this.#pending })
		this.#pending = {}
		if (this.#masterPending) this.#send({ t: 'master', ...this.#masterPending })
		this.#masterPending = null
		for (const [band, v] of Object.entries(this.#eqPending)) this.#send({ t: 'eq', band: Number(band), ...v })
		this.#eqPending = {}
	}

	// ─── Back and forward ────────────────────────────────────────────────────

	#travel(m: object, over: Step | null) {
		if (!this.canEdit) return false
		// Another lock than for the faders: the way leads across a loaded mix.
		if ((over?.kind === 'load' || over?.kind === 'unload') && !this.canRecall) {
			this.say(t('recall_locked'), { bad: true })
			return false
		}
		this.#flush() // what is still on its way comes first
		this.#held.clear()
		this.#send(m)
		return true
	}
	/** Takes the last step back. */
	back = () => !!this.undoStep && this.#travel({ t: 'undo' }, this.undoStep)
	forward = () => !!this.redoStep && this.#travel({ t: 'redo' }, this.redoStep)
	/** To how it was right after this step, null = before all of them. */
	jump = (after: number | null) => this.#travel({ t: 'jump', after }, null)

	/** Everything to silence and to the middle. */
	reset() {
		const [aux, scene, before] = [this.auxKey, this.scene, this.undoStep?.id ?? null]
		if (!this.#travel({ t: 'reset', srcs: resettable(this.layout) }, null)) return
		// To before the reset, no matter what was moved since.
		const run = () => {
			this.toast = null
			if (this.auxKey === aux && this.scene === scene && this.jump(before)) this.say(t('undone'))
		}
		this.say(t('reset_done'), { action: { label: t('undo'), run } })
	}

	// ─── Listening to a single channel ───────────────────────────────────────

	#listenTimer = 0
	#listenEnd = 0
	/** Everything else is silent until `unlisten`. The server ends it by itself when it does not hear from us. */
	listen(srcs: Key[], name: string): boolean {
		if (!this.canEdit) return false
		if (!srcs.some((k) => audible(this.sends[k]))) {
			this.say(t('listen_silent', { name }))
			return false
		}
		this.unlisten()
		clearTimeout(this.#listenEnd)
		this.listenOver = false
		this.#flush()
		this.listening = new Set(srcs)
		this.listeningTo = name
		const tell = () => this.#send({ t: 'solo', srcs })
		tell()
		this.#listenTimer = window.setInterval(tell, 400)
		this.#listenEnd = window.setTimeout(() => {
			this.unlisten()
			this.listenOver = true
			this.#listenEnd = window.setTimeout(() => (this.listenOver = false), 4000)
		}, LISTEN_LONGEST)
		navigator.vibrate?.(12)
		return true
	}
	unlisten() {
		if (!this.listening) return
		clearInterval(this.#listenTimer)
		clearTimeout(this.#listenEnd)
		this.listening = null
		this.#send({ t: 'solo', srcs: [] })
	}

	muteGroup(srcs: Key[], on: boolean) {
		if (this.canEdit) this.#send({ t: 'group', srcs, on })
	}

	#masterPending: { gain?: number; mute?: boolean } | null = null
	#eqPending: Record<string, Partial<EqBand>> = {}
	setMaster(m: { gain?: number; mute?: boolean }) {
		if (!this.canEdit) return
		this.master = { ...this.master, ...m }
		this.#hold('master')
		this.#masterPending = { ...this.#masterPending, ...m }
		this.#later()
	}
	setEq(band: string, v: Partial<EqBand>) {
		if (!this.canEdit) return
		this.master = { ...this.master, eq: { ...this.master.eq, [band]: { ...this.master.eq[band], ...v } } }
		this.#hold('master')
		this.#eqPending[band] = { ...this.#eqPending[band], ...v }
		this.#later()
	}
	probe() {
		this.#send({ t: 'probe' })
	}
}

export const live = new Live()

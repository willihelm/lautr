/** Track address on the desk, "group.index": 0 inputs, 1 groups, 2 FX, 8 talkback, 12 link DCAs, 25 monitors. */
export type Key = string

export interface Track {
	name: string
	color: string
	color_id: number
	stereo: boolean
	links: number
}
export interface Send {
	level: number
	on: boolean
	pan: number
	width: number
}
export interface Aux {
	key: Key
	name: string
	/** nx = 360° (eMo IEM). null as long as the desk has not told us. */
	kind: 'nx' | 'stereo' | 'mono' | null
	/** Musicians may open it. */
	mix: boolean
	/** An in-ear bus by its name: never a source in another mix. */
	in_ear: boolean
	users: string[]
	/** Hidden for MyMon on this aux by the engineer in eMotion. */
	hidden: Key[]
}
export interface Slot {
	aux: Key
	vocal: Key
	me: Key | null
	vocal_name?: string
	me_name?: string
}
export interface Config {
	step: number
	max_level: number
	/** Upper limit of the aux master. */
	max_master: number
	quiet_default: number
	recall_locked: boolean
	mix_locked: boolean
	/** Auxes musicians do not see. */
	hidden_auxes: Key[]
	slots: Slot[]
	hidden: Key[]
	groups: {
		names: Record<string, string>
		custom: { id: string; name: string; color: string }[]
		assign: Record<Key, string>
		order: string[]
	}
}
/** A newer version of the server than the one running. */
export interface Release {
	version: string
	/** Everything since the running version, newest first. */
	changes: Change[]
}
/** What is new in one version. */
export interface Change {
	version: string
	/** 2026-12-30, or empty */
	date: string
	/** Markdown */
	notes: string
}
/** Copies of the mixes in a folder on the server computer. */
export interface BackupState {
	/** null: off */
	folder: string | null
	/** 0: never */
	at: number
	/** Why the last one did not work, see err_… in the texts. */
	error: string | null
}
export interface Person {
	id: number
	name: string
}
export interface Device {
	id: number
	label: string
	person: Person | null
	last_aux: string
	locked: boolean
	admin: boolean
	last_seen: number
}
export interface Preset {
	id: number
	person_id: number | null
	person: string | null
	name: string
	note: string
	kind: 'user' | 'auto'
	aux: string
	updated: number
}
/** Somebody else's mix: stored, or as it is right now on their aux. */
export interface Copy {
	title: string
	from: { copy: number } | { live: Key }
}
/** Something that was changed on this aux with the app, and can be taken back. */
export interface Step {
	id: number
	kind: 'drag' | 'tap' | 'switch' | 'load' | 'unload' | 'reset'
	/** What the finger was on. */
	srcs: Key[]
	time: number
	/** So many channels changed. */
	count: number
	/** Of the loudest source, before and after. */
	level: [number, number] | null
	on: boolean | null
	moved: boolean
	/** Others were changed as well: + from 0 dB on. */
	others: boolean
}
/** A source remembered over weeks: by name first, by number if the name is gone. */
export interface Ref {
	key: Key
	name: string
}
export interface OwnGroup {
	id: string
	name: string
	color: string
	members: Ref[]
}
/** A whole group as "me": drums, keys in stereo, voice and guitar. */
export interface GroupRef {
	group: string
	name: string
}
export interface Prefs {
	/** null: has none and does not want to be asked. */
	mine?: Ref | GroupRef | null
	hidden?: Ref[]
	/** Channels with a strip of their own in the overview, in this order. */
	favorites?: Ref[]
	groups?: OwnGroup[]
	lang?: 'de' | 'en'
	/** In the 360° view the distance is the volume. On unless it is false. */
	depth?: boolean
	/** In the 360° view dragging only changes the direction, never the volume. */
	level_lock?: boolean
	/** Has seen the introduction. */
	intro?: boolean
	/** Knows that + goes on at 0 dB: was told once, or has done it. */
	plus?: boolean
	/** Has seen the way to the home screen. */
	home?: boolean
}
/** Master of the aux. `curve` and `cut` are the EQ and the low / high cut as drawn by the desk, see eq.ts. */
export interface Master {
	gain: number | null
	mute: boolean | null
	/** On the headphones of the desk. */
	solo: boolean
	eq: Record<string, EqBand>
	curve: number[]
	cut: number[]
}
export interface EqBand {
	freq: number
	gain: number
	q: number
	on: boolean
}
export interface PlanRow {
	key: Key
	from: Send
	to: Send
	via: 'name' | 'number' | 'swap' | 'manual' | 'quiet'
	source: Key | null
	saved: string | null
}
export interface Plan {
	rows: PlanRow[]
	unplaced: (Send & { key: Key; name: string })[]
	untouched: Key[]
	slot_missing: boolean
	moved: boolean
	kept: Key[]
}

/** From the pan of a strip to the 360° view and back. */
export interface Visit {
	/** The dot to choose there, null for the whole content of an open group. */
	id: string | null
	srcs: Key[]
	/** Where it came from: the open group, and how far the strips were scrolled. */
	open: string | null
	left: number
}

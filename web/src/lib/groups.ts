import type { Aux, Config, GroupRef, Key, Prefs, Ref, Send, Track } from './types.ts'
import { FLOOR, MINUS_INF } from './fader.ts'

export interface Group {
	id: string
	name: string
	color: string
	members: Key[]
	own: boolean
}
export interface Layout {
	/** The musician's own channel, for singers their untuned ME channel. */
	mine: Key | null
	/** Or a whole group that is "me". It is also in `groups`, so that it can be opened. Never together with `mine`. */
	myGroup: Group | null
	/** Shown on their own in the overview. They also stay in their group. */
	favorites: Key[]
	groups: Group[]
	/** Everything that can be shown, before the musician hides something. */
	all: Key[]
}
interface Input {
	tracks: Record<Key, Track>
	auxes: Aux[]
	cfg: Config
	prefs: Prefs
	sends: Record<Key, Send>
	aux: Key | null
}

/** The colors to choose from for a group, the first one is the default. */
export const PALETTE = [
	'#dfe5ea', '#f0525a', '#f58a3c', '#f5c542', '#a8d84a', '#3fbf6b',
	'#35c4b5', '#4db8f0', '#5b82f0', '#9a70ec', '#e86cc0', '#b08968',
]

const PLACEHOLDER = /^((channel|chn|ch|group|grp|fx|link) ?\d+)?$/i
const ME = /\b(ME|Me)$/
const order = (k: Key) => {
	const [g, i] = k.split('.').map(Number)
	return g * 1000 + i
}
const byKey = (a: Key, b: Key) => order(a) - order(b)

/** A group of the desk: one signal with several channels already mixed. Our own groups only move faders. */
export const isBus = (k: Key) => k.startsWith('1.')

export const audible = (s?: Send) => !!s && s.on && s.level > FLOOR

/** On and not at -inf, however quiet. A group fader never takes a member to -inf, so these stay the same while it moves. */
const inPlay = (s?: Send) => !!s && s.on && s.level > MINUS_INF
/**
 * The channels that make up the place of their group. They must not depend on how loud the group is: its dot would jump
 * when it is pushed over the edge. With everything off it is those that come back with +.
 */
export function counting(srcs: Key[], sends: Record<Key, Send>): Key[] {
	const known = srcs.filter((k) => sends[k])
	return [known.filter((k) => inPlay(sends[k])), known.filter((k) => sends[k].level > MINUS_INF)].find((l) => l.length) ?? known
}

export function resolve(ref: Ref, tracks: Record<Key, Track>): Key | null {
	if (tracks[ref.key]?.name === ref.name) return ref.key
	const group = ref.key.split('.')[0] + '.'
	const same = Object.keys(tracks).find((k) => k.startsWith(group) && tracks[k].name === ref.name)
	return same ?? (tracks[ref.key] ? ref.key : null)
}

/** By name first, like `resolve`. The id of a group is its color or, if the musician made it, unique. */
function findGroup(ref: GroupRef, groups: Group[]): Group | null {
	const same = groups.find((g) => g.id === ref.group)
	if (same && (same.own || same.name === ref.name)) return same
	return groups.find((g) => !g.own && g.name === ref.name) ?? same ?? null
}

/** Name for the channels of one color: a group bus or a link DCA of that color, or the first channel. */
export function colorName(color: number, members: Key[], tracks: Record<Key, Track>, taken: Set<string>): string {
	const named = (group: string) =>
		Object.keys(tracks)
			.filter((k) => k.startsWith(group) && tracks[k].color_id === color && !PLACEHOLDER.test(tracks[k].name))
			.sort(byKey)
			.map((k) => tracks[k].name)
	const first = tracks[members[0]]?.name ?? ''
	if (members.length === 1) return first
	return [...named('12.'), ...named('1.'), first].find((n) => n && !taken.has(n)) ?? first
}

export function layout({ tracks, auxes, cfg, prefs, sends, aux }: Input): Layout {
	const inEar = new Set(auxes.filter((a) => a.in_ear).map((a) => a.key))
	const meChannels = new Set(cfg.slots.map((s) => s.me))
	const slot = cfg.slots.find((s) => s.aux === aux)
	const myRef = prefs.mine && 'group' in prefs.mine ? prefs.mine : null
	const chosen = prefs.mine && 'key' in prefs.mine ? resolve(prefs.mine, tracks) : null
	const atDesk = new Set(auxes.find((a) => a.key === aux)?.hidden)
	const want = slot?.me ?? slot?.vocal ?? (chosen && !atDesk.has(chosen) ? chosen : null)
	const mine = want && sends[want] ? want : null

	const liked = new Set((prefs.favorites ?? []).map((r) => resolve(r, tracks)))
	const all = Object.keys(sends)
		.filter((k) => {
			const t = tracks[k]
			if (!t || !/^(0|1|2|8)\./.test(k) || inEar.has(k) || cfg.hidden.includes(k) || atDesk.has(k)) return false
			// Untuned channels of other singers and unused channels only matter if they are in use. A group that is turned down keeps them.
			const special = PLACEHOLDER.test(t.name) || ((meChannels.has(k) || ME.test(t.name)) && k !== mine)
			return !special || liked.has(k) || inPlay(sends[k])
		})
		.sort(byKey)
	const hidden = new Set((prefs.hidden ?? []).map((r) => resolve(r, tracks)))
	const visible = all.filter((k) => !hidden.has(k))

	const favorites = [...liked].filter((k): k is Key => !!k && k !== mine && visible.includes(k))

	// The musician made these on purpose, so they come first.
	const own: Group[] = []
	for (const o of prefs.groups ?? []) {
		const m = o.members.map((r) => resolve(r, tracks)).filter((k): k is Key => !!k && !!sends[k] && !inEar.has(k) && !atDesk.has(k))
		if (m.length) own.push({ id: o.id, name: o.name, color: o.color, members: [...new Set(m)].sort(byKey), own: true })
	}
	// What is "me" has a fader of its own, so it is not in a group of the desk as well.
	const me = new Set(mine ? [mine] : own.find((o) => o.id === myRef?.group)?.members)

	const g = cfg.groups
	const members = new Map<string, Key[]>()
	for (const k of visible) {
		if (me.has(k)) continue
		const id = g.assign[k] ?? `c${tracks[k].color_id}`
		members.set(id, [...(members.get(id) ?? []), k])
	}
	const rank = (id: string, m: Key[]) => {
		const i = g.order.indexOf(id)
		return i >= 0 ? i - 1e6 : order(m[0])
	}
	const taken = new Set<string>(Object.values(g.names))
	const groups: Group[] = [...members]
		.sort((a, b) => rank(...a) - rank(...b))
		.map(([id, m]) => {
			const custom = g.custom.find((c) => c.id === id)
			const name = g.names[id] ?? custom?.name ?? colorName(tracks[m[0]].color_id, m, tracks, taken)
			taken.add(name)
			return { id, name, color: custom?.color ?? tracks[m[0]].color, members: m, own: false }
		})
	const list = [...own, ...groups]
	return { mine, myGroup: myRef && !mine ? findGroup(myRef, list) : null, favorites, groups: list, all }
}

/** "Me" among channels and groups: the id, and the channels. */
export const myId = (l: Layout): string | null => l.mine ?? l.myGroup?.id ?? null
export const myKeys = (l: Layout): Key[] => (l.mine ? [l.mine] : (l.myGroup?.members ?? []))

/** What a reset is about: every channel of the musician, also those they do not look at. Not talkback, somebody may have to reach them. */
export const resettable = (l: Layout): Key[] => [...new Set([...l.all, ...myKeys(l), ...l.groups.flatMap((g) => g.members)])].filter((k) => !k.startsWith('8.'))

/** What the overview shows besides "me": a favorite that is alone in its group would be there twice. */
export const overview = (l: Layout) => l.groups.filter((g) => g !== l.myGroup && (g.own || g.members.length > 1 || !l.favorites.includes(g.members[0])))

/** A group fader shows its loudest member. */
export function groupState(members: Key[], sends: Record<Key, Send>): { level: number; on: boolean } {
	const on = members.map((k) => sends[k]).filter((s) => s?.on)
	return { on: on.length > 0, level: on.reduce((m, s) => Math.max(m, s.level), MINUS_INF) }
}

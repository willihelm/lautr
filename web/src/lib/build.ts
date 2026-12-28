// Building a mix from silence, one source after the other.

import { audible, myId, myKeys, type Layout } from './groups.ts'
import type { Key, Send } from './types.ts'

export interface Part {
	id: string
	name: string
	color: string
	srcs: Key[]
	/** The musician's own channel or group. */
	mine: boolean
	/** As it was before: the balance inside a group stays. Empty if nothing was to be heard. */
	was: Record<Key, number>
	visited: boolean
}
type Changes = Record<Key, Partial<Send>>

const isInput = (k: Key) => k.startsWith('0.')

/**
 * The own channel or group first, then the groups as in the overview. Groups made by the musician would come twice.
 * What was not in the mix before is only offered at the end (`rest`), unless the mix is empty.
 */
export function parts(l: Layout, sends: Record<Key, Send>, me: { name: string; color: string }): { list: Part[]; rest: Part[] } {
	const part = (id: string, name: string, color: string, srcs: Key[], mine = false): Part => ({
		id, name, color, srcs, mine, visited: false,
		was: Object.fromEntries(srcs.filter((k) => audible(sends[k])).map((k) => [k, sends[k].level])),
	})
	const groups = l.groups.filter((g) => !g.own && g !== l.myGroup).map((g) => part(g.id, g.name, g.color, g.members))
	const heard = (p: Part) => Object.keys(p.was).length > 0
	const empty = !groups.some(heard)
	const wanted = (p: Part) => (empty ? p.srcs.some(isInput) : heard(p))
	const id = myId(l)
	const own = id ? [part(id, me.name, me.color, myKeys(l), true)] : []
	return { list: [...own, ...groups.filter(wanted)], rest: groups.filter((p) => !wanted(p)) }
}

/** Silence, except for the own channel or group. What the musician does not see here (hidden, talkback) stays as it is. */
export function silence(list: Part[], sends: Record<Key, Send>): Changes {
	return Object.fromEntries(list.filter((p) => !p.mine).flatMap((p) => p.srcs).filter((k) => !k.startsWith('8.') && sends[k]?.on).map((k) => [k, { on: false }]))
}

/** Comes in with its loudest channel at `start` or as loud as it was, whichever is quieter. */
export function enter(p: Part, start: number): Changes {
	const heard = Object.keys(p.was)
	if (p.mine && heard.length) return {}
	// A group bus next to its channels would be the same sound twice.
	const inputs = p.srcs.filter(isInput)
	if (!heard.length) return Object.fromEntries((inputs.length ? inputs : p.srcs).map((k) => [k, { level: start, on: true }]))
	const down = Math.min(0, start - Math.max(...Object.values(p.was)))
	return Object.fromEntries(heard.map((k) => [k, { level: Math.round((p.was[k] + down) * 10) / 10, on: true }]))
}

/** Not wanted: off, with the level it had. */
export function leaveOut(p: Part): Changes {
	return Object.fromEntries(p.srcs.map((k) => [k, k in p.was ? { on: false, level: p.was[k] } : { on: false }]))
}

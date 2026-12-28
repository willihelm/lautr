// Where channels sit, and moving several of them together.

import { fromAngle, meanAngle, toAngle } from './fader.ts'
import { audible } from './groups.ts'
import { live } from './live.svelte.ts'
import { t } from './i18n.svelte.ts'
import type { Key } from './types.ts'

export type Angles = Record<Key, number>
const nx = () => live.aux?.kind === 'nx'

export const angleOf = (k: Key) => toAngle(live.sends[k].pan, nx())
export const anglesOf = (srcs: Key[]): Angles => Object.fromEntries(srcs.filter((k) => live.sends[k]).map((k) => [k, angleOf(k)]))
/** Silent channels do not pull on the position of their group. */
export function heard(srcs: Key[]): Key[] {
	const known = srcs.filter((k) => live.sends[k])
	const on = known.filter((k) => audible(live.sends[k]))
	return on.length ? on : known
}
export const middle = (srcs: Key[], at: Angles) => meanAngle(heard(srcs).map((k) => at[k] ?? 0))

/** Where that is, in words. */
export function placeText(angle: number): string {
	const a = Math.round(nx() ? angle : angle / 2)
	const side = a < 0 ? t('left') : t('right')
	if (!nx()) return a === 0 ? t('center') : `${Math.abs(a)} ${side}`
	if (a === 0) return t('front')
	if (Math.abs(a) === 180) return t('behind')
	return `${Math.abs(a)}° ${side}`
}

/** Width of a single stereo channel, null for everything that has none. */
export const widthOf = (srcs: Key[]) => (srcs.length === 1 && live.tracks[srcs[0]]?.stereo ? (live.sends[srcs[0]]?.width ?? null) : null)

/** Moves everything by the same angle from where it was. On a stereo bus it stops at the sides. */
export function turn(start: Angles, by: number) {
	const to = (a: number) => (nx() ? a + by : Math.max(-90, Math.min(90, a + by)))
	live.set(Object.fromEntries(Object.entries(start).map(([k, a]) => [k, { pan: fromAngle(to(a), nx()) }])))
}

/** What the 360° view shows as one dot: a channel or a whole group. */
export interface Dot {
	id: string
	name: string
	color: string
	srcs: Key[]
	angle: number
	level: number
	on: boolean
	/** Not shown, unless it falls silent while it is dragged. */
	idle?: boolean
}
export function makeDot(id: string, name: string, color: string, srcs: Key[]): Dot {
	const count = heard(srcs)
	return {
		id, name, color, srcs, on: count.some((k) => audible(live.sends[k])),
		angle: middle(srcs, anglesOf(srcs)),
		level: Math.max(...count.map((k) => live.sends[k].level)),
	}
}
export const dotOf = (k: Key) => makeDot(k, live.name(k), live.color(k), [k])

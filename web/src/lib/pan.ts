// Where channels sit, and moving several of them together.

import { fromAngle, meanAngle, toAngle } from './fader.ts'
import { audible } from './groups.ts'
import { live } from './live.svelte.ts'
import type { Key } from './types.ts'

export type Angles = Record<Key, number>
const nx = () => live.aux?.kind === 'nx'

export const angleOf = (k: Key) => toAngle(live.sends[k].pan, nx(), live.cfg.positive_is_left)
export const anglesOf = (srcs: Key[]): Angles => Object.fromEntries(srcs.filter((k) => live.sends[k]).map((k) => [k, angleOf(k)]))
/** Silent channels do not pull on the position of their group. */
export function heard(srcs: Key[]): Key[] {
	const known = srcs.filter((k) => live.sends[k])
	const on = known.filter((k) => audible(live.sends[k]))
	return on.length ? on : known
}
export const middle = (srcs: Key[], at: Angles) => meanAngle(heard(srcs).map((k) => at[k] ?? 0))

/** Width of a single stereo channel, null for everything that has none. */
export const widthOf = (srcs: Key[]) => (srcs.length === 1 && live.tracks[srcs[0]]?.stereo ? (live.sends[srcs[0]]?.width ?? null) : null)

/** Moves everything by the same angle from where it was. On a stereo bus it stops at the sides. */
export function turn(start: Angles, by: number) {
	const to = (a: number) => (nx() ? a + by : Math.max(-90, Math.min(90, a + by)))
	live.set(Object.fromEntries(Object.entries(start).map(([k, a]) => [k, { pan: fromAngle(to(a), nx(), live.cfg.positive_is_left) }])))
}

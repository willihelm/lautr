// Which channel started to play just now?

import type { Key } from './types.ts'

export interface Heard {
	/** The quietest it has been since we listen. */
	quiet: number
	/** Lights up until then. */
	until: number
	on: boolean
}
/** Louder than this is somebody playing, not the noise of a stage. */
const PLAYING = -42
/** So much louder than before: a pad that goes on all the time does not count. */
const RISE = 15
const GLOW = 1200

export function lit(old: Record<Key, Heard>, meters: Record<Key, number>, keys: Key[], now: number): Record<Key, Heard> {
	return Object.fromEntries(
		keys.map((k) => {
			const db = meters[k] ?? -60
			const quiet = Math.min(db, old[k]?.quiet ?? db)
			const until = db > PLAYING && db - quiet >= RISE ? now + GLOW : (old[k]?.until ?? 0)
			return [k, { quiet, until, on: until > now }]
		}),
	)
}

// The engineer's part of the app by its address, so that back, forward and reload of the browser lead where one
// expects: all monitors as tiles, behind them the settings and the mix of a person.
import type { Aux } from './types.ts'

export const TILES = '#/admin'
export const SETTINGS = '#/admin/settings'
const MIX = '#/admin/mix/'

/** Somebody's mix. With the name: in another show file the same number is another monitor. */
export const mixOf = (a: Pick<Aux, 'key' | 'name'>) => MIX + encodeURIComponent(`${a.key} ${a.name}`)
export const isMix = (hash: string) => hash.startsWith(MIX)
export const isTech = (hash: string) => hash === TILES || hash.startsWith(`${TILES}/`)

/** From the tiles to what is behind them. */
export function go(to: string) {
	location.hash = to
	history.replaceState({ tiles: true }, '')
}
/** Back to the tiles. A real step back, or the way back would get longer with every mix the engineer looks at. */
export function toTiles() {
	if (!history.state?.tiles) return location.replace(TILES)
	// A second tap must not go back once more, out of the tiles.
	history.replaceState(null, '')
	history.back()
}

/** Where this device was the last time: an engineer who also plays may start with either. */
const LAST = 'monmix.tech'
export const wasTech = () => localStorage.getItem(LAST) !== null
export const setTech = (on: boolean) => (on ? localStorage.setItem(LAST, '1') : localStorage.removeItem(LAST))

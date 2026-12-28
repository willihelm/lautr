// The picture around the head: where the dots go, and how far away which volume is.

import { position } from './fader.ts'

/** Without depth all dots sit on this ring. */
export const RING = 158
/** With depth: the edge (silent) and the closest place (+10 dB). */
export const OUT = 180
export const IN = 50
/** Dots may cover each other a little: this close, as a part of the distance at which they only touch. In the room is more space. */
export const CLOSE = 0.72
const CLOSE_IN_ROOM = 0.9

export const radiusOf = (db: number) => OUT - (OUT - IN) * position(db)
/** The other way round: a place on the fader, for `levelAt`. */
export const reach = (r: number) => Math.max(0, Math.min(1, (OUT - r) / (OUT - IN)))

export interface Disc {
	x: number
	y: number
	r: number
}
/** How far from its true place a dot is drawn: closer or further away, and around the head in degrees. */
export interface Spot {
	dr: number
	off: number
}

export const HERE: Spot = { dr: 0, off: 0 }
const LANES = 3
const LANE = 36
interface Try extends Spot {
	cost: number
}
/** Who sits on the ring is exactly there. The others wait inside, with a line to their place. */
const onRing: Try[] = []
for (let lane = 0; lane < LANES; lane++)
	for (let off = -88; off <= 88; off += 4) onRing.push({ dr: -lane * LANE, off, cost: Math.abs(off) + (lane ? lane * 18 : off ? 90 : 0) })
/** Here `off` is still a length. To the side is better than closer: that would look louder. */
const inRoom: Try[] = []
for (let dr = -60; dr <= 60; dr += 10) for (let off = -150; off <= 150; off += 10) inRoom.push({ dr, off, cost: Math.hypot(off, dr * 1.5) })
for (const list of [onRing, inRoom]) list.sort((a, b) => a.cost - b.cost)

/** Who gets a place first: what was moved last, then the own channel, then the loud ones. */
export function inOrder<T extends { id: string; level: number }>(list: T[], recent: string[], mine: string | null): T[] {
	const rank = (d: T) => (recent.includes(d.id) ? recent.indexOf(d.id) : recent.length + Number(d.id !== mine))
	return list.toSorted((a, b) => rank(a) - rank(b) || b.level - a.level)
}

/** The nearest spot to (angle, radius) for a dot of size r that does not cover the others much. */
export function free(angle: number, radius: number, r: number, taken: Disc[], depth: boolean): Spot {
	for (const c of depth ? inRoom : onRing) {
		const to = radius + c.dr
		if (depth && c.cost && (to < IN - 2 || to > OUT)) continue
		const off = depth ? (c.off / Math.max(to, 1)) * (180 / Math.PI) : c.off
		const a = ((angle + off) * Math.PI) / 180
		const [x, y] = [200 + to * Math.sin(a), 200 - to * Math.cos(a)]
		if (!taken.some((q) => Math.hypot(x - q.x, y - q.y) < (r + q.r) * (depth ? CLOSE_IN_ROOM : CLOSE))) return c.cost ? { dr: c.dr, off } : HERE
	}
	return HERE
}

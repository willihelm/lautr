export const MINUS_INF = -144
export const FLOOR = -60

/** Fader travel like on a console: fine around 0 dB, coarse at the bottom. */
const LAW: [db: number, pos: number][] = [
	[MINUS_INF, 0],
	[FLOOR, 0.03],
	[-40, 0.15],
	[-30, 0.25],
	[-20, 0.4],
	[-10, 0.58],
	[0, 0.78],
	[10, 1],
]

function interpolate(v: number, from: 0 | 1): number {
	const to = from === 0 ? 1 : 0
	if (v <= LAW[0][from]) return LAW[0][to]
	for (let i = 1; i < LAW.length; i++) {
		const a = LAW[i - 1]
		const b = LAW[i]
		if (v <= b[from]) return a[to] + ((v - a[from]) / (b[from] - a[from])) * (b[to] - a[to])
	}
	return LAW[LAW.length - 1][to]
}

export const position = (db: number) => interpolate(db, 0)
/** Below the last mark there is only "off". */
export function levelAt(pos: number): number {
	const db = interpolate(pos, 1)
	return db < FLOOR ? MINUS_INF : Math.round(db * 10) / 10
}

const METER_FLOOR = -60
/** Length of a meter, 0 to 1: even steps from -60 dB to 0 dB (full scale). */
export const meterPos = (db: number) => Math.max(0, Math.min(1, 1 - db / METER_FLOOR))
/** This close to full scale it is about to distort. */
export const tooLoud = (db: number) => db >= -1

export function dB(level: number): string {
	if (level <= MINUS_INF + 0.05 || level < -100) return '−∞'
	const v = Math.round(level * 10) / 10
	return (v > 0 ? '+' : v < 0 ? '−' : '') + Math.abs(v).toFixed(1)
}

/** Black or white, whichever is easier to read on this color. */
export function inkOn(hex: string): string {
	const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))
	const l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
	return 1.05 / (l + 0.05) > (l + 0.05) / 0.05 ? '#fff' : '#000'
}

/** Angle on the circle for a pan value: 0 = front, clockwise. A stereo bus uses the front half. */
export function toAngle(pan: number, nx: boolean, positiveIsLeft: boolean): number {
	if (!nx) return pan * 2
	return positiveIsLeft ? -pan : pan
}
export function fromAngle(deg: number, nx: boolean, positiveIsLeft: boolean): number {
	const d = wrap(deg)
	if (nx) return Math.round((positiveIsLeft ? -d : d) * 10) / 10
	// Behind the head there is nothing on a stereo bus: the side stays, hard panned.
	return Math.round((Math.max(-90, Math.min(90, d)) / 2) * 10) / 10
}
export function wrap(deg: number): number {
	const d = ((((deg + 180) % 360) + 360) % 360) - 180
	return d === -180 ? 180 : d
}
/** Part of a circle for the width of a stereo channel: full width reaches `full` degrees to each side. A picture, not a measurement. */
export function widthArc(x: number, y: number, r: number, angle: number, width: number, full = 45): string {
	const p = (deg: number) => {
		const a = (deg * Math.PI) / 180
		return `${(x + r * Math.sin(a)).toFixed(2)} ${(y - r * Math.cos(a)).toFixed(2)}`
	}
	const half = full * Math.min(1, Math.abs(width))
	return `M${p(angle - half)}A${r} ${r} 0 ${half > 90 ? 1 : 0} 1 ${p(angle + half)}`
}
/** Angle of a pointer around the middle of an element, 0 = up, clockwise. */
export function pointerAngle(el: Element, e: PointerEvent): number {
	const b = el.getBoundingClientRect()
	return (Math.atan2(e.clientX - (b.left + b.width / 2), -(e.clientY - (b.top + b.height / 2))) * 180) / Math.PI
}
/** Middle of several angles, taking the shorter way around. */
export function meanAngle(degs: number[]): number {
	const r = degs.map((d) => (d * Math.PI) / 180)
	const x = r.reduce((s, a) => s + Math.sin(a), 0)
	const y = r.reduce((s, a) => s + Math.cos(a), 0)
	if (Math.hypot(x, y) < 1e-6) return 0
	return (Math.atan2(x, y) * 180) / Math.PI
}

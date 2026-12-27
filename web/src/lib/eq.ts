// Axes of the EQ curves as the desk sends them: 16 Hz to 21357 Hz on a log scale, -18 to +18 dB.
// The desk also stops a band at these values.
export const F_MIN = 16
export const F_MAX = 21357
export const G_MAX = 18

const SPAN = Math.log(F_MAX / F_MIN)
const within = (v: number, low: number, high: number) => Math.max(low, Math.min(high, v))

/** 0 = left edge, 1 = right edge. */
export const freqPos = (f: number) => Math.log(within(f, F_MIN, F_MAX) / F_MIN) / SPAN
export const freqAt = (pos: number) => Math.round(F_MIN * Math.exp(within(pos, 0, 1) * SPAN))
/** 0 = top, 1 = bottom. */
export const gainPos = (db: number) => (G_MAX - within(db, -G_MAX, G_MAX)) / (2 * G_MAX)
/** Steps of 0.5 dB are plenty for a finger. */
export const gainStep = (db: number) => within(Math.round(db * 2) / 2, -G_MAX, G_MAX)

/** Q of the desk goes from 0.05 to 6.5, also on a log scale. 0 = widest, 1 = narrowest. */
const [Q_MIN, Q_MAX] = [0.05, 6.5]
export const qPos = (q: number) => Math.log(within(q, Q_MIN, Q_MAX) / Q_MIN) / Math.log(Q_MAX / Q_MIN)
export const qAt = (pos: number) => Math.round(Q_MIN * (Q_MAX / Q_MIN) ** within(pos, 0, 1) * 100) / 100

/** A band as LV1 has it in a new session. */
const FREQS: Record<string, number> = { 1: 92, 2: 351, 3: 2890, 4: 10992 }
export const fresh = (band: string) => ({ gain: 0, q: 0.8, on: true, ...(FREQS[band] ? { freq: FREQS[band] } : {}) })

/** EQ and cuts in one curve, as they are heard. No points = flat. */
export const sum = (a: number[], b: number[]) => (a.length < b.length ? b : a).map((_, i) => (a[i] ?? 0) + (b[i] ?? 0))

/** Line through evenly spaced points in dB, `top` is the upper edge. No points = flat. Steep cuts leave the picture at the bottom. */
export function curvePath(db: number[], width: number, height: number, top = G_MAX): string {
	const y = (v: number) => (((top - v) / (2 * top)) * height).toFixed(2)
	if (db.length < 2) return `M0 ${y(0)}H${width}`
	return 'M' + db.map((v, i) => `${((i / (db.length - 1)) * width).toFixed(1)} ${y(v)}`).join('L')
}

/** "1500", "1,5k" or "1.5 kHz" */
export function parseHz(text: string): number | null {
	const m = /^\s*(\d+(?:[.,]\d+)?)\s*(k?)(?:hz)?\s*$/i.exec(text)
	if (!m) return null
	return Math.round(within(Number(m[1].replace(',', '.')) * (m[2] ? 1000 : 1), F_MIN, F_MAX))
}

/** The scroll position to rest at: the start of a strip or the very end, whichever is closest. */
export const rest = (left: number, starts: number[], max: number) =>
	[...starts.filter((s) => s < max), max].reduce((a, b) => (Math.abs(b - left) < Math.abs(a - left) ? b : a))

/** How long the row has to stand still before it moves to its place. */
const STILL = 120
/** A trackpad does not say whether the fingers are still on it, so a short stop must not count. */
const STILL_WHEEL = 400
const GLIDE = 180

/**
 * Lets a sideways scrolling row come to rest at the start of a child, but only once no finger is on it
 * and it has run out. CSS scroll snapping cannot promise that: browsers also snap under the finger,
 * for example at the ends. Any new input wins at once, which a smooth `scrollTo` does not promise either.
 */
export const snap = (node: HTMLElement) => {
	let held = false
	let wheel = -Infinity
	let frame = 0

	const target = () => {
		const lefts = Array.from(node.children, (c) => c.getBoundingClientRect().left)
		return rest(node.scrollLeft, lefts.map((x) => x - lefts[0]), node.scrollWidth - node.clientWidth)
	}
	const stop = () => {
		cancelAnimationFrame(frame)
		frame = 0
	}
	/** Looks at every frame instead of using a timer: on a busy phone that would fire before the late scroll events. */
	const watch = () => {
		if (frame || held) return
		let last = node.scrollLeft
		let since = performance.now()
		let frames = 0
		const look = (now: number) => {
			if (node.scrollLeft !== last) {
				last = node.scrollLeft
				since = now
				frames = 0
			}
			if (++frames > 5 && now - since >= STILL && now - wheel >= STILL_WHEEL) return glide()
			frame = requestAnimationFrame(look)
		}
		frame = requestAnimationFrame(look)
	}
	const glide = () => {
		frame = 0
		const from = node.scrollLeft
		const by = target() - from
		if (Math.abs(by) < 1) return
		if (matchMedia('(prefers-reduced-motion: reduce)').matches) return void (node.scrollLeft = from + by)
		const start = performance.now()
		const step = (now: number) => {
			const x = Math.max(0, Math.min(1, (now - start) / GLIDE))
			node.scrollLeft = from + by * (1 - (1 - x) ** 3)
			frame = x < 1 ? requestAnimationFrame(step) : 0
		}
		frame = requestAnimationFrame(step)
	}

	const touch = (e: TouchEvent) => {
		held = Array.from(e.touches).some((t) => node.contains(t.target as Node))
		stop()
		watch()
	}
	const wheeled = () => {
		wheel = performance.now()
		stop()
		watch()
	}
	const touches = ['touchstart', 'touchend', 'touchcancel'] as const
	for (const e of touches) node.addEventListener(e, touch, { passive: true })
	node.addEventListener('wheel', wheeled, { passive: true })
	node.addEventListener('scroll', watch, { passive: true })
	return () => {
		stop()
		for (const e of touches) node.removeEventListener(e, touch)
		node.removeEventListener('wheel', wheeled)
		node.removeEventListener('scroll', watch)
	}
}

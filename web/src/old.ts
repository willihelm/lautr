// What Safari 12 is missing (iPad Air 1, iPhone 5s and 6 end there). Has to be imported first.
// Does nothing in newer browsers.
import './old.css'

/* eslint-disable @typescript-eslint/no-explicit-any */
const add = (on: any, name: string, value: unknown) => {
	if (!(name in on)) Object.defineProperty(on, name, { value, configurable: true, writable: true })
}
add(window, 'globalThis', window)
add(window, 'queueMicrotask', (f: () => void) => void Promise.resolve().then(f))
add(window, 'structuredClone', (v: unknown) => (v === undefined ? v : JSON.parse(JSON.stringify(v))))
add(Object, 'fromEntries', (entries: Iterable<[string, unknown]>) => {
	const o: Record<string, unknown> = {}
	for (const [k, v] of entries) o[k] = v
	return o
})
add(Array.prototype, 'toSorted', function (this: unknown[], by?: (a: unknown, b: unknown) => number) {
	return this.slice().sort(by)
})
add(String.prototype, 'replaceAll', function (this: string, what: string | RegExp, by: any) {
	return typeof what === 'string' ? this.split(what).join(by) : this.replace(what, by)
})

// `gap` is known for grids, but does nothing in a flexbox, and CSS cannot ask for that.
const probe = document.createElement('div')
probe.style.cssText = 'display:flex;flex-direction:column;row-gap:1px;position:absolute;visibility:hidden'
probe.appendChild(document.createElement('div'))
probe.appendChild(document.createElement('div'))
document.body.appendChild(probe)
if (probe.scrollHeight !== 1) document.documentElement.classList.add('no-gap')
document.body.removeChild(probe)

// Pointer events out of touches. `data-touch` says what `touch-action` says in newer browsers: which
// movements belong to the browser (scrolling). Everything without it scrolls.
if (!('PointerEvent' in window)) {
	const captured = new Map<number, Element>()
	const proto = Element.prototype as any
	proto.setPointerCapture = function (id: number) {
		captured.set(id, this)
	}
	proto.releasePointerCapture = (id: number) => void captured.delete(id)
	proto.hasPointerCapture = function (id: number) {
		return captured.get(id) === this
	}

	const follow = (target: Element, first: Touch) => {
		const id = first.identifier
		const fire = (type: string, t: Touch) => {
			const e = new MouseEvent(type, { bubbles: true, cancelable: true, view: window, clientX: t.clientX, clientY: t.clientY, button: 0 })
			for (const [k, value] of Object.entries({ pointerId: id, pointerType: 'touch', isPrimary: true })) Object.defineProperty(e, k, { value })
			;(captured.get(id) ?? target).dispatchEvent(e)
		}
		const mine = (e: TouchEvent) => Array.from(e.changedTouches).find((t) => t.identifier === id)
		const own = target.closest('[data-touch]')?.getAttribute('data-touch')
		let ours: boolean | null = own === 'none' ? true : null

		const move = (e: TouchEvent) => {
			const t = mine(e)
			if (!t) return
			const [dx, dy] = [Math.abs(t.clientX - first.clientX), Math.abs(t.clientY - first.clientY)]
			// Somebody already keeps the browser from scrolling.
			if (ours === null && own && e.defaultPrevented) ours = true
			if (ours === null && own && (dx || dy)) ours = own === 'pan-x' ? dy >= dx : dx >= dy
			if (ours) {
				if (e.cancelable) e.preventDefault()
				fire('pointermove', t)
			} else if (own ? ours === false : Math.hypot(dx, dy) > 10) {
				stop('pointercancel', t)
			}
		}
		const end = (e: TouchEvent) => {
			const t = mine(e)
			if (t) stop(e.type === 'touchend' ? 'pointerup' : 'pointercancel', t)
		}
		const stop = (type: string, t: Touch) => {
			target.removeEventListener('touchmove', move as EventListener)
			target.removeEventListener('touchend', end as EventListener)
			target.removeEventListener('touchcancel', end as EventListener)
			fire(type, t)
			captured.delete(id)
		}
		// On the element itself: touches stay with it, even if it leaves the page meanwhile.
		target.addEventListener('touchmove', move as EventListener, { passive: false })
		target.addEventListener('touchend', end as EventListener)
		target.addEventListener('touchcancel', end as EventListener)
		fire('pointerdown', first)
	}
	document.addEventListener('touchstart', (e) => Array.from(e.changedTouches).forEach((t) => follow(t.target as Element, t)), { passive: true, capture: true })
}

import { live } from './live.svelte.ts'
import type { Key } from './types.ts'

/** So long a finger has to stay before everything else goes silent. */
export const LISTEN_AFTER = 380

/** Hold to hear only this. A tap stays a tap, and a swipe that starts here scrolls. */
export const listen = (srcs: () => Key[], name: () => string) => (node: HTMLElement) => {
	let timer = 0
	let on = false
	let heard = false
	const start = () => {
		on = heard = live.listen(srcs(), name())
	}
	const stop = () => {
		clearTimeout(timer)
		if (on) live.unlisten()
		on = false
	}
	const down = (e: PointerEvent) => {
		if (e.button !== 0) return
		stop()
		heard = false
		timer = window.setTimeout(start, LISTEN_AFTER)
	}
	// Letting go is no tap.
	const click = (e: Event) => {
		if (heard) e.stopPropagation()
		heard = false
	}
	const menu = (e: Event) => e.preventDefault()
	const ends = ['pointerup', 'pointercancel', 'pointerleave', 'blur']
	node.addEventListener('pointerdown', down)
	node.addEventListener('click', click)
	node.addEventListener('contextmenu', menu)
	ends.forEach((e) => node.addEventListener(e, stop))
	document.addEventListener('visibilitychange', stop)
	window.addEventListener('blur', stop)
	return () => {
		stop()
		node.removeEventListener('pointerdown', down)
		node.removeEventListener('click', click)
		node.removeEventListener('contextmenu', menu)
		ends.forEach((e) => node.removeEventListener(e, stop))
		document.removeEventListener('visibilitychange', stop)
		window.removeEventListener('blur', stop)
	}
}

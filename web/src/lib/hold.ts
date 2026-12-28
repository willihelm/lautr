/** Up or down this far on a button inside a fader is a drag, no tap: more than a thumb moves while it holds still. */
export const SLIP = 8
/** Held this long it repeats, slow enough to hear each step and let go in time. In ms. */
const AFTER = 450
const EVERY = 250

/**
 * Button that acts on a tap and repeats while it is held. A swipe that starts on it does nothing.
 * `action` hears whether it is a repeat of a held button.
 * `inFader`: from `SLIP` on the finger drags the fader below, the button lets go.
 */
export const hold = (action: (held: boolean) => void, inFader = false) => (node: HTMLElement) => {
	let y = 0
	let start = 0
	let repeat = 0
	let repeated = false
	const stop = () => {
		clearTimeout(start)
		clearInterval(repeat)
	}
	const down = (e: PointerEvent) => {
		if (e.button !== 0 || (node as HTMLButtonElement).disabled) return
		stop()
		repeated = false
		y = e.clientY
		start = window.setTimeout(() => {
			repeated = true
			action(true)
			repeat = window.setInterval(() => {
				if ((node as HTMLButtonElement).disabled) return stop()
				action(true)
			}, EVERY)
		}, AFTER)
	}
	const move = (e: PointerEvent) => {
		if (!inFader || (e.pointerType === 'mouse' && !e.buttons) || Math.abs(e.clientY - y) < SLIP) return
		stop()
		repeated = true
	}
	const click = (e: MouseEvent) => {
		// Without `detail` it comes from the keyboard, no finger was there.
		if (!repeated || !e.detail) action(false)
		repeated = false
	}
	const menu = (e: Event) => e.preventDefault()
	node.addEventListener('pointerdown', down)
	node.addEventListener('pointermove', move)
	node.addEventListener('click', click)
	node.addEventListener('contextmenu', menu)
	for (const e of ['pointerup', 'pointercancel', 'pointerleave', 'blur']) node.addEventListener(e, stop)
	document.addEventListener('visibilitychange', stop)
	window.addEventListener('blur', stop)
	return () => {
		stop()
		node.removeEventListener('pointerdown', down)
		node.removeEventListener('pointermove', move)
		node.removeEventListener('click', click)
		node.removeEventListener('contextmenu', menu)
		for (const e of ['pointerup', 'pointercancel', 'pointerleave', 'blur']) node.removeEventListener(e, stop)
		document.removeEventListener('visibilitychange', stop)
		window.removeEventListener('blur', stop)
	}
}

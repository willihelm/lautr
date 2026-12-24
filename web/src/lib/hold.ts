/** Button that acts on a tap and repeats while it is held. A swipe that starts on it does nothing. */
export const hold = (action: () => void) => (node: HTMLElement) => {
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
		start = window.setTimeout(() => {
			repeated = true
			action()
			repeat = window.setInterval(() => {
				if ((node as HTMLButtonElement).disabled) return stop()
				action()
			}, 110)
		}, 380)
	}
	const click = () => {
		if (!repeated) action()
		repeated = false
	}
	const menu = (e: Event) => e.preventDefault()
	node.addEventListener('pointerdown', down)
	node.addEventListener('click', click)
	node.addEventListener('contextmenu', menu)
	for (const e of ['pointerup', 'pointercancel', 'pointerleave', 'blur']) node.addEventListener(e, stop)
	document.addEventListener('visibilitychange', stop)
	window.addEventListener('blur', stop)
	return () => {
		stop()
		node.removeEventListener('pointerdown', down)
		node.removeEventListener('click', click)
		node.removeEventListener('contextmenu', menu)
		for (const e of ['pointerup', 'pointercancel', 'pointerleave', 'blur']) node.removeEventListener(e, stop)
		document.removeEventListener('visibilitychange', stop)
		window.removeEventListener('blur', stop)
	}
}

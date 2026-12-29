/** Fields that open the keyboard: then iOS moves the page on purpose, to keep the field in view. */
const TYPING = 'textarea, input:not([type=range]):not([type=radio]):not([type=checkbox])'

/**
 * The page itself never scrolls, only parts of it do. But an iPhone that is turned back upright can leave the
 * home screen app scrolled up by the height of the status bar, with no way for the finger to bring it back.
 */
export function stayAtTop() {
	const reset = () => {
		if (!document.activeElement?.matches(TYPING)) window.scrollTo(0, 0)
	}
	let later = 0
	window.addEventListener('resize', () => {
		reset()
		// iOS moves the page once more at the end of its animation.
		clearTimeout(later)
		later = window.setTimeout(reset, 400)
	})
}

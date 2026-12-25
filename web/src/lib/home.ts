// The icon on the home screen. No browser lets a page put it there by itself (Chrome would, but only with
// https), so all we can do is show the way. The icon keeps the address it was made at, that is why a phone
// moves from the IP to the name of the server first.

export type Phone = 'ios' | 'android'

export function phone(ua: string, touchPoints: number): Phone | null {
	// An iPad says that it is a Mac, only the touch screen gives it away.
	if (/iPhone|iPad|iPod/.test(ua) || (ua.includes('Macintosh') && touchPoints > 1)) return 'ios'
	return ua.includes('Android') ? 'android' : null
}

export const isIp = (host: string) => /^\d+(\.\d+){3}$/.test(host)

/** The address with the name of the server, if this page was opened with its IP. */
export function lasting(address: string | null, here: { hostname: string; port: string }): string | null {
	if (!address || !isIp(here.hostname)) return null
	// Another port is not the server but the one of `npm run dev`.
	return new URL(address).port === here.port ? address : null
}

/** What to show the way for: null on a computer, and when we were started from the home screen. */
export function wanted(): Phone | null {
	const started = (navigator as { standalone?: boolean }).standalone || matchMedia('(display-mode: standalone)').matches
	return started ? null : phone(navigator.userAgent, navigator.maxTouchPoints)
}

/** Not every phone and not every Wi-Fi knows names with .local. A picture may be loaded from another address. */
export function reachable(address: string): Promise<boolean> {
	return new Promise((done) => {
		const img = new Image()
		img.onload = () => done(true)
		img.onerror = () => done(false)
		setTimeout(() => done(false), 2000)
		img.src = `${address}/icon-64.png?${Date.now()}`
	})
}

/** The other address has other cookies: the person travels in the link. */
export const link = (address: string, person: number) => `${address}/#/home/${person}`
export function arrived(hash: string): number | null {
	const m = /^#\/home\/(\d+)$/.exec(hash)
	return m && Number(m[1])
}

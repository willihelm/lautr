// The pictures of the README, taken from the real app with the pretend desk. Run it again when the app looks different:
//
//   npm run screenshots                  all of them, into docs/images
//   npm run screenshots -- more-me eq    only these, see STORIES
//   npm run screenshots -- --show        with a visible browser, to see what goes wrong
//
// It builds the web app and the server, starts both on free ports with a database that is thrown away, and moves
// a finger over the screen. Every picture is an animated WebP with a transparent ground, so it looks right on
// the light and the dark GitHub. Servers and browsers that are running already are left alone.
import { spawn, spawnSync, type ChildProcess } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { createServer, type AddressInfo } from 'node:net'
import { homedir, tmpdir } from 'node:os'
import { delimiter, join } from 'node:path'
import { parseArgs } from 'node:util'
import { chromium, type Browser, type BrowserContext, type FrameLocator, type Locator, type Page } from 'playwright'
import sharp from 'sharp'

const { values: opt, positionals: only } = parseArgs({ options: { show: { type: 'boolean', default: false } }, allowPositionals: true })

const root = join(import.meta.dirname, '..')
const out = join(root, 'docs/images')
const PIN = '1234'
/** Time of one frame in ms. */
const FRAME = 70
/** Pixels of the picture for each one of the page. */
const SHARP = 1.6
const PHONE = { width: 372, height: 720, bezel: 11, radius: 46 }
const TABLET = { width: 1080, height: 690, bezel: 14, radius: 30 }
type Size = typeof PHONE

// ─── A mix that looks like one ──────────────────────────────────────────────

/** Level in dB and direction in degrees by channel name, for every in-ear we show. */
const MIX: Record<string, [level: number, angle: number]> = {
	Kick: [-9, 0], Snare: [-12, 12], HiHat: [-22, -38], Toms: [-17, 30], Ride: [-24, 52], Crash: [-25, -55],
	Bass: [-10, -20], 'E-Git': [-15, 75], 'A-Git': [-13, -80], 'A-Git 2': [-20, -105],
	Keys: [-12, 48], Pads: [-19, 125], Organ: [-23, -130], Tracks: [-16, 165],
	Mara: [-14, -35], Timo: [-13, 28], Ines: [-15, 62], Paul: [-16, -62], Nora: [-18, 95], Emil: [-18, -95],
	Pastor: [-20, 0], 'Host 1': [-22, 0], Video: [-24, 0], 'Choir 1': [-24, -150], 'Choir 2': [-24, 150], Ambience: [-26, 180],
	Click: [-11, 0], Cue: [-12, 0], MD: [-12, 0],
}

// ─── Server and web app ─────────────────────────────────────────────────────

const running: ChildProcess[] = []
const temp = mkdtempSync(join(tmpdir(), 'monmix-pictures-'))
const env = { ...process.env, PATH: `${join(homedir(), '.cargo/bin')}${delimiter}${process.env.PATH}` }

function run(command: string, args: string[], cwd: string) {
	const r = spawnSync(command, args, { cwd, env, stdio: ['ignore', 'ignore', 'inherit'] })
	if (r.status !== 0) throw new Error(`${command} ${args.join(' ')} failed`)
}
const freePort = () =>
	new Promise<number>((done) => {
		const s = createServer().listen(0, () => {
			const { port } = s.address() as AddressInfo
			s.close(() => done(port))
		})
	})
async function until(what: string, ok: () => Promise<unknown>) {
	for (let i = 0; i < 150; i++) {
		if (await ok().catch(() => false)) return
		await sleep(100)
	}
	throw new Error(`waited too long for ${what}`)
}
const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms))

/** The web app as it will be delivered, but built into a folder of its own: `web/dist` may be in use. */
async function serve(): Promise<string> {
	const web = join(root, 'web')
	const vite = join(web, 'node_modules/vite/bin/vite.js')
	const dist = join(temp, 'web')
	run(process.execPath, [vite, 'build', '--outDir', dist, '--emptyOutDir', '--logLevel', 'warn'], web)
	// Real files, not made up by the browser: from those Chrome does not let a page talk to this computer.
	for (const s of [PHONE, TABLET]) writeFileSync(join(dist, stageFile(s)), stage(s))
	run('cargo', ['build', '--quiet'], join(root, 'server'))
	const [api, page] = [await freePort(), await freePort()]
	const server = spawn(join(root, 'server/target/debug/lv1-mon-recall'), ['--demo', '--no-mdns', '--port', `${api}`, '--admin-pin', PIN, '--data-dir', temp], { stdio: 'ignore' })
	const preview = spawn(process.execPath, [vite, 'preview', '--outDir', dist, '--port', `${page}`, '--strictPort'], { cwd: web, env: { ...env, MONMIX: `http://localhost:${api}` }, stdio: 'ignore' })
	running.push(server, preview)
	const url = `http://localhost:${page}`
	await until('the server', async () => (await fetch(`${url}/api/session`)).ok)
	return url
}

// ─── The stage: a device with the app in it, and a finger ───────────────────

const stageFile = (s: Size) => `stage-${s.width}.html`
const stage = (s: Size) => `<!doctype html><meta charset="utf-8"><style>
	html, body { margin: 0; background: transparent; overflow: hidden }
	.device { position: absolute; inset: 6px; border-radius: ${s.radius}px; background: #0b0d10; box-shadow: inset 0 0 0 1.500px #6b7683, inset 0 0 0 4px #1c2127 }
	.screen { position: absolute; inset: ${s.bezel}px; border-radius: ${s.radius - s.bezel}px; overflow: hidden; background: #20262e }
	iframe { position: absolute; left: 0; bottom: 0; width: 100%; height: calc(100% - ${s === PHONE ? 26 : 8}px); border: 0 }
	.island { position: absolute; top: 9px; left: 50%; width: 84px; height: 17px; margin-left: -42px; border-radius: 9px; background: #0b0d10 }
	#finger { position: absolute; left: -22px; top: -22px; width: 44px; height: 44px; border-radius: 50%; box-sizing: border-box; background: #ffffff59; border: 2px solid #ffffffd9; box-shadow: 0 2px 10px #0009; opacity: 0; pointer-events: none }
	#finger.down { background: #ffffffa6; box-shadow: 0 0 0 7px #ffffff40, 0 2px 10px #0009 }
</style><div class="device"><div class="screen"><iframe src="/"></iframe>${s === PHONE ? '<div class="island"></div>' : ''}</div></div><div id="finger"></div>`

type Target = Locator | { x: number; y: number }

/** Moves the finger and takes a picture of every step. */
class Film {
	#frames: Buffer[] = []
	#delays: number[] = []
	#at = { x: 0, y: 0 }
	#down = false
	#seen = 0
	#next = 0
	readonly page: Page
	readonly app: FrameLocator
	readonly size: Size
	constructor(page: Page, size: Size) {
		this.page = page
		this.size = size
		this.app = page.frameLocator('iframe')
		this.#at = { x: size.width / 2 + 40, y: size.height + 10 }
	}

	async #frame(ms = FRAME) {
		await this.page.evaluate(([x, y, down, seen]) => {
			const f = document.getElementById('finger')!
			f.style.transform = `translate(${x}px, ${y}px) scale(${down ? 0.82 : 1})`
			f.style.opacity = `${seen}`
			f.classList.toggle('down', !!down)
		}, [this.#at.x, this.#at.y, Number(this.#down), this.#seen])
		// Not faster than it will be played: signals and transitions of the app run in real time.
		await sleep(Math.max(0, this.#next - Date.now()))
		this.#next = Date.now() + ms
		this.#frames.push(await this.page.screenshot({ omitBackground: true }))
		this.#delays.push(ms)
	}
	async #where(to: Target) {
		if (!('boundingBox' in to)) return to
		await to.waitFor()
		// Sheets slide in: wait until it stays where it is.
		let b = (await to.boundingBox())!
		for (let i = 0; i < 20; i++) {
			await this.#frame()
			const now = (await to.boundingBox())!
			if (Math.hypot(now.x - b.x, now.y - b.y) < 0.5) break
			b = now
		}
		return { x: b.x + b.width / 2, y: b.y + b.height / 2 }
	}
	async #go(to: { x: number; y: number }, ms: number) {
		const from = this.#at
		const n = Math.max(1, Math.round(ms / FRAME))
		for (let i = 1; i <= n; i++) {
			// Dragging starts at once: a finger that stays would mean "hear only this".
			const k = this.#down ? Math.sin((Math.PI * i) / n / 2) : (1 - Math.cos((Math.PI * i) / n)) / 2
			this.#at = { x: from.x + (to.x - from.x) * k, y: from.y + (to.y - from.y) * k }
			await this.page.mouse.move(this.#at.x, this.#at.y)
			await this.#frame()
		}
	}
	async wait(ms: number) {
		for (let t = 0; t < ms; t += FRAME) await this.#frame()
	}
	async reach(to: Target, ms = 450) {
		this.#seen = 1
		await this.#go(await this.#where(to), ms)
	}
	async press() {
		this.#down = true
		await this.page.mouse.down()
		await this.#frame()
	}
	async release() {
		this.#down = false
		await this.page.mouse.up()
		await this.#frame()
	}
	async tap(to: Target, after = 500) {
		await this.reach(to)
		await this.press()
		await this.release()
		await this.wait(after)
	}
	async hold(to: Target, ms: number) {
		await this.reach(to)
		await this.press()
		await this.wait(ms)
		await this.release()
	}
	/** From there, along these points relative to it. */
	async drag(from: Target, way: [dx: number, dy: number][], ms: number) {
		await this.reach(from)
		const s = this.#at
		await this.press()
		for (const [dx, dy] of way) await this.#go({ x: s.x + dx, y: s.y + dy }, ms / way.length)
		await this.wait(140)
		await this.release()
	}
	/** Around the head and closer to it (in pixels), like in the 360° view. */
	async orbit(from: Locator, head: Locator, degrees: number, closer: number, ms: number) {
		const [s, m] = [await this.#where(from), await this.#where(head)]
		const [r, a] = [Math.hypot(s.x - m.x, s.y - m.y), Math.atan2(s.y - m.y, s.x - m.x)]
		const n = Math.max(1, Math.round(Math.abs(degrees) / 10))
		const way = Array.from({ length: n }, (_, i): [number, number] => {
			const k = (i + 1) / n
			const [to, at] = [r - closer * k, a + (degrees * k * Math.PI) / 180]
			return [m.x + to * Math.cos(at) - s.x, m.y + to * Math.sin(at) - s.y]
		})
		await this.drag(from, way, ms)
	}
	/** The finger goes away. */
	async rest(ms: number) {
		for (this.#seen = 0.5; this.#seen > 0; this.#seen -= 0.5) await this.#frame()
		this.#seen = 0
		await this.wait(ms)
	}
	/** A single picture as it is now. */
	still = () => this.page.screenshot({ omitBackground: true })

	async save(name: string) {
		const film = sharp(this.#frames, { join: { animated: true } })
		await film.webp({ quality: 78, effort: 5, loop: 0, delay: this.#delays }).toFile(join(out, `${name}.webp`))
	}
}

// ─── People ─────────────────────────────────────────────────────────────────

/** What the page hears about the desk when it asks. */
interface Desk {
	auxes: { key: string; name: string; kind: string }[]
	tracks: Record<string, { name: string }>
}

class Band {
	readonly browser: Browser
	readonly url: string
	constructor(browser: Browser, url: string) {
		this.browser = browser
		this.url = url
	}

	/** A device of its own, with this person, who knows the app already. */
	async #device(size: Size, person: string | null, prefs: object = {}): Promise<BrowserContext> {
		const context = await this.browser.newContext({
			viewport: { width: size.width + 2 * (size.bezel + 6), height: size.height + 2 * (size.bezel + 6) },
			deviceScaleFactor: SHARP,
			locale: 'en-GB',
		})
		context.setDefaultTimeout(10_000)
		// "Demo without a real desk": here everybody knows.
		await context.addInitScript(() => addEventListener('DOMContentLoaded', () => document.head.append(Object.assign(document.createElement('style'), { textContent: 'p.demo { display: none }' }))))
		await this.#call(context, 'get', 'session')
		if (person) {
			await this.#call(context, 'post', 'person', { name: person })
			await this.#call(context, 'put', 'prefs', { intro: true, plus: true, home: true, ...prefs })
		}
		return context
	}
	async #call(context: BrowserContext, method: 'get' | 'post' | 'put', path: string, data?: object) {
		const r = await context.request[method](`${this.url}/api/${path}`, { data })
		if (!r.ok()) throw new Error(`${path}: ${r.status()} ${await r.text()}`)
		return r.json()
	}
	async #film(context: BrowserContext, size: Size) {
		const page = await context.newPage()
		await page.goto(`${this.url}/${stageFile(size)}`)
		return new Film(page, size)
	}

	/** Says something to the server like the app does, and returns what it knows about the desk. */
	#talk(page: Page, aux: string, mix: typeof MIX | null): Promise<Desk> {
		return page.evaluate(
			([aux, mix]) =>
				new Promise<Desk>((done, fail) => {
					const ws = new WebSocket(`ws://${location.host}/api/ws`)
					let desk: Desk | null = null
					let set: { t: string; c: object; e: number } | null = null
					setTimeout(() => fail(new Error(`no answer about ${aux}`)), 8000)
					ws.onclose = (e) => fail(new Error('closed ' + e.code))
					ws.onmessage = (m) => {
						const v = JSON.parse(m.data)
						const key = desk?.auxes.find((a) => a.name === aux)?.key
						if (v.t === 'world' && !desk && v.desk.connected && v.auxes.length) {
							desk = v as Desk
							ws.send(JSON.stringify({ t: 'bind', aux: desk.auxes.find((a) => a.name === aux)!.key }))
						} else if (v.t === 'mix' && desk && v.aux === key) {
							const c: Record<string, object> = {}
							for (const [k, [level, , pan]] of Object.entries(v.sends as Record<string, [number, boolean, number]>)) {
								const to = mix?.[desk.tracks[k]?.name]
								if (to && level > -140) c[k] = { level: to[0], pan: desk.auxes.find((a) => a.key === key)!.kind === 'nx' ? to[1] : pan }
							}
							set = { t: 'set', c, e: v.e }
						} else if (v.t === 'tick' && set) {
							// With the clock of the server: it does not carry out what may be old.
							if (Object.keys(set.c).length) ws.send(JSON.stringify({ ...set, s: v.s }))
							set = null
							setTimeout(() => (ws.close(), done(desk!)), 500)
						}
					}
				}),
			[aux, mix] as const,
		)
	}

	/** The engineer has set up who sings where. */
	async prepare() {
		const context = await this.#device(TABLET, null)
		await this.#call(context, 'post', 'admin/login', { pin: PIN })
		let slots: unknown[] = []
		await until('the suggested positions', async () => (slots = (await this.#call(context, 'get', 'admin')).suggested_slots).length)
		await this.#call(context, 'put', 'admin/config', { slots, hidden_auxes: ['2.0', '2.1', '2.2', '2.3', '25.10'] })
		await context.close()
	}

	/** Somebody with a phone in front of their open mix. */
	async musician(person: string, aux: string, prefs: object = {}): Promise<Film> {
		const context = await this.#device(PHONE, person, prefs)
		const film = await this.#film(context, PHONE)
		await this.#talk(film.page, aux, MIX)
		await film.app.getByRole('button', { name: aux }).click()
		const keep = film.app.getByRole('button', { name: /^Keep the current mix/ })
		await keep.waitFor({ timeout: 1500 }).then(() => keep.click(), () => {})
		await film.app.locator('.strip').first().waitFor()
		await sleep(400)
		return film
	}
	async store(film: Film, aux: string, name: string, note: string) {
		const { auxes } = await this.#talk(film.page, aux, null)
		await this.#call(film.page.context(), 'post', 'presets', { aux: auxes.find((a) => a.name === aux)!.key, name, note })
	}
	/** Somebody who has just opened the app. `saved`: with a mix from last week, made on this aux. */
	async arrives(person: string, today: string, saved?: { aux: string; name: string; note: string }): Promise<Film> {
		if (saved) {
			const before = await this.musician(person, saved.aux)
			await this.#talk(before.page, saved.aux, { ...MIX, 'Voc 2 ME': [-2, 0], Keys: [-7, 48], Bass: [-18, -20], Click: [-7, 0] })
			await this.store(before, saved.aux, saved.name, saved.note)
			await before.page.context().close()
		}
		const context = await this.#device(PHONE, person)
		const film = await this.#film(context, PHONE)
		await film.app.getByRole('button', { name: today }).waitFor()
		return film
	}
	async engineer(): Promise<Film> {
		const context = await this.#device(TABLET, null)
		await this.#call(context, 'post', 'admin/login', { pin: PIN })
		const film = await this.#film(context, TABLET)
		await film.app.locator('.tile').first().waitFor()
		return film
	}
}

const strip = (f: Film, name: string) => f.app.locator('.strip').filter({ has: f.app.locator('.name', { hasText: name }) }).first()
const button = (f: Film, name: string | RegExp) => f.app.getByRole('button', { name, exact: typeof name === 'string' }).first()
const tab = (f: Film, name: string) => f.app.locator('nav').getByRole('button', { name })
/** A dot of the 360° view. */
const dot = (f: Film, name: string) => f.app.locator('.space svg [role=button], .space svg [role=slider]').filter({ hasText: name }).first()

// ─── What the pictures show ─────────────────────────────────────────────────

const STORIES: Record<string, (band: Band) => Promise<void>> = {
	/** Pull yourself up to 0 dB, from there on + turns everything else down. */
	async 'more-me'(band) {
		const f = await band.musician('Mara', 'Mara IE')
		await f.wait(700)
		await f.drag(strip(f, 'Me').locator('.travel'), [[0, -130]], 1100)
		await f.wait(400)
		for (let i = 0; i < 4; i++) await f.tap(strip(f, 'Me').locator('.plus'), 260)
		await f.rest(1500)
		await f.save('more-me')
	},
	/** Open a group, change one channel in it, go back, and hear one thing alone. */
	async groups(band) {
		const f = await band.musician('Jonas', 'Git IE', { mine: { key: '0.7', name: 'E-Git' } })
		await f.wait(500)
		await f.tap(strip(f, 'Drums').locator('.name'), 600)
		await f.drag(strip(f, 'Snare').locator('.travel'), [[0, 70]], 700)
		await f.drag(strip(f, 'Kick').locator('.travel'), [[0, -60]], 700)
		await f.wait(300)
		await f.tap(f.app.locator('.below button').first(), 500)
		await f.hold(strip(f, 'Bass').locator('.name'), 2000)
		await f.rest(900)
		await f.save('groups')
	},
	/** Closer is louder, around is from somewhere else. */
	async around(band) {
		const f = await band.musician('Ines', 'Ines IE')
		await tab(f, '360°').click()
		await dot(f, 'Bass').waitFor()
		await sleep(300)
		await f.wait(700)
		const head = f.app.locator('.space > svg')
		await f.orbit(dot(f, 'Keys'), head, -65, 0, 1700)
		await f.wait(400)
		await f.orbit(dot(f, 'Guitars'), head, 0, 34, 900)
		await f.wait(400)
		await f.orbit(dot(f, 'Tracks'), head, 40, -14, 1100)
		await f.rest(1200)
		await f.save('around')
	},
	/** Another week, another in-ear: the mix comes along. */
	async recall(band) {
		const f = await band.arrives('Emil', 'Paul IE', { aux: 'Emil IE', name: 'Sunday', note: 'Loud keys, little bass' })
		await f.wait(900)
		await f.tap(button(f, 'Paul IE'), 1300)
		await f.tap(button(f, /^Load “Sunday”/), 700)
		await f.wait(900)
		await f.tap(button(f, 'Load now'), 300)
		await f.rest(2200)
		await f.save('recall')
	},
	/** From silence, one after the other. */
	async build(band) {
		const f = await band.arrives('Timo', 'Timo IE')
		await button(f, 'Timo IE').click()
		await button(f, /^Build it step by step/).waitFor()
		await sleep(500)
		await f.wait(900)
		await f.tap(button(f, /^Build it step by step/), 700)
		await f.tap(button(f, 'Start'), 700)
		for (const closer of [14, 24, 12, 18]) {
			await f.orbit(f.app.locator('.builder .dot.selected'), f.app.locator('.builder .space svg'), 0, closer, 350)
			await f.tap(button(f, 'Next'), 450)
		}
		await f.rest(900)
		await f.save('build')
	},
	async eq(band) {
		const f = await band.musician('Nora', 'Nora IE')
		await tab(f, 'Overall').click()
		const marks = f.app.locator('.graph .dot')
		await marks.first().waitFor()
		await f.wait(600)
		await f.drag(marks.nth(0), [[14, -38]], 900)
		await f.drag(marks.nth(1), [[10, 34]], 900)
		await f.drag(marks.nth(2), [[12, -26]], 900)
		await f.rest(1000)
		await f.save('eq')
	},
	/** The head of the README: three phones side by side, a single picture. */
	async hero(band) {
		const f = await band.musician('Lea', 'Keys IE', { mine: { group: 'c6', name: 'Keys' } })
		await band.store(f, 'Keys IE', 'Sunday', 'The usual')
		await band.store(f, 'Keys IE', 'Acoustic set', 'Without drums and tracks')
		const mix = await f.still()
		await tab(f, '360°').click()
		await sleep(600)
		const around = await f.still()
		await tab(f, 'My mixes').click()
		await f.app.getByText('Acoustic set').waitFor()
		await sleep(300)
		const mixes = await f.still()
		const { width: w, height: h } = await sharp(mix).metadata()
		const small = (b: Buffer) => sharp(b).resize({ height: Math.round(h * 0.88) }).toBuffer()
		const [left, right] = [await small(around), await small(mixes)]
		const side = Math.round(w * 0.88)
		const gap = Math.round(w * 0.05)
		const top = Math.round(h * 0.06)
		await sharp({ create: { width: w + 2 * (side + gap), height: h, channels: 4, background: '#0000' } })
			.composite([{ input: left, left: 0, top }, { input: mix, left: side + gap, top: 0 }, { input: right, left: side + 2 * gap + w, top }])
			.webp({ quality: 86 })
			.toFile(join(out, 'hero.webp'))
	},
	/** Everybody at a glance, one tap into a mix and back. */
	async engineer(band) {
		await Promise.all(['Mara', 'Timo', 'Ines', 'Paul', 'Nora', 'Emil'].map((n) => [n, `${n} IE`]).concat([['Lea', 'Keys IE'], ['Ben', 'Drum IE'], ['Samuel', 'Bass IE'], ['Jonas', 'Git IE']]).map(([who, aux]) => band.musician(who, aux)))
		const f = await band.engineer()
		await sleep(500)
		await f.wait(1000)
		await f.tap(f.app.locator('.tile', { hasText: 'Keys IE' }), 700)
		await f.drag(strip(f, 'Bass').locator('.travel'), [[0, -70]], 900)
		await f.wait(500)
		await f.tap(f.app.locator('button.back:visible').first(), 500)
		await f.rest(900)
		await f.save('engineer')
	},
}
// ─── ────────────────────────────────────────────────────────────────────────

async function main() {
	const names = only.length ? only : Object.keys(STORIES)
	const unknown = names.filter((n) => !STORIES[n])
	if (unknown.length) throw new Error(`no picture called ${unknown.join(', ')}. There are: ${Object.keys(STORIES).join(', ')}`)
	mkdirSync(out, { recursive: true })
	console.log('building …')
	const url = await serve()
	const start = { headless: !opt.show }
	// Playwright's own browser if it is installed, otherwise the Chrome of this computer.
	const browser = await chromium.launch(start).catch(() => chromium.launch({ ...start, channel: 'chrome' }))
	try {
		const band = new Band(browser, url)
		await band.prepare()
		// A few at a time: each one has in-ears of its own, but with too many the pictures would come too slowly.
		const queue = names.filter((n) => n !== 'engineer')
		const film = async () => {
			for (let n = queue.shift(); n; n = queue.shift()) {
				await STORIES[n](band).catch((e) => {
					console.error(`${n}: ${e}`)
					process.exitCode = 1
				})
				console.log(`${n} done`)
			}
		}
		await Promise.all([film(), film(), film()])
		if (names.includes('engineer')) {
			// On its own, so that nobody from another picture is seen there.
			await Promise.all(browser.contexts().map((c) => c.close()))
			queue.push('engineer')
			await film()
		}
	} finally {
		await browser.close()
	}
}

const end = () => {
	running.forEach((p) => p.kill())
	rmSync(temp, { recursive: true, force: true })
}
process.on('SIGINT', () => (end(), process.exit(1)))
try {
	await main()
} catch (e) {
	console.error(e)
	process.exitCode = 1
} finally {
	end()
}

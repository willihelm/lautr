// What tools/screenshots.ts and tools/video.ts have in common: the real app with the pretend desk, and a band that uses it.
// Everything runs on free ports with databases that are thrown away. Servers and browsers that are running already are left alone.
import { spawn, spawnSync, type ChildProcess } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { readFile } from 'node:fs/promises'
import { createServer, request, type Server } from 'node:http'
import { connect, type AddressInfo } from 'node:net'
import { homedir, tmpdir } from 'node:os'
import { delimiter, extname, join } from 'node:path'
import type { Browser, BrowserContext, BrowserContextOptions, FrameLocator, Page } from 'playwright'

export const root = join(import.meta.dirname, '..')
const PIN = '1234'

// ─── A mix that looks like one ──────────────────────────────────────────────

/** Level in dB and direction in degrees by channel name, for every in-ear we show. */
export const MIX: Record<string, [level: number, angle: number]> = {
	Kick: [-9, 0], Snare: [-12, 12], HiHat: [-22, -38], Toms: [-17, 30], Ride: [-24, 52], Crash: [-25, -55],
	Bass: [-10, -20], 'E-Git': [-15, 75], 'A-Git': [-13, -80], 'A-Git 2': [-20, -105],
	Keys: [-12, 48], Pads: [-19, 125], Organ: [-23, -130], Tracks: [-16, 165],
	Mara: [-14, -35], Timo: [-13, 28], Ines: [-15, 62], Paul: [-16, -62], Nora: [-18, 95], Emil: [-18, -95],
	Pastor: [-20, 0], 'Host 1': [-22, 0], Video: [-24, 0], 'Choir 1': [-24, -150], 'Choir 2': [-24, 150], Ambience: [-26, 180],
	Click: [-11, 0], Cue: [-12, 0], MD: [-12, 0],
}

// ─── Server and web app ─────────────────────────────────────────────────────

const running: (ChildProcess | Server)[] = []
export const temp = mkdtempSync(join(tmpdir(), 'lautr-pictures-'))
const dist = join(temp, 'web')
const env = { ...process.env, PATH: `${join(homedir(), '.cargo/bin')}${delimiter}${process.env.PATH}` }

export const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms))
function run(command: string, args: string[], cwd: string) {
	const r = spawnSync(command, args, { cwd, env, stdio: ['ignore', 'ignore', 'inherit'] })
	if (r.status !== 0) throw new Error(`${command} ${args.join(' ')} failed`)
}
async function until(what: string, ok: () => Promise<unknown>) {
	for (let i = 0; i < 150; i++) {
		if (await ok().catch(() => false)) return
		await sleep(100)
	}
	throw new Error(`waited too long for ${what}`)
}
const listen = (s: Server) => new Promise<number>((done) => s.listen(0, '127.0.0.1', () => done((s.address() as AddressInfo).port)))

/** The web app as it will be delivered, but built into a folder of its own: `web/dist` may be in use. `pages` lie beside it. */
export function build(pages: Record<string, string>) {
	const web = join(root, 'web')
	run(process.execPath, [join(web, 'node_modules/vite/bin/vite.js'), 'build', '--outDir', dist, '--emptyOutDir', '--logLevel', 'warn'], web)
	// Real files, not made up by the browser: from those Chrome does not let a page talk to this computer.
	for (const [name, html] of Object.entries(pages)) writeFileSync(join(dist, name), html)
	run('cargo', ['build', '--quiet'], join(root, 'server'))
}

const TYPES: Record<string, string> = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.png': 'image/png', '.woff': 'font/woff', '.woff2': 'font/woff2' }

/** A pretend desk of its own, and the address of the app on it. */
export async function demo(): Promise<string> {
	const free = createServer()
	const api = await listen(free)
	await new Promise((done) => free.close(done))
	const data = mkdtempSync(join(temp, 'data-'))
	running.push(spawn(join(root, 'server/target/debug/lautr'), ['--demo', '--no-mdns', '--port', `${api}`, '--admin-pin', PIN, '--data-dir', data], { stdio: 'ignore' }))
	// Not the preview of Vite: that one runs only once per project.
	const page = createServer(async (q, a) => {
		if (q.url!.startsWith('/api')) {
			const on = request({ host: '127.0.0.1', port: api, path: q.url, method: q.method, headers: q.headers }, (r) => (a.writeHead(r.statusCode!, r.headers), r.pipe(a)))
			q.pipe(on.on('error', () => a.writeHead(502).end()))
			return
		}
		const path = new URL(q.url!, 'http://x').pathname
		const file = join(dist, path === '/' ? 'index.html' : path)
		await readFile(file).then((b) => a.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream' }).end(b), () => a.writeHead(404).end())
	})
	page.on('upgrade', (q, socket, head) => {
		const on = connect(api, '127.0.0.1', () => {
			const lines = q.rawHeaders.flatMap((h, i) => (i % 2 ? [] : [`${h}: ${q.rawHeaders[i + 1]}`]))
			on.write(`${q.method} ${q.url} HTTP/1.1\r\n${lines.join('\r\n')}\r\n\r\n`)
			on.write(head)
			on.pipe(socket).pipe(on)
		})
		on.on('error', () => socket.destroy())
		socket.on('error', () => on.destroy())
	})
	running.push(page)
	const url = `http://127.0.0.1:${await listen(page)}`
	await until('the server', async () => (await fetch(`${url}/api/session`)).ok)
	return url
}

/** Runs it and cleans up, also after Ctrl + C. */
export async function during(main: () => Promise<void>) {
	const end = () => {
		for (const p of running) 'kill' in p ? p.kill() : (p.close(), p.closeAllConnections())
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
}

// ─── People ─────────────────────────────────────────────────────────────────

/** What the page hears about the desk when it asks. */
interface Desk {
	auxes: { key: string; name: string; kind: string }[]
	tracks: Record<string, { name: string }>
}

/** A page with the app in a frame. */
export interface View {
	page: Page
	app: FrameLocator
}
export interface Look<S, F extends View> {
	phone: S
	tablet: S
	context: (size: S) => BrowserContextOptions
	/** Opens the device on this page. */
	open: (page: Page, url: string, size: S) => Promise<F>
}

export class Band<S, F extends View> {
	readonly browser: Browser
	readonly url: string
	readonly look: Look<S, F>
	constructor(browser: Browser, url: string, look: Look<S, F>) {
		this.browser = browser
		this.url = url
		this.look = look
	}

	/** A device of its own, with this person, who knows the app already. */
	async device(size: S, person: string | null, prefs: object = {}, more: BrowserContextOptions = {}): Promise<BrowserContext> {
		const context = await this.browser.newContext({ locale: 'en-GB', ...this.look.context(size), ...more })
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
	async film(context: BrowserContext, size: S): Promise<F> {
		return this.look.open(await context.newPage(), this.url, size)
	}

	/** Says something to the server like the app does, and returns what it knows about the desk. */
	talk(page: Page, aux: string, mix: typeof MIX | null): Promise<Desk> {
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
		const context = await this.device(this.look.tablet, null)
		await this.#call(context, 'post', 'admin/login', { pin: PIN })
		let slots: unknown[] = []
		await until('the suggested positions', async () => (slots = (await this.#call(context, 'get', 'admin')).suggested_slots).length)
		await this.#call(context, 'put', 'admin/config', { slots, hidden_auxes: ['2.0', '2.1', '2.2', '2.3', '25.10'] })
		await context.close()
	}

	/** Somebody with a phone in front of their open mix. */
	async musician(person: string, aux: string, prefs: object = {}, size: S = this.look.phone, more: BrowserContextOptions = {}): Promise<F> {
		const film = await this.film(await this.device(size, person, prefs, more), size)
		await this.talk(film.page, aux, MIX)
		await film.app.getByRole('button', { name: aux }).click()
		const keep = film.app.getByRole('button', { name: /^Keep the current mix/ })
		await keep.waitFor({ timeout: 1500 }).then(() => keep.click(), () => {})
		await film.app.locator('.strip').first().waitFor()
		await sleep(400)
		return film
	}
	async store(film: View, aux: string, name: string, note: string) {
		const { auxes } = await this.talk(film.page, aux, null)
		await this.#call(film.page.context(), 'post', 'presets', { aux: auxes.find((a) => a.name === aux)!.key, name, note })
	}
	/** Somebody who has just opened the app. `saved`: with a mix from last week, made on this aux. */
	async arrives(person: string, today: string, saved?: { aux: string; name: string; note: string }): Promise<F> {
		if (saved) {
			const before = await this.musician(person, saved.aux)
			await this.talk(before.page, saved.aux, { ...MIX, 'Voc 2 ME': [-2, 0], Keys: [-7, 48], Bass: [-18, -20], Click: [-7, 0] })
			await this.store(before, saved.aux, saved.name, saved.note)
			await before.page.context().close()
		}
		const film = await this.film(await this.device(this.look.phone, person), this.look.phone)
		await film.app.getByRole('button', { name: today }).waitFor()
		return film
	}
	/** Everybody is there, and the engineer looks at the tiles. */
	async engineer(): Promise<F> {
		const singers = ['Mara', 'Timo', 'Ines', 'Paul', 'Nora', 'Emil'].map((n) => [n, `${n} IE`])
		await Promise.all([...singers, ['Lea', 'Keys IE'], ['Ben', 'Drum IE'], ['Samuel', 'Bass IE'], ['Jonas', 'Git IE']].map(([who, aux]) => this.musician(who, aux)))
		const context = await this.device(this.look.tablet, null)
		await this.#call(context, 'post', 'admin/login', { pin: PIN })
		const film = await this.film(context, this.look.tablet)
		await film.app.locator('.tile').first().waitFor()
		await sleep(500)
		return film
	}
}

export const strip = (f: View, name: string) => f.app.locator('.strip').filter({ has: f.app.locator('.name', { hasText: name }) }).first()
export const button = (f: View, name: string | RegExp) => f.app.getByRole('button', { name, exact: typeof name === 'string' }).first()
export const tab = (f: View, name: string) => f.app.locator('nav').getByRole('button', { name })
/** A dot of the 360° view. */
export const dot = (f: View, name: string) => f.app.locator('.space svg [role=button], .space svg [role=slider]').filter({ hasText: name }).first()

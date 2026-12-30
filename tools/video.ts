// A film of all functions with text and music, taken from the real app with the pretend desk:
//
//   npm run video                     everything, into dist/lautr-video.mp4, about three minutes
//   npm run video -- save recall      films only these scenes again and joins them with the others from last time, see SCENES
//
// The scenes stay in dist/video. The film stays below 10 MB: GitHub does not take more on a free plan.
import { spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { join } from 'node:path'
import { chromium, type CDPSession, type FrameLocator, type Locator, type Page } from 'playwright'
import { Band, MIX, build, button, demo, dot, during, root, sleep, strip, tab, temp } from './band.ts'

const only = process.argv.slice(2)
const dir = join(root, 'dist/video')
const out = join(root, 'dist/lautr-video.mp4')
const MOST = 9_500_000
/** So many scenes at the same time. With more the pictures come too slowly. */
const ABREAST = 3
const MUSIC = [
	// CC0 from FreePD.com, which is closed. `until`: from there on it is silent.
	{ name: 'Happy Whistling Ukulele', until: 121, sha: 'ed4059c8fba8673d657e85175ff54eaa32cef9e43f688f164bef585e6e65cf15' },
	{ name: 'Ukulele Song', until: 133, sha: 'ad54684b7dffd48dcc09c12a0093d375ea1edcaa418bad714d4f54b16a95c81d' },
]

/** `zoom`: pixels of the film for each one of the app. `text`: width of the words beside it. */
const PHONE = { file: 'video-phone.html', w: 372, h: 720, bezel: 11, radius: 46, bar: 26, zoom: 1.36, x: 1130, y: 50, text: 820, small: false }
const WIDE = { ...PHONE, file: 'video-wide.html', w: 740, h: 350, bar: 0, zoom: 1.5, x: 740, y: 277, text: 540 }
const TABLET = { ...PHONE, file: 'video-tablet.html', w: 1080, h: 690, bezel: 14, radius: 30, bar: 8, zoom: 1.22, x: 540, y: 119, text: 400, small: true }
type Size = typeof PHONE

// ─── The stage: words on the left, a device with the app on the right ───────

const css = `
	html, body { margin: 0; width: 1920px; height: 1080px; overflow: hidden; color: #eef1f4; font-family: -apple-system, system-ui, sans-serif; -webkit-font-smoothing: antialiased;
		background: radial-gradient(1300px 900px at 72% 42%, #333d49, #1a1f26 70%, #15191f) }
	#all { position: absolute; inset: 0; opacity: 0; transition: opacity .4s }
	#all.on { opacity: 1 }
	h1 { font-size: 76px; line-height: 1.06; letter-spacing: -.02em; margin: 0 0 30px; text-wrap: balance }`
const stage = (s: Size) => `<!doctype html><meta charset="utf-8"><style>${css}
	#words { position: absolute; left: ${s.small ? 70 : 100}px; width: ${s.text}px; height: 1080px; display: flex; flex-direction: column; justify-content: center }
	#say { font-size: 38px; line-height: 1.36; color: #c6ced8; min-height: 260px; transition: opacity .22s, transform .22s; text-wrap: pretty }
	#say.off { opacity: 0; transform: translateY(8px) }
	#say b { color: #fff; font-weight: 650 }
	${s.small ? 'h1 { font-size: 56px } #say { font-size: 32px }' : ''}
	.device { position: absolute; left: ${s.x}px; top: ${s.y}px; width: ${s.w + 2 * s.bezel}px; height: ${s.h + 2 * s.bezel}px; transform: scale(${s.zoom}); transform-origin: 0 0; border-radius: ${s.radius}px; background: #0b0d10; box-shadow: inset 0 0 0 1.5px #6b7683, inset 0 0 0 4px #1c2127, 0 24px 60px #0008 }
	.screen { position: absolute; inset: ${s.bezel}px; border-radius: ${s.radius - s.bezel}px; overflow: hidden; background: #20262e }
	iframe { position: absolute; left: 0; bottom: 0; width: 100%; height: calc(100% - ${s.bar}px); border: 0 }
	.island { position: absolute; top: 9px; left: 50%; width: 84px; height: 17px; margin-left: -42px; border-radius: 9px; background: #0b0d10 }
	#finger { position: absolute; left: -30px; top: -30px; width: 60px; height: 60px; border-radius: 50%; box-sizing: border-box; background: #ffffff59; border: 3px solid #fff; box-shadow: 0 0 0 2px #0007, 0 2px 12px #000a; opacity: 0; transition: opacity .2s; pointer-events: none }
	#finger.down { background: #ffffffa6; box-shadow: 0 0 0 2px #0007, 0 0 0 11px #9fb4c966, 0 2px 12px #000a }
</style><div id="all"><div id="words"><h1></h1><div id="say" class="off"></div></div><div class="device"><div class="screen"><iframe src="/"></iframe>${s === PHONE ? '<div class="island"></div>' : ''}</div></div></div><div id="finger"></div>`
const card = (title: string, text: string, small = '') => `<!doctype html><meta charset="utf-8"><style>${css}
	#all { display: flex; flex-direction: column; align-items: center; justify-content: center; text-align: center }
	img { width: 200px; height: 200px; border-radius: 46px; margin-bottom: 44px; box-shadow: 0 20px 50px #0007 }
	h1 { font-size: 120px; margin-bottom: 18px }
	p { font-size: 48px; color: #c6ced8; margin: 0 }
	small { position: absolute; bottom: 60px; font-size: 24px; color: #a9b3bf }
</style><div id="all"><img src="/icon-512.png"><h1>${title}</h1><p>${text}</p><small>${small}</small></div><div id="finger"></div>`

async function ffmpeg(args: string[]): Promise<string> {
	const bin: string = createRequire(import.meta.url)('ffmpeg-static')
	if (!existsSync(bin)) throw new Error('ffmpeg is missing. npm did not run the install script: node node_modules/ffmpeg-static/install.js')
	// Not spawnSync: other scenes are being filmed at the same time.
	const p = spawn(bin, ['-hide_banner', '-nostdin', '-y', ...args], { stdio: ['ignore', 'ignore', 'pipe'] })
	let said = ''
	p.stderr.on('data', (d) => (said += d))
	const code = await new Promise((done, fail) => p.on('close', done).on('error', fail))
	if (code !== 0) throw new Error(`ffmpeg: ${said.slice(-900)}`)
	return said
}

type Target = Locator | { x: number; y: number }

/** Moves the finger while the browser takes the pictures. */
class Film {
	#at: { x: number; y: number }
	#down = false
	#cdp: CDPSession | null = null
	#frames: { t: number; file: string }[] = []
	readonly #dir = mkdtempSync(join(temp, 'frames-'))
	readonly page: Page
	readonly app: FrameLocator
	readonly size: Size
	constructor(page: Page, size: Size) {
		this.page = page
		this.size = size
		this.app = page.frameLocator('iframe')
		this.#at = { x: size.x + (size.w / 2) * size.zoom, y: 900 }
	}

	async start(title = '') {
		if (title) await this.page.evaluate((t) => void (document.querySelector('h1')!.textContent = t), title)
		const cdp = (this.#cdp = await this.page.context().newCDPSession(this.page))
		cdp.on('Page.screencastFrame', (e) => {
			const file = join(this.#dir, `${this.#frames.length}.jpg`)
			writeFileSync(file, Buffer.from(e.data, 'base64'))
			this.#frames.push({ t: e.metadata.timestamp!, file })
			cdp.send('Page.screencastFrameAck', { sessionId: e.sessionId }).catch(() => {})
		})
		await cdp.send('Page.startScreencast', { format: 'jpeg', quality: 95, everyNthFrame: 1 })
		await sleep(150)
		await this.page.evaluate(() => document.getElementById('all')!.classList.add('on'))
		await sleep(450)
	}
	/** Fades out and writes the scene. */
	async save(file: string) {
		await this.#finger(0)
		await this.page.evaluate(() => document.getElementById('all')!.classList.remove('on'))
		await sleep(480)
		const end = Date.now() / 1000
		await this.#cdp!.send('Page.stopScreencast')
		const frames = this.#frames
		if (!frames.length) throw new Error('no pictures')
		// The browser only sends a picture when something has changed.
		const list = frames.map((f, i) => `file '${f.file}'\nduration ${Math.max(0.001, (frames[i + 1]?.t ?? Math.max(end, f.t + 0.05)) - f.t).toFixed(4)}`)
		writeFileSync(join(this.#dir, 'list.txt'), [...list, `file '${frames.at(-1)!.file}'`].join('\n'))
		await ffmpeg(['-f', 'concat', '-safe', '0', '-i', join(this.#dir, 'list.txt'), '-vf', 'fps=30,scale=1920:1080:in_range=pc:out_range=tv:out_color_matrix=bt709,format=yuv420p', '-c:v', 'libx264', '-preset', 'veryfast', '-crf', '12', file])
		rmSync(this.#dir, { recursive: true, force: true })
	}

	/** Other words beside the device, and time to begin reading them. */
	async say(html: string, pause = 900) {
		await this.page.evaluate(async (h) => {
			const s = document.getElementById('say')!
			if (!s.classList.contains('off')) {
				s.classList.add('off')
				await new Promise((done) => setTimeout(done, 230))
			}
			s.innerHTML = h
			s.classList.remove('off')
		}, html)
		await sleep(pause)
	}
	async #finger(seen = 1) {
		await this.page.evaluate(([x, y, down, seen]) => {
			const f = document.getElementById('finger')!
			f.style.transform = `translate(${x}px, ${y}px) scale(${down ? 0.82 : 1})`
			f.style.opacity = `${seen}`
			f.classList.toggle('down', !!down)
		}, [this.#at.x, this.#at.y, Number(this.#down), seen])
	}
	async #where(to: Target) {
		if (!('boundingBox' in to)) return to
		await to.waitFor()
		// Sheets slide in: wait until it stays where it is.
		let b = (await to.boundingBox())!
		for (let i = 0; i < 30; i++) {
			await sleep(60)
			const now = (await to.boundingBox())!
			const still = Math.hypot(now.x - b.x, now.y - b.y) < 0.5
			b = now
			if (still) break
		}
		return { x: b.x + b.width / 2, y: b.y + b.height / 2 }
	}
	/** In real time: `way` says where the finger is, from 0 to 1. */
	async #move(ms: number, way: (k: number) => { x: number; y: number }) {
		const start = Date.now()
		for (let u = 0; u < 1; ) {
			u = Math.min(1, (Date.now() - start) / ms)
			// Dragging starts at once: a finger that stays would mean "hear only this".
			this.#at = way(this.#down ? Math.sin((Math.PI * u) / 2) : (1 - Math.cos(Math.PI * u)) / 2)
			await Promise.all([this.page.mouse.move(this.#at.x, this.#at.y), this.#finger()])
			await sleep(10)
		}
	}
	#line(to: { x: number; y: number }, ms: number) {
		const from = this.#at
		return this.#move(ms, (k) => ({ x: from.x + (to.x - from.x) * k, y: from.y + (to.y - from.y) * k }))
	}
	async #press() {
		this.#down = true
		await this.page.mouse.down()
		await this.#finger()
	}
	async #release() {
		await sleep(70)
		this.#down = false
		await this.page.mouse.up()
		await this.#finger()
	}
	async reach(to: Target, ms = 480) {
		await this.#line(await this.#where(to), ms)
	}
	async tap(to: Target, after = 500) {
		await this.hold(to, 0)
		await sleep(after)
	}
	async hold(to: Target, ms: number) {
		await this.reach(to)
		await this.#press()
		await sleep(ms)
		await this.#release()
	}
	/** From there, along these points relative to it. */
	async drag(from: Target, way: [dx: number, dy: number][], ms: number) {
		await this.reach(from)
		const s = this.#at
		const z = this.size.zoom
		await this.#press()
		for (const [dx, dy] of way) await this.#line({ x: s.x + dx * z, y: s.y + dy * z }, ms / way.length)
		await sleep(140)
		await this.#release()
	}
	/** Around the head and closer to it, like in the 360° view. */
	async orbit(from: Locator, head: Locator, degrees: number, closer: number, ms: number) {
		const m = await this.#where(head)
		await this.reach(from)
		const s = this.#at
		const [r, a] = [Math.hypot(s.x - m.x, s.y - m.y), Math.atan2(s.y - m.y, s.x - m.x)]
		await this.#press()
		await this.#move(ms, (k) => {
			const [to, at] = [r - closer * this.size.zoom * k, a + (degrees * k * Math.PI) / 180]
			return { x: m.x + to * Math.cos(at), y: m.y + to * Math.sin(at) }
		})
		await sleep(140)
		await this.#release()
	}
	/** Scrolls the page this is on. */
	async wheel(over: Locator, dy: number, ms: number) {
		await this.reach(over, 300)
		await over.evaluate((node, [dy, ms]) => {
			let el: Element | null = node
			while (el && !(el.scrollHeight > el.clientHeight + 5 && /auto|scroll/.test(getComputedStyle(el).overflowY))) el = el.parentElement
			const box = el ?? document.scrollingElement!
			const [from, start] = [box.scrollTop, performance.now()]
			return new Promise<void>((done) => {
				const step = () => {
					const u = Math.min(1, (performance.now() - start) / ms)
					box.scrollTop = from + (dy * (1 - Math.cos(Math.PI * u))) / 2
					if (u < 1) requestAnimationFrame(step)
					else done()
				}
				step()
			})
		}, [dy, ms] as const)
	}
	async type(to: Locator, text: string) {
		await this.tap(to, 100)
		await this.page.keyboard.type(text, { delay: 80 })
	}
	/** The finger goes away. */
	async rest(ms: number) {
		await this.#finger(0)
		await sleep(ms)
	}
}

type Crew = Band<Size, Film>
const LOOK: Crew['look'] = {
	phone: PHONE,
	tablet: TABLET,
	context: () => ({ viewport: { width: 1920, height: 1080 }, deviceScaleFactor: 1 }),
	async open(page, url, size) {
		// Not the address of the network this is filmed in.
		const join = [{ url: 'http://lautr.local:8080', svg: readFileSync(new URL('video-qr.svg', import.meta.url), 'utf8') }]
		await page.route('**/api/join', (r) => r.fulfill({ json: join }))
		await page.goto(`${url}/${size.file}`)
		return new Film(page, size)
	},
}
/** The app offers the icon on the home screen only on a phone. */
const IPHONE = { userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1' }

// ─── What the film shows, in this order ─────────────────────────────────────

const TITLES = {
	'video-intro.html': card('lautr', 'Your in-ear mix on your phone'),
	'video-outro.html': card('Have fun mixing!', 'Scan the QR code and try it. You cannot break anything.', `Music: ${MUSIC.map((m) => `“${m.name}”`).join(' and ')} by Rafael Krux, from FreePD.com (public domain)`),
}
async function title(b: Crew, file: keyof typeof TITLES, ms: number) {
	const f = await b.film(await b.device(PHONE, null), { ...PHONE, file })
	await sleep(400)
	await f.start()
	await sleep(ms)
	return f
}

const SCENES: Record<string, (b: Crew) => Promise<Film>> = {
	intro: (b) => title(b, 'video-intro.html', 3000),
	async start(b) {
		const f = await b.film(await b.device(PHONE, null), PHONE)
		const input = f.app.getByRole('textbox').first()
		await input.waitFor()
		await sleep(500)
		await f.start('Getting in')
		await f.say('Scan the QR code. No app store, no account: just <b>type your name</b>.', 1100)
		await f.type(input, 'Mara')
		await f.tap(button(f, 'Let’s go'), 400)
		await f.say('Pick the <b>monitor</b> you have today.', 900)
		await f.tap(button(f, 'Mara IE'), 700)
		await f.say('The first time, a short guide shows you the basics.', 700)
		await f.tap(button(f, 'Next'), 1000)
		await f.tap(button(f, 'Close'), 700)
		await f.say('Then choose how to begin: <b>build</b> a mix, <b>copy</b> one, or keep what is there.', 300)
		await f.rest(2300)
		return f
	},
	async build(b) {
		const f = await b.arrives('Mara', 'Mara IE')
		await button(f, 'Mara IE').click()
		await button(f, /^Build it step by step/).waitFor()
		await sleep(500)
		await f.start('Build a mix from silence')
		await f.say('No mix yet? Go <b>step by step</b>.', 700)
		await f.tap(button(f, /^Build it step by step/), 700)
		await f.tap(button(f, 'Start'), 500)
		await f.say('First only you, then one group after the other. <b>Pull it closer</b> until it is loud enough, then tap <b>Next</b>.', 500)
		for (const c of [14, 24, 12, 18]) {
			await f.orbit(f.app.locator('.builder .dot.selected'), f.app.locator('.builder .space svg'), 0, c, 600)
			await f.tap(button(f, 'Next'), 450)
		}
		await f.rest(900)
		return f
	},
	async faders(b) {
		const f = await b.musician('Mara', 'Mara IE')
		await f.start('Louder and quieter')
		await f.say('<b>Swipe up or down</b> anywhere on a channel. A tap alone changes nothing.', 500)
		await f.drag(strip(f, 'Drums').locator('.travel'), [[0, -70], [0, 30]], 2000)
		await f.say('Small steps: <b>+</b> and <b>−</b>. The speaker <b>mutes</b>.', 300)
		for (let i = 0; i < 3; i++) await f.tap(strip(f, 'Drums').locator('.minus'), 160)
		await f.tap(strip(f, 'Drums').locator('.mute'), 700)
		await f.tap(strip(f, 'Drums').locator('.mute'), 400)
		await f.say('Changed your mind? The arrows at the top <b>undo</b> and <b>redo</b> every step.', 400)
		await f.tap(button(f, 'Undo'), 450)
		await f.tap(button(f, 'Undo'), 450)
		await f.tap(button(f, 'Redo'), 500)
		await f.rest(500)
		return f
	},
	async 'more-me'(b) {
		const f = await b.musician('Mara', 'Mara IE')
		await f.start('More me')
		await f.say('Pull yourself up. At <b>0 dB</b> the fader stops.', 400)
		await f.drag(strip(f, 'Me').locator('.travel'), [[0, -130]], 1300)
		await f.say('From there, <b>+</b> turns <b>everything else down</b>. You hear yourself better, and it does not get louder overall.', 600)
		for (let i = 0; i < 5; i++) await f.tap(strip(f, 'Me').locator('.plus'), 330)
		await f.rest(1500)
		return f
	},
	async groups(b) {
		const f = await b.musician('Mara', 'Mara IE')
		await f.start('Groups and favorites')
		await f.say('Stacked names are groups. <b>Tap the name</b> to open one and change single channels.', 700)
		await f.tap(strip(f, 'Drums').locator('.name'), 600)
		await f.drag(strip(f, 'Snare').locator('.travel'), [[0, 70]], 800)
		await f.say('Tap a channel name for its details. A <b>favorite</b> moves to the front of the overview.', 300)
		await f.tap(strip(f, 'Kick').locator('.name'), 900)
		await f.tap(button(f, 'Favorite'), 700)
		await f.page.keyboard.press('Escape')
		await sleep(400)
		await f.tap(f.app.locator('.below button').first(), 900)
		await f.say('<b>Hold a name</b> to hear only that. Let go and your whole mix is back.', 200)
		await f.hold(strip(f, 'Bass').locator('.name'), 2300)
		await f.rest(900)
		return f
	},
	async around(b) {
		const f = await b.musician('Mara', 'Mara IE')
		await f.start('All around your head')
		await f.say('The small ring shows where a channel comes from. <b>Drag it</b> to move the sound.', 500)
		await f.drag(strip(f, 'Drums').locator('button.pan'), [[0, -45]], 1100)
		await f.say('The <b>360° view</b> shows everything at once. Around the head is the <b>direction</b> …', 100)
		await f.tap(tab(f, '360°'), 600)
		const head = f.app.locator('.space > svg')
		await f.orbit(dot(f, 'Keys'), head, -40, 0, 1500)
		await f.say('… and <b>closer is louder</b>.', 200)
		await f.orbit(dot(f, 'Guitars'), head, 0, 22, 1100)
		await f.say('Lock the <b>level</b> if you only want to change the direction.', 100)
		await f.tap(f.app.locator('.corner.lock'), 300)
		await f.orbit(dot(f, 'Tracks'), head, 45, 0, 1300)
		await f.rest(900)
		return f
	},
	async overall(b) {
		const f = await b.musician('Mara', 'Mara IE')
		await f.start('Volume and EQ')
		await f.say('Under <b>Overall</b> you set how loud your in-ear is in total.', 200)
		await f.tap(tab(f, 'Overall'), 600)
		const minus = f.app.locator('button.step').first()
		for (let i = 0; i < 3; i++) await f.tap(minus, 220)
		await f.say('Shape the sound with the <b>EQ</b>: drag a band, double tap to reset it.', 200)
		const m = f.app.locator('.graph .dot')
		await f.drag(m.nth(0), [[14, -38]], 900)
		await f.drag(m.nth(1), [[10, 34]], 900)
		await f.drag(m.nth(2), [[12, -26]], 900)
		await f.rest(1000)
		return f
	},
	async save(b) {
		const f = await b.musician('Mara', 'Mara IE')
		await f.start('Save your mix')
		await f.say('Sounds good? <b>Save it</b> under My mixes.', 300)
		await f.tap(tab(f, 'My mixes'), 500)
		await f.tap(button(f, 'Save your mix'), 500)
		await f.type(f.app.getByRole('textbox').first(), 'Sunday')
		await f.tap(button(f, 'Save'), 700)
		await f.say('Forgot it? lautr also keeps <b>one state per day</b> by itself.', 200)
		await f.rest(2000)
		return f
	},
	async recall(b) {
		const f = await b.arrives('Mara', 'Timo IE', { aux: 'Mara IE', name: 'Sunday', note: 'Loud keys, little bass' })
		await f.start('Next week, another monitor')
		await f.say('Your mix comes along, <b>whichever monitor</b> you get.', 900)
		await f.tap(button(f, 'Timo IE'), 1100)
		await f.tap(button(f, /^Load “Sunday”/), 500)
		await f.say('Channels are found by name, and your own voice is swapped to today’s position. You see <b>what changes</b> first.', 2300)
		await f.tap(button(f, 'Load now'), 900)
		await f.say('Not right? <b>One tap</b> undoes it.', 200)
		await f.rest(1900)
		return f
	},
	async copy(b) {
		const o = await b.musician('Ines', 'Ines IE')
		await b.talk(o.page, 'Ines IE', { ...MIX, Kick: [-20, 0], Snare: [-24, 12], 'A-Git': [-6, -80], Keys: [-8, 48], Tracks: [-30, 165], Bass: [-16, -20] })
		await b.store(o, 'Ines IE', 'Acoustic set', 'Without drums')
		const f = await b.musician('Mara', 'Mara IE')
		await tab(f, 'My mixes').click()
		await sleep(400)
		await f.start('Copy or start over')
		await f.say('<b>Copy</b> what somebody else hears right now, or a mix they have saved. Theirs stays as it is.', 500)
		await f.tap(button(f, /^Copy another mix/), 900)
		await f.tap(button(f, /^Ines IE/), 1800)
		await f.tap(button(f, 'Cancel'), 500)
		await f.say('<b>Reset</b> pulls every channel down, for a fresh start.', 200)
		await f.tap(button(f, 'Reset mix'), 1500)
		await f.rest(400)
		return f
	},
	async more(b) {
		const f = await b.musician('Mara', 'Mara IE', {}, PHONE, IPHONE)
		await f.start('Make it yours')
		await f.say('Under <b>More</b>: hide channels you do not need.', 200)
		await f.tap(tab(f, 'More'), 500)
		await f.tap(button(f, /^Hide channels/), 700)
		await f.tap(f.app.locator('label.line input').nth(2), 250)
		await f.tap(f.app.locator('label.line input').nth(4), 400)
		await f.page.keyboard.press('Escape')
		await sleep(400)
		await f.say('Put lautr on your <b>home screen</b>, or show the <b>QR code</b> to others.', 200)
		await f.tap(button(f, /^Show QR code/), 1600)
		await f.page.keyboard.press('Escape')
		await sleep(400)
		await f.say('Build your <b>own groups</b>: several channels on one fader.', 100)
		await f.wheel(button(f, 'New group'), 400, 500)
		await f.tap(button(f, 'New group'), 500)
		await f.type(f.app.locator('input[maxlength="24"]'), 'Band')
		await f.tap(f.app.locator('.palette button').nth(4), 200)
		for (const i of [0, 1, 2]) await f.tap(f.app.locator('label.line input').nth(i), 100)
		await f.tap(button(f, 'Save'), 700)
		await f.wheel(button(f, 'New group'), -600, 400)
		await f.say('<b>Lock the screen</b> against accidental taps on stage. Hold to unlock.', 100)
		await f.tap(button(f, /^Lock screen/), 1100)
		await f.hold(f.app.locator('.lock button'), 1500)
		await f.rest(600)
		return f
	},
	async sideways(b) {
		const f = await b.musician('Mara', 'Mara IE', {}, WIDE)
		await f.start('Turn your phone')
		await f.say('Held <b>sideways</b>, more channels fit on the screen. Tablets work, too.', 500)
		await f.drag(strip(f, 'Bass').locator('.travel'), [[0, -40]], 900)
		await f.tap(tab(f, '360°'), 500)
		await f.rest(1300)
		return f
	},
	async engineer(b) {
		const f = await b.engineer()
		await f.start('For the engineer')
		await f.say('Every monitor at a glance: <b>who</b> is there, <b>signal</b>, <b>level</b> and <b>mute</b>.', 2300)
		await f.say('One tap opens a mix <b>to help</b>, one tap leads back.', 200)
		await f.tap(f.app.locator('.tile', { hasText: 'Keys IE' }), 700)
		await f.drag(strip(f, 'Bass').locator('.travel'), [[0, -70]], 1000)
		await f.tap(f.app.locator('button.back:visible').first(), 600)
		await f.say('In the settings: <b>lock</b> mixing or loading for everybody …', 100)
		await f.tap(button(f, 'Settings'), 600)
		const lock = f.app.locator('input[type=checkbox]').first()
		await f.tap(lock, 900)
		await f.tap(lock, 300)
		await f.say('… set <b>limits</b> for the levels, choose the visible buses and keep a <b>backup</b>.', 100)
		const some = f.app.locator('.page section').nth(2)
		await f.wheel(some, 480, 1100)
		await sleep(900)
		await f.wheel(some, 1500, 1500)
		await sleep(900)
		await f.wheel(some, -3000, 500)
		await f.say('Assign <b>vocal positions</b>, sort <b>groups</b> and manage <b>people</b>.', 100)
		for (const n of ['Vocal positions', 'Groups', 'People']) await f.tap(button(f, n), 1100)
		await f.rest(500)
		return f
	},
	outro: (b) => title(b, 'video-outro.html', 4300),
}
// ─── ────────────────────────────────────────────────────────────────────────

const clip = (scene: string) => join(dir, `${scene}.mp4`)

async function shoot(scene: string) {
	// Desk and browser of its own: Mara is in all of them.
	const browser = await chromium.launch({ channel: 'chromium' }).catch(() => chromium.launch({ channel: 'chrome' }))
	try {
		const band: Crew = new Band(browser, await demo(), LOOK)
		await band.prepare()
		await (await SCENES[scene](band)).save(clip(scene))
		console.log(`${scene} done`)
	} finally {
		await browser.close()
	}
}

async function music(): Promise<string[]> {
	return Promise.all(
		MUSIC.map(async ({ name, sha }) => {
			const file = join(dir, `${name}.mp3`)
			if (!existsSync(file)) {
				const url = `https://archive.org/download/freepd/upbeat/${encodeURIComponent(name)}.mp3`
				const r = await fetch(url)
				const data = Buffer.from(await r.arrayBuffer())
				if (!r.ok || createHash('sha256').update(data).digest('hex') !== sha) throw new Error(`not the music we know: ${url} (${r.status})`)
				writeFileSync(file, data)
			}
			return file
		}),
	)
}

/** One scene after the other, with the music below. */
async function cut(songs: string[]) {
	const list = join(temp, 'scenes.txt')
	writeFileSync(list, Object.keys(SCENES).map((s) => `file '${clip(s)}'`).join('\n'))
	const scenes = ['-f', 'concat', '-safe', '0', '-i', list]
	const said = await ffmpeg([...scenes, '-c', 'copy', '-f', 'null', '-'])
	const [h, m, s] = [...said.matchAll(/time=(\d+):(\d+):([\d.]+)/g)].at(-1)!.slice(1).map(Number)
	const length = h * 3600 + m * 60 + s
	const most = MUSIC.reduce((sum, m) => sum + m.until, 0)
	if (length > most) throw new Error(`${Math.round(length)} s are longer than the music`)
	const sound = 128_000
	const rate = Math.floor((MOST * 8 * 0.98) / length - sound)
	const look = ['-vf', `fade=in:0:d=0.5,fade=out:st=${length - 0.6}:d=0.6`, '-c:v', 'libx264', '-preset', 'slow', '-b:v', `${rate}`, '-pix_fmt', 'yuv420p', '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-passlogfile', join(temp, 'pass')]
	await ffmpeg([...scenes, ...look, '-pass', '1', '-an', '-f', 'null', '-'])
	const parts = MUSIC.map((m, i) => `[${i + 1}:a]atrim=0:${m.until},asetpts=PTS-STARTPTS[m${i}]`).join(';')
	const mixed = `${parts};[m0][m1]acrossfade=d=1.2,atrim=0:${length},loudnorm=I=-16:TP=-1.5:LRA=9,aresample=48000,aformat=channel_layouts=stereo,afade=in:d=0.4,afade=out:st=${length - 4}:d=4[a]`
	await ffmpeg([...scenes, ...songs.flatMap((f) => ['-i', f]), '-filter_complex', mixed, '-map', '0:v', '-map', '[a]', ...look, '-pass', '2', '-c:a', 'aac', '-b:a', `${sound}`, '-movflags', '+faststart', '-t', `${length}`, out])
	const size = statSync(out).size
	console.log(`${out}: ${Math.floor(length / 60)}:${`${Math.floor(length % 60)}`.padStart(2, '0')} min, ${(size / 1e6).toFixed(1)} MB`)
	if (size > 10_000_000) throw new Error('too large for GitHub')
}

async function main() {
	const all = Object.keys(SCENES)
	const unknown = only.filter((s) => !all.includes(s))
	if (unknown.length) throw new Error(`no scene called ${unknown.join(', ')}. There are: ${all.join(', ')}`)
	mkdirSync(dir, { recursive: true })
	const songs = await music()
	console.log('building …')
	build({ ...Object.fromEntries([PHONE, WIDE, TABLET].map((s) => [s.file, stage(s)])), ...TITLES })
	const queue = all.filter((s) => !only.length || only.includes(s) || !existsSync(clip(s)))
	const failed: string[] = []
	const crew = async () => {
		for (let s = queue.shift(); s; s = queue.shift()) {
			await shoot(s).catch((e) => {
				console.error(`${s}: ${e}`)
				failed.push(s!)
			})
		}
	}
	await Promise.all(Array.from({ length: ABREAST }, crew))
	if (failed.length) throw new Error(`no film without ${failed.join(', ')}. Again: npm run video -- ${failed.join(' ')}`)
	console.log('cutting …')
	await cut(songs)
}

await during(main)

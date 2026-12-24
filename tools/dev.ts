// Development: Vite on 5173 (changes show at once) and a debug server on 8098 that is built and started
// again when the Rust code changes. The real server on 8080 is not touched, see deploy.ts for that.
//
//   npm run dev              pretend desk
//   npm run dev -- --desk    the real desk! With its own database, not the one of the musicians
import { spawn, type ChildProcess } from 'node:child_process'
import { existsSync, watch } from 'node:fs'
import { homedir } from 'node:os'
import { delimiter, join } from 'node:path'
import { parseArgs } from 'node:util'

const { values: opt } = parseArgs({ options: { desk: { type: 'boolean', default: false }, port: { type: 'string', default: '8098' } } })
const root = join(import.meta.dirname, '..')
const server = join(root, 'server')
const vite = join(root, 'web/node_modules/vite/bin/vite.js')
const env = { ...process.env, PATH: `${join(homedir(), '.cargo/bin')}${delimiter}${process.env.PATH}` }

if (!existsSync(vite)) {
	console.error('Run "npm --prefix web ci" first.')
	process.exit(1)
}

const log = (text: string) => console.log(`\x1b[36m[dev]\x1b[0m ${text}`)
let app: ChildProcess | null = null
let building = false
let again = false
let ending = false

const page = spawn(process.execPath, [vite, '--strictPort'], { cwd: join(root, 'web'), env: { ...env, MONMIX: `http://localhost:${opt.port}` }, stdio: 'inherit' })
page.on('exit', () => end(1))

function end(code: number) {
	if (ending) return
	ending = true
	page.kill()
	app?.kill()
	process.exit(code)
}
process.on('SIGINT', () => end(0))
process.on('SIGTERM', () => end(0))

async function stop() {
	const old = app
	app = null
	if (!old || old.exitCode !== null || old.signalCode !== null) return
	await new Promise((done) => {
		old.once('exit', done)
		old.kill()
	})
}

/** The old server keeps running until the new one has been built, also when there is a mistake in the code. */
async function build() {
	if (building) {
		again = true
		return
	}
	building = true
	do {
		again = false
		const ok = await new Promise((done) => {
			const cargo = spawn('cargo', ['build'], { cwd: server, env, stdio: 'inherit' })
			cargo.on('error', (e) => (log(`cargo: ${e.message}`), done(false)))
			cargo.on('exit', (code) => done(code === 0))
		})
		if (again || ending) continue
		if (!ok) {
			log('build failed, waiting for the next change')
			continue
		}
		await stop()
		const desk = opt.desk ? ['--data-dir', join(server, 'target/dev-data')] : ['--demo', '--admin-pin', '1234']
		const next = spawn(join(server, 'target/debug/lv1-mon-recall'), ['--port', opt.port, '--no-mdns', ...desk], { env, stdio: 'inherit' })
		next.on('error', (e) => log(e.message))
		next.on('exit', (code) => app === next && log(`server stopped (${code}), waiting for the next change`))
		app = next
		log(`server on ${opt.port}, ${opt.desk ? 'REAL DESK' : 'pretend desk, PIN 1234'}. Open http://localhost:5173`)
	} while (again && !ending)
	building = false
}

let timer: NodeJS.Timeout | undefined
watch(server, { recursive: true }, (_, file) => {
	if (!file || !/^(src[\\/].*\.rs|Cargo\.(toml|lock)|build\.rs)$/.test(file)) return
	clearTimeout(timer)
	timer = setTimeout(build, 200)
})
void build()

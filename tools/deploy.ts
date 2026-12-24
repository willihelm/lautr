// Puts the current code into service on port 8080 of this Mac: tests, release build, restart. The running
// server is only stopped when everything before has worked. If the new one does not start, the old one comes back.
//
//   npm run deploy                      options after -- go to the server
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, openSync, readFileSync, renameSync, statSync } from 'node:fs'
import { homedir } from 'node:os'
import { basename, join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

const PORT = 8080
const root = join(import.meta.dirname, '..')
const [web, server] = [join(root, 'web'), join(root, 'server')]
const program = join(root, 'dist/lv1-mon-recall')
const previous = `${program}.previous`
const logFile = join(root, 'logs/server.out')
const args = process.argv.slice(2)
const env = { ...process.env, PATH: `${join(homedir(), '.cargo/bin')}:${process.env.PATH}` }

function fail(text: string): never {
	console.error(`\n✗ ${text}`)
	process.exit(1)
}
type Job = [cwd: string, cmd: string, ...args: string[]]
/** Jobs that do not depend on each other, at the same time. The output of each one comes in one piece. */
async function run(...jobs: Job[]) {
	const ok = await Promise.all(
		jobs.map(([cwd, cmd, ...a]) => {
			const began = Date.now()
			return new Promise<boolean>((done) => {
				const p = spawn(cmd, a, { cwd, env })
				let text = ''
				p.stdout.on('data', (d) => (text += d))
				p.stderr.on('data', (d) => (text += d))
				p.on('error', (e) => (text += e.message))
				p.on('close', (code) => {
					console.log(`${code === 0 ? '✓' : '✗'} ${cmd} ${a.join(' ')} (${((Date.now() - began) / 1000).toFixed(1)} s)`)
					if (code !== 0) console.log(text)
					done(code === 0)
				})
			})
		}),
	)
	if (ok.includes(false)) fail('Stopped. The running server was not touched.')
}
/** Who listens on the port. */
function running(): number | null {
	const out = spawnSync('lsof', ['-nP', '-t', `-iTCP:${PORT}`, '-sTCP:LISTEN'], { encoding: 'utf8' })
	if (out.error) fail(`lsof: ${out.error.message}`)
	return Number(out.stdout.trim().split('\n')[0]) || null
}
async function until(seconds: number, ok: () => boolean | Promise<boolean>) {
	for (let i = 0; i < seconds * 5; i++) {
		if (await ok()) return true
		await sleep(200)
	}
	return false
}

if (args.some((a) => /^--(port|demo)\b/.test(a))) fail(`Deploys the real server on port ${PORT}. For everything else: npm run dev`)

// Not "npm ci" every time: it would pull the packages away from under a running "npm run dev".
const installed = join(web, 'node_modules/.package-lock.json')
if (!existsSync(installed) || statSync(installed).mtimeMs < statSync(join(web, 'package-lock.json')).mtimeMs) await run([web, 'npm', 'ci'])
await run([web, 'npm', 'run', 'check'], [web, 'npm', 'test'], [web, 'npm', 'run', 'build'])
// The release build contains the web app, so it comes after it. The server tests watch the clock: they run
// when nothing is being compiled any more.
await run([server, 'cargo', 'build', '--release'], [server, 'cargo', 'test', '--no-run'])
await run([server, 'cargo', 'test'])

const old = running()
if (old) {
	const name = basename(execFileSync('ps', ['-o', 'comm=', '-p', String(old)], { encoding: 'utf8' }).trim())
	if (name !== 'lv1-mon-recall') fail(`Port ${PORT} is used by another program: ${name} (${old})`)
}

// Rename instead of overwriting: macOS kills a signed program whose file changes under it.
mkdirSync(join(root, 'dist'), { recursive: true })
mkdirSync(join(root, 'logs'), { recursive: true })
if (existsSync(program)) renameSync(program, previous)
copyFileSync(join(server, 'target/release/lv1-mon-recall'), program)

async function stop(pid: number) {
	process.kill(pid)
	return until(10, () => running() !== pid)
}
function start() {
	const out = openSync(logFile, 'a')
	spawn(program, args, { cwd: root, detached: true, stdio: ['ignore', out, out] }).unref()
}
/** Up, and with the web app that was just built. */
const page = /assets\/index-[\w-]+\.js/.exec(readFileSync(join(web, 'dist/index.html'), 'utf8'))?.[0]
if (!page) fail('No web app in web/dist. The running server was not touched.')
const serves = async () => {
	try {
		return (await (await fetch(`http://localhost:${PORT}/`)).text()).includes(page)
	} catch {
		return false
	}
}

console.log(`\n▸ restart${old ? ` (was ${old})` : ''}`)
if (old && !(await stop(old))) fail(`The old server (${old}) does not stop. It is still running.`)
const from = existsSync(logFile) ? statSync(logFile).size : 0
start()
if (!(await until(15, serves))) {
	const broken = running()
	if (broken) await stop(broken)
	if (existsSync(previous)) {
		renameSync(previous, program)
		start()
		const back = await until(15, () => running() !== null)
		fail(`The new server did not start, see ${logFile}. ${back ? 'The old one is running again.' : 'The old one did not come back either!'}`)
	}
	fail(`The new server did not start, see ${logFile}.`)
}
const desk = await until(10, () => readFileSync(logFile).subarray(from).includes('connected to'))
console.log(`\n✓ New version on port ${PORT} (${running()}), ${desk ? 'connected to the desk' : 'but no desk found yet'}. Log: ${logFile}`)

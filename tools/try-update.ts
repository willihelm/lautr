// Plays a whole update through with the pretend desk: builds this version and a newer one, signs it with a key made
// for this run, offers it on this computer, installs it over the interface of the engineer view and looks whether the
// new one runs. Also in CI, for Windows.
//
//   node tools/try-update.ts
//   node tools/try-update.ts --by-hand     stops before the update, to click through it in the browser
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { copyFileSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { homedir, tmpdir } from 'node:os'
import { delimiter, join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

const NEW = '99.0.0'
const PORT = 8097
const CHANGELOG = [NEW, '98.0.0', '0.0.1'].map((version) => ({ version, date: '2026-12-30', notes: `### New\n\n- A test of ${version}` }))
const SIGNER = '@tauri-apps/cli@2.12.4'
const windows = process.platform === 'win32'
const exe = windows ? '.exe' : ''
const platform = windows ? 'windows-x64' : 'macos-arm64'
const server = join(import.meta.dirname, '../server')
const dir = mkdtempSync(join(tmpdir(), 'lautr-update-'))
const env: NodeJS.ProcessEnv = { ...process.env, PATH: `${join(homedir(), '.cargo/bin')}${delimiter}${process.env.PATH}` }

const run = (cmd: string, args: string[], cwd = dir) => execFileSync(cmd, args, { cwd, env, stdio: ['ignore', 'ignore', 'inherit'], shell: windows })
const signer = (...args: string[]) => run('npx', ['--yes', SIGNER, 'signer', ...args])
function build(to: string) {
	run('cargo', ['build'], server)
	copyFileSync(join(server, `target/debug/lautr${exe}`), to)
}

// As an option an empty password would be lost on the way through the shell of Windows.
env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ''
signer('generate', '--ci', '-w', 'test.key')
env.LAUTR_TEST_KEY = readFileSync(join(dir, 'test.key.pub'), 'utf8').trim()

// A folder with a space, as people have them.
mkdirSync(join(dir, 'lautr'))
const program = join(dir, 'lautr', `lautr${exe}`)
const file = `lautr_${NEW}_${platform}${exe}`
console.log('▸ build both versions')
build(program)
const files = ['Cargo.toml', 'Cargo.lock'].map((f) => join(server, f))
const before = files.map((f) => readFileSync(f, 'utf8'))
try {
	writeFileSync(files[0], before[0].replace(/^version = ".*"/m, `version = "${NEW}"`))
	build(join(dir, file))
} finally {
	files.forEach((f, i) => writeFileSync(f, before[i]))
}
signer('sign', '-f', 'test.key', file)

const good = readFileSync(join(dir, file))
let offered = Buffer.concat([good, Buffer.from('!')]) // somebody has changed it
const releases = createServer((q, a) => {
	if (q.url === `/${file}`) return a.end(offered)
	const { port } = releases.address() as { port: number }
	const signature = readFileSync(join(dir, `${file}.sig`), 'utf8')
	a.end(JSON.stringify({ version: NEW, notes: '### New\n\n- A test', changelog: CHANGELOG, platforms: { [platform]: { url: `http://127.0.0.1:${port}/${file}`, signature } } }))
})
await new Promise<void>((done) => releases.listen(0, '127.0.0.1', done))
env.LAUTR_UPDATES = `http://127.0.0.1:${(releases.address() as { port: number }).port}/latest.json`

let out = ''
const app = spawn(program, ['--demo', '--no-mdns', '--port', String(PORT), '--admin-pin', '1234', '--data-dir', join(dir, 'data')], { cwd: dir, env })
app.stdout.on('data', (d) => (out += d))
app.stderr.on('data', (d) => (out += d))

let cookie = ''
async function call(method: string, path: string, body?: object) {
	const r = await fetch(`http://127.0.0.1:${PORT}/api/${path}`, { method, headers: { cookie, 'content-type': 'application/json' }, body: body && JSON.stringify(body) })
	cookie ||= r.headers.get('set-cookie')?.split(';')[0] ?? ''
	return { status: r.status, data: (await r.json()) as any }
}
async function until(what: string, ok: () => boolean) {
	for (let i = 0; i < 150; i++) {
		if (ok()) return
		await sleep(200)
	}
	throw new Error(`not in time: ${what}`)
}

try {
	await until('the old version runs', () => / is running/.test(out))
	await call('GET', 'session')
	assert.equal((await call('POST', 'admin/update/check')).status, 403, 'only for engineers')
	assert.equal((await call('POST', 'admin/login', { pin: '1234' })).status, 200)
	assert.equal((await call('PUT', 'admin/pin', { pin: '5678' })).status, 200)
	const { update } = (await call('POST', 'admin/update/check')).data
	assert.equal(update.version, NEW)
	assert.deepEqual(update.changes, CHANGELOG.slice(0, 2), 'everything since the running version')

	console.log('▸ a program that was changed after signing')
	assert.equal((await call('POST', 'admin/update', { version: NEW })).status, 500)
	assert.match(out, /signature does not fit/)
	assert.deepEqual(readdirSync(join(dir, 'lautr')), [`lautr${exe}`], 'nothing left behind')

	console.log('▸ the real one')
	offered = good
	if (process.argv.includes('--by-hand')) {
		console.log(`Open http://localhost:${PORT}/#/admin, PIN 5678. Ctrl+C ends it.`)
		await new Promise((done) => process.once('SIGINT', done).once('SIGTERM', done))
		process.exitCode = 0
	} else {
	assert.equal((await call('POST', 'admin/update', { version: NEW })).status, 200)
	await until('the new version runs', () => out.includes(`lautr ${NEW} is running`))
	assert.equal(app.exitCode, null, 'whoever started it still sees it running')
	assert.deepEqual((await call('POST', 'admin/update/check')).data, { update: null }, 'still logged in, and up to date')
	assert.equal((await call('POST', 'admin/login', { pin: '1234' })).status, 403, 'the PIN of the options is not set again')
	assert.equal(readdirSync(join(dir, 'lautr')).length, 2, 'the new one and the one before')
	console.log(`✓ updated to ${NEW} and running again`)
	}
} catch (e) {
	console.log(out)
	throw e
} finally {
	releases.close()
	if (windows) execFileSync('taskkill', ['/pid', String(app.pid), '/T', '/F'])
	else app.kill()
	await sleep(1500)
	rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 })
}

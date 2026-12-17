// Protocol sniffer for the LV1 MyRemote protocol.
//
// Connects to eMotion LV1 like the MyFOH / MyMon apps do, prints every message the
// desk sends and writes all of it to logs/<timestamp>.jsonl. Commands typed while it
// runs ask the desk for data or change a send, so we can see what comes back.
//
//   npm run sniff                      discover the desk and listen
//   npm run sniff -- --aux 9           also focus aux 9 and ask for its sends
//   npm run sniff -- --style mymon     register as MyMon instead of MyFOH
//   npm run sniff -- --host 192.168.1.20 --port 63111
//
// Type "help" while it runs for the commands.

import { createInterface } from 'node:readline'
import { createWriteStream, mkdirSync } from 'node:fs'
import { parseArgs } from 'node:util'
import { discover } from '../src/protocol/discover.ts'
import { Lv1Client } from '../src/protocol/client.ts'
import type { HandshakeStyle } from '../src/protocol/client.ts'
import type { OscArg, OscMessage } from '../src/protocol/osc.ts'

const { values: opt } = parseArgs({
	options: {
		host: { type: 'string' },
		port: { type: 'string' },
		style: { type: 'string', default: 'myfoh' },
		aux: { type: 'string' },
		all: { type: 'boolean', default: false }, // also print the high-rate noise
		width: { type: 'string', default: '24' }, // args printed per message
	},
})

/** Sent continuously by the desk, never interesting for mixes. Still logged to the file. */
const NOISE = new Set(['/ping', '/Notify/Meters', '/Notify/NetworkCongestion', '/Notify/TempoBlink'])
const WIDTH = Number(opt.width)

// ─── Log file ───────────────────────────────────────────────────────────────

mkdirSync('logs', { recursive: true })
const logPath = `logs/${new Date().toISOString().replace(/[:.]/g, '-')}.jsonl`
const log = createWriteStream(logPath)
const toJson = (o: unknown) => JSON.stringify(o, (_k, v) => (typeof v === 'bigint' ? v.toString() : Buffer.isBuffer(v) ? v.toString('hex') : v))
function record(dir: 'in' | 'out' | 'mark', m: OscMessage | { text: string }) {
	log.write(toJson({ t: new Date().toISOString(), dir, ...m }) + '\n')
}

// ─── What we learn about the desk while listening ───────────────────────────

const auxNames: string[] = [] // combined aux index (FX first, then monitors) → name
const trackNames = new Map<string, string>() // "group.ch" → name

function learn(m: OscMessage) {
	if (m.address === '/Aux/Tracks') {
		// i:count, then (i idx, i group, s name) × count
		auxNames.length = 0
		for (let k = 1; k + 2 < m.args.length; k += 3) {
			const name = m.args[k + 2]
			if (name?.type === 's') auxNames.push(name.value)
		}
		console.log(`\n  ${auxNames.length} aux buses: ${auxNames.map((n, k) => `${k + 1}=${n}`).join(', ')}\n`)
	}
	if (m.address === '/Channels') {
		// i:count, then 19 args per track: s name, i group, i ch, …
		const count = m.args[0]?.type === 'i' ? m.args[0].value : 0
		for (let k = 0; k < count; k++) {
			const base = 1 + k * 19
			const [name, g, ch] = [m.args[base], m.args[base + 1], m.args[base + 2]]
			if (name?.type === 's' && g?.type === 'i' && ch?.type === 'i') trackNames.set(`${g.value}.${ch.value}`, name.value)
		}
		const inputs = [...trackNames].filter(([k]) => k.startsWith('0.'))
		console.log(`\n  ${trackNames.size} tracks, inputs: ${inputs.slice(0, 16).map(([k, n]) => `${Number(k.split('.')[1]) + 1}=${n}`).join(', ')}${inputs.length > 16 ? ', …' : ''}\n`)
	}
}

/** For send addresses ((group, ch, aux, …)): "Vox → Mon 1". */
function annotate(m: OscMessage): string {
	if (!/\/Aux\/Send\//.test(m.address)) return ''
	const [g, ch, aux] = m.args
	if (g?.type !== 'i' || ch?.type !== 'i' || aux?.type !== 'i') return ''
	const src = trackNames.get(`${g.value}.${ch.value}`) ?? `g${g.value} ch${ch.value + 1}`
	return `   (${src} → ${auxNames[aux.value] ?? `aux ${aux.value + 1}`})`
}

// ─── Printing ───────────────────────────────────────────────────────────────

function fmtArg(a: OscArg): string {
	switch (a.type) {
		case 'T':
		case 'F':
		case 'N':
		case 'I':
			return a.type
		case 'b':
			return `b:${a.value.length}B`
		case 's':
			return JSON.stringify(a.value)
		case 'd':
		case 'f':
			return `${a.type}:${Number(a.value.toFixed(3))}`
		default:
			return `${a.type}:${a.value}`
	}
}

function print(dir: string, m: OscMessage) {
	const t = new Date().toISOString().slice(11, 23)
	const shown = m.args.slice(0, WIDTH).map(fmtArg).join(' ')
	const more = m.args.length > WIDTH ? ` … (+${m.args.length - WIDTH} args)` : ''
	console.log(`${t} ${dir} ${m.address} ${shown}${more}${annotate(m)}`)
}

// ─── Commands ───────────────────────────────────────────────────────────────

const HELP = `
Commands (channel and aux numbers are 1-based, like in eMotion):
  mark <text>             write a marker into the log ("moving pan Ch 1 → Mon 1")
  tracks                  ask for the aux list            (/Get/Aux/Tracks)
  aux <n>                 focus aux n, 0 = none            (/Set/AuxId)
  sends <n>               ask for all sends of aux n       (/Get/Sends)
  gain <ch> <aux> <dB>    set send level                   (/Set/Aux/Send/Gain)
  pan <ch> <aux> <-1..1>  set send pan                     (/Set/Aux/Send/Pan)
  on <ch> <aux> <0|1>     send on/off                      (/Set/Aux/Send/On)
  raw /Addr i:1 d:-10 s:text T F    send anything
  quit
`

const i = (value: number): OscArg => ({ type: 'i', value })
const d = (value: number): OscArg => ({ type: 'd', value })

function parseRawArg(tok: string): OscArg {
	if (tok === 'T' || tok === 'F') return { type: tok }
	const [type, ...rest] = tok.split(':')
	const v = rest.join(':')
	if (type === 'i') return i(parseInt(v, 10))
	if (type === 'f') return { type: 'f', value: parseFloat(v) }
	if (type === 'd') return d(parseFloat(v))
	if (type === 's') return { type: 's', value: v }
	throw new Error(`unknown arg "${tok}" (use i:, f:, d:, s:, T, F)`)
}

function command(client: Lv1Client, line: string) {
	const [cmd, ...a] = line.trim().split(/\s+/)
	const n = a.map(Number)
	const send = (address: string, args: OscArg[] = []) => client.send(address, args)
	switch (cmd) {
		case '':
			return
		case 'help':
			return console.log(HELP)
		case 'mark': {
			const text = a.join(' ')
			record('mark', { text })
			return console.log(`──── ${text} ────`)
		}
		case 'tracks':
			return send('/Get/Aux/Tracks')
		case 'aux':
			return send('/Set/AuxId', [i(n[0] === 0 ? -1 : n[0] - 1)])
		case 'sends':
			return send('/Get/Sends', [i(n[0] - 1)])
		case 'gain':
			return send('/Set/Aux/Send/Gain', [i(0), i(n[0] - 1), i(n[1] - 1), d(n[2])])
		case 'pan':
			return send('/Set/Aux/Send/Pan', [i(0), i(n[0] - 1), i(n[1] - 1), d(n[2])])
		case 'on':
			return send('/Set/Aux/Send/On', [i(0), i(n[0] - 1), i(n[1] - 1), { type: n[2] ? 'T' : 'F' }])
		case 'raw':
			return send(a[0], a.slice(1).map(parseRawArg))
		case 'quit':
		case 'exit':
			client.disconnect()
			return
		default:
			console.log(`unknown command "${cmd}", type help`)
	}
}

// ─── Main ───────────────────────────────────────────────────────────────────

async function main() {
	let host = opt.host
	let port = opt.port ? Number(opt.port) : undefined
	if (!port) {
		console.log('Looking for eMotion LV1 on the network (/zDNS)…')
		const desks = await discover()
		if (!desks.length) {
			console.error('No LV1 found. Is eMotion LV1 running? Pass --host and --port to skip discovery.')
			process.exit(1)
		}
		for (const desk of desks) console.log(`  found ${desk.host ?? '?'} port ${desk.port} at ${desk.addresses.join(', ')}`)
		port = desks[0].port
		host ??= desks[0].addresses[0] ?? '127.0.0.1'
	}
	host ??= '127.0.0.1'

	const client = new Lv1Client({ host, port, style: opt.style as HandshakeStyle })
	client.on('connect', () => console.log(`Connected to ${host}:${port}, handshake as ${client.style}…`))
	client.on('error', (e: Error) => console.error(`! ${e.message}`))
	client.on('sent', (m: OscMessage) => {
		record('out', m)
		print('→', m)
	})
	client.on('packet', ({ msg }: { msg: OscMessage }) => {
		record('in', msg)
		learn(msg)
		if (opt.all || !NOISE.has(msg.address)) print('←', msg)
	})
	client.on('close', () => {
		console.log(`Disconnected. Log: ${logPath}`)
		log.end(() => process.exit(0))
	})
	client.on('registered', () => {
		console.log('Registered. Type "help" for commands.\n')
		client.send('/Get/Aux/Tracks')
		if (opt.aux) {
			const aux = Number(opt.aux) - 1
			client.send('/Set/AuxId', [i(aux)])
			client.send('/Get/Sends', [i(aux)])
		}
	})
	client.connect()

	const rl = createInterface({ input: process.stdin })
	rl.on('line', (line) => {
		try {
			command(client, line)
		} catch (e) {
			console.error(`! ${(e as Error).message}`)
		}
	})
	rl.on('close', () => client.disconnect())
	process.on('SIGINT', () => client.disconnect())
}

main()

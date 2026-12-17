// LV1 "MyRemote" client: OSC over TCP, the protocol of Waves' MyFOH / MyMon apps.
//
// Ported and condensed from bitfocus/companion-module-waves-lv1 (src/osc-tcp.ts),
// MIT, (c) 2026 Miguel Lourenço. See THIRD_PARTY_LICENSE-companion-module-waves-lv1.txt.
//
// Framing: [u32 BE payload length][8-byte header 00 00 00 02 00 00 00 00][OSC payload]
// The LV1 sends /ping every ~1 s and drops the link after ~5 s without /pong.

import net from 'node:net'
import { EventEmitter } from 'node:events'
import { randomUUID } from 'node:crypto'
import { encodeMessage, decodePacket } from './osc.ts'
import type { OscArg, OscMessage } from './osc.ts'

const HEADER = Buffer.from([0, 0, 0, 2, 0, 0, 0, 0])
const HEADER_LEN = 8

/** How the LV1 sees us: MyFOH (iPad, whole desk) or MyMon (phone, one aux mix). */
export type HandshakeStyle = 'myfoh' | 'mymon'

export interface ClientOptions {
	host: string
	port: number
	deviceName?: string
	style?: HandshakeStyle
}

/**
 * Events: 'connect', 'registered', 'packet' ({ msg, raw }), 'sent' (msg), 'error', 'close'.
 * No auto-reconnect: this is a test tool, a dropped link should be visible.
 */
export class Lv1Client extends EventEmitter {
	readonly host: string
	readonly port: number
	readonly style: HandshakeStyle
	private deviceName: string
	private uuid = randomUUID().toUpperCase()
	private socket: net.Socket | null = null
	private rx = Buffer.alloc(0)

	constructor(opts: ClientOptions) {
		super()
		this.host = opts.host
		this.port = opts.port
		this.style = opts.style ?? 'myfoh'
		this.deviceName = opts.deviceName ?? 'MonRecall'
	}

	connect(): void {
		const sock = new net.Socket()
		this.socket = sock
		sock.setTimeout(5000)
		sock.on('timeout', () => {
			this.emit('error', new Error(`TCP connect timed out (${this.host}:${this.port})`))
			sock.destroy()
		})
		sock.on('connect', () => {
			sock.setTimeout(0)
			this.emit('connect')
			this.register().catch((e) => this.emit('error', e))
		})
		sock.on('data', (chunk) => {
			this.rx = Buffer.concat([this.rx, chunk])
			this.drain()
		})
		sock.on('error', (e) => this.emit('error', e))
		sock.on('close', () => {
			this.socket = null
			this.emit('close')
		})
		sock.connect(this.port, this.host)
	}

	disconnect(): void {
		this.socket?.destroy()
	}

	send(address: string, args: OscArg[] = []): void {
		this.sendBatch([{ address, args }])
	}

	/** Several messages in ONE TCP write (the handshake requires this). */
	sendBatch(messages: OscMessage[]): void {
		if (!this.socket) throw new Error('not connected')
		const frames = messages.map((m) => {
			const packet = encodeMessage(m.address, m.args)
			const len = Buffer.alloc(4)
			len.writeUInt32BE(packet.length, 0)
			return Buffer.concat([len, HEADER, packet])
		})
		this.socket.write(Buffer.concat(frames))
		for (const m of messages) if (m.address !== '/pong') this.emit('sent', m)
	}

	private waitFor(pred: (m: OscMessage) => boolean, ms: number): Promise<OscMessage | null> {
		return new Promise((resolve) => {
			const on = ({ msg }: { msg: OscMessage }) => {
				if (!pred(msg)) return
				this.off('packet', on)
				clearTimeout(t)
				resolve(msg)
			}
			const t = setTimeout(() => {
				this.off('packet', on)
				resolve(null)
			}, ms)
			this.on('packet', on)
		})
	}

	private isAck = (m: OscMessage) => m.address === '/handshake' && m.args[0]?.type === 'i' && m.args[0].value === 1

	private async register(): Promise<void> {
		const i = (value: number): OscArg => ({ type: 'i', value })
		const s = (value: string): OscArg => ({ type: 's', value })
		if (this.style === 'myfoh') {
			this.sendBatch([
				{ address: '/handshake', args: [i(1), i(-1), i(1)] },
				{ address: '/device_name', args: [s(this.deviceName), s(this.uuid)] },
			])
			if (!(await this.waitFor(this.isAck, 3000))) return this.failHandshake()
		} else {
			const ip = (this.socket?.localAddress ?? '127.0.0.1').replace(/^::ffff:/, '')
			this.sendBatch([
				{ address: '/Get/Aux/Tracks', args: [] },
				{ address: '/YourHostIP', args: [s(ip)] },
			])
			await this.waitFor((m) => m.address === '/Notify/CurrentSessionID', 3000)
			this.send('/handshake', [i(1), i(-1), i(0)])
			if (!(await this.waitFor(this.isAck, 3000))) return this.failHandshake()
			this.send('/device_name', [s(this.deviceName), s(this.uuid)])
		}
		this.emit('registered')
	}

	private failHandshake(): void {
		this.emit('error', new Error('No /handshake ACK after 3 s. Is MyRemote enabled in eMotion LV1?'))
		this.socket?.destroy()
	}

	private drain(): void {
		while (this.rx.length >= 4 + HEADER_LEN) {
			const size = this.rx.readUInt32BE(0)
			if (size === 0 || size > 16 * 1024 * 1024) {
				this.rx = this.rx.subarray(1) // resync
				continue
			}
			const total = 4 + HEADER_LEN + size
			if (this.rx.length < total) return
			const raw = this.rx.subarray(4 + HEADER_LEN, total)
			this.rx = this.rx.subarray(total)
			let msg: OscMessage
			try {
				msg = decodePacket(raw)
			} catch (err) {
				this.emit('error', new Error(`decode failed: ${(err as Error).message}`))
				continue
			}
			if (msg.address === '/ping') this.send('/pong', msg.args)
			this.emit('packet', { msg, raw })
		}
	}
}

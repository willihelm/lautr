// Find LV1 desks on the LAN. The LV1 announces itself with a custom OSC "/zDNS"
// packet on multicast 225.1.1.1:13337 (not mDNS). Its control port changes on
// every eMotion start and mixer-mode change, so it has to be discovered.
//
// Condensed from bitfocus/companion-module-waves-lv1 (src/zdns-discover.ts),
// MIT, (c) 2026 Miguel Lourenço. See THIRD_PARTY_LICENSE-companion-module-waves-lv1.txt.

import dgram from 'node:dgram'
import os from 'node:os'
import { decodePacket } from './osc.ts'

const MCAST_ADDR = '225.1.1.1'
const MCAST_PORT = 13337
const SERVICE = '_waveslv113._tcp'

export interface Lv1Desk {
	host: string | null
	port: number
	addresses: string[] // IPv4, best first
}

function rank(ip: string): number {
	if (ip.startsWith('127.')) return -100
	if (ip.startsWith('169.254.')) return -50
	if (/^172\.(1[6-9]|2\d|3[01])\./.test(ip)) return 30
	if (ip.startsWith('192.168.')) return 100
	if (ip.startsWith('10.')) return 90
	return 40
}

export function discover(timeoutMs = 4000): Promise<Lv1Desk[]> {
	return new Promise((resolve) => {
		const found = new Map<string, Lv1Desk>()
		const sock = dgram.createSocket({ type: 'udp4', reuseAddr: true })
		const finish = () => {
			try {
				sock.close()
			} catch {
				/* already closed */
			}
			resolve([...found.values()])
		}
		sock.on('error', (err) => {
			console.error(`Discovery failed: ${err.message}`)
			finish()
		})
		sock.on('message', (buf) => {
			let msg
			try {
				msg = decodePacket(buf)
			} catch {
				return
			}
			if (msg.address !== '/zDNS' || msg.args[0]?.type !== 's' || msg.args[0].value !== SERVICE) return
			let host: string | null = null
			let port: number | null = null
			const ips: string[] = []
			for (const a of msg.args.slice(2)) {
				if (a.type === 's') {
					if (/^\d+\.\d+\.\d+\.\d+$/.test(a.value)) ips.push(a.value)
					else if (!a.value.includes(':') && host == null && a.value) host = a.value
				} else if (a.type === 'i' && port == null && a.value > 1024 && a.value < 65536) {
					port = a.value
				}
			}
			if (port == null) return
			found.set(`${host}|${port}`, { host, port, addresses: ips.sort((a, b) => rank(b) - rank(a)) })
		})
		sock.bind(MCAST_PORT, () => {
			let joined = 0
			for (const list of Object.values(os.networkInterfaces())) {
				for (const iface of list ?? []) {
					if (iface.family !== 'IPv4' || iface.internal) continue
					try {
						sock.addMembership(MCAST_ADDR, iface.address)
						joined++
					} catch {
						/* interface refuses multicast */
					}
				}
			}
			if (!joined) {
				try {
					sock.addMembership(MCAST_ADDR)
				} catch (err) {
					console.error(`Could not join ${MCAST_ADDR}: ${(err as Error).message}`)
				}
			}
		})
		setTimeout(finish, timeoutMs)
	})
}

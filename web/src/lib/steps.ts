// Words for what was changed.

import { dB } from './fader.ts'
import type { Layout } from './groups.ts'
import type { Key, Step } from './types.ts'

type Words = (key: 'me' | 'step_load' | 'step_unload' | 'step_reset' | 'step_channels' | 'step_off' | 'step_on' | 'step_moved' | 'step_others', values?: Record<string, number>) => string

/** A channel, a group with exactly these channels, or how many they are. */
function what(srcs: Key[], l: Layout, name: (k: Key) => string, t: Words): string {
	if (srcs.length === 1) return srcs[0] === l.mine ? t('me') : name(srcs[0])
	const all = new Set(srcs)
	const g = l.groups.find((g) => g.members.length === all.size && g.members.every((k) => all.has(k)))
	if (g && g === l.myGroup) return t('me')
	return g?.name ?? t('step_channels', { n: srcs.length })
}

export function describe(s: Step, l: Layout, name: (k: Key) => string, t: Words): { title: string; detail: string } {
	if (s.kind === 'load' || s.kind === 'unload') return { title: t(s.kind === 'load' ? 'step_load' : 'step_unload'), detail: t('step_channels', { n: s.count }) }
	if (s.kind === 'reset') return { title: t('step_reset'), detail: t('step_channels', { n: s.count }) }
	const parts: string[] = []
	if (s.level) parts.push(`${dB(s.level[0])} → ${dB(s.level[1])} dB`)
	if (s.on === false) parts.push(t('step_off'))
	else if (s.on && !s.level) parts.push(t('step_on'))
	if (s.moved) parts.push(t('step_moved'))
	if (s.others) parts.push(t('step_others'))
	return { title: what(s.srcs, l, name, t), detail: parts.join(', ') }
}

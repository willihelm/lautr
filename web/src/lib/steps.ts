// Words for what was changed.

import type { Layout } from './groups.ts'
import type { Key, Step } from './types.ts'

type Words = (key: 'me' | 'step_load' | 'step_unload' | 'step_reset' | 'step_channels', values?: Record<string, number>) => string

/** A channel, a group with exactly these channels, or how many they are. */
function what(srcs: Key[], l: Layout, name: (k: Key) => string, t: Words): string {
	if (srcs.length === 1) return srcs[0] === l.mine ? t('me') : name(srcs[0])
	const all = new Set(srcs)
	const g = l.groups.find((g) => g.members.length === all.size && g.members.every((k) => all.has(k)))
	if (g && g === l.myGroup) return t('me')
	return g?.name ?? t('step_channels', { n: srcs.length })
}

export function describe(s: Step, l: Layout, name: (k: Key) => string, t: Words): string {
	if (s.kind === 'load') return t('step_load')
	if (s.kind === 'unload') return t('step_unload')
	if (s.kind === 'reset') return t('step_reset')
	return what(s.srcs, l, name, t)
}

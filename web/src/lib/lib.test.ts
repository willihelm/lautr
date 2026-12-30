import assert from 'node:assert/strict'
import test from 'node:test'
import { curvePath, freqAt, freqPos, fresh, gainPos, parseHz, qAt, qPos, sum } from './eq.ts'
import { dB, fromAngle, inkOn, levelAt, meanAngle, position, toAngle, widthArc, wrap, meterPos } from './fader.ts'
import { counting, groupState, layout, myId, myKeys, overview, resettable } from './groups.ts'
import { arrived, lasting, link, phone } from './home.ts'
import { enter, leaveOut, parts, silence } from './build.ts'
import { lit, type Heard } from './find.ts'
import { CLOSE, free, HERE, IN, inOrder, OUT, radiusOf, reach, type Disc } from './room.ts'
import { isMix, isTech, mixOf, SETTINGS, TILES } from './route.ts'
import { parseNotes } from './notes.ts'
import { notes as written } from '../../../tools/changelog.ts'
import { rest } from './snap.ts'
import { describe } from './steps.ts'
import type { Config, Send, Step, Track } from './types.ts'

test('release notes become headings and items, links and markup go', () => {
	const notes = '### New\n\n- **Louder** [faders](https://x.y)\n* `two`\r\n\nBy hand\n**Full Changelog**: https://github.com/a/b\nhttps://x.y'
	assert.deepEqual(parseNotes(notes).map((l) => [l.kind, l.text]), [['heading', 'New'], ['item', 'Louder faders'], ['item', 'two'], ['text', 'By hand']])
	assert.deepEqual(parseNotes(''), [])
})

test('release notes from commits: only what people notice, without scope', () => {
	const text = written(['fix(web)!: a tap (P26)', 'chore: tidy', 'feat: louder', 'feature: no', 'perf:  quick'])
	assert.equal(text, '### New\n\n- Louder\n\n### Fixed\n\n- A tap\n\n### Faster\n\n- Quick')
	assert.match(written(['docs: more']), /no visible changes/)
})

test('fader law is monotonic and reversible', () => {
	for (let db = -100; db <= 10; db += 0.5) assert.equal(levelAt(position(db)), db)
	assert.equal(levelAt(0), -144)
	assert.equal(levelAt(0.015), -144)
	assert.equal(levelAt(2), 10)
})

test('texts and colors', () => {
	assert.deepEqual([dB(-100), dB(-99.9)], ['−∞', '−99.9'])
	assert.deepEqual([dB(-144), dB(0), dB(3.04), dB(-12.34), dB(-0.04)], ['−∞', '0.0', '+3.0', '−12.3', '0.0'])
	assert.deepEqual([inkOn('#f3fa1d'), inkOn('#a30000')], ['#000', '#fff'])
})

test('home screen: which phone, and from the IP to the name', () => {
	const mac = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605.1.15'
	assert.deepEqual([phone('(iPhone; CPU iPhone OS 18_0)', 5), phone(mac, 5), phone(mac, 0), phone('(Linux; Android 15)', 5)], ['ios', 'ios', null, 'android'])
	const name = 'http://lautr.local:8080'
	assert.equal(lasting(name, { hostname: '192.168.1.5', port: '8080' }), name)
	assert.equal(lasting('http://lautr.local', { hostname: '192.168.1.5', port: '' }), 'http://lautr.local')
	assert.equal(lasting(name, { hostname: '192.168.1.5', port: '5173' }), null)
	assert.equal(lasting(name, { hostname: 'lautr.local', port: '8080' }), null)
	assert.equal(lasting(null, { hostname: '192.168.1.5', port: '8080' }), null)
	assert.equal(arrived(new URL(link(name, 12)).hash), 12)
	assert.equal(arrived('#/admin'), null)
})

test('the address of a mix the engineer looks into', () => {
	const at = mixOf({ key: '25.4', name: 'Mara & Lü #2 IE' })
	assert.match(at, /^#[\w/.%-]+$/) // nothing a browser would write differently
	assert.deepEqual([at, TILES, SETTINGS, '', '#/home/12', '#/administration'].map(isTech), [true, true, true, false, false, false])
	assert.deepEqual([at, TILES, SETTINGS, ''].map(isMix), [true, false, false, false])
	// In another show file the same number is somebody else.
	assert.notEqual(at, mixOf({ key: '25.4', name: 'Lia IE' }))
})

test('angles', () => {
	assert.deepEqual([wrap(190), wrap(-180), wrap(-190)], [-170, 180, 170])
	assert.equal(fromAngle(toAngle(-170, true), true), -170)
	assert.equal(toAngle(-45, false), -90)
	assert.equal(fromAngle(-135, false), -45)
	assert.ok(Math.abs(Math.abs(meanAngle([170, -170])) - 180) < 1e-9)
})

const track = (name: string, color_id: number): Track => ({ name, color_id, color: '#123456', stereo: false, links: 0 })
const send = (level: number, on = true): Send => ({ level, on, pan: 0, width: 1 })
const cfg = (over: Partial<Config> = {}): Config => ({
	step: 1, max_level: 10, max_master: 0, quiet_default: -25, recall_locked: false, mix_locked: false,
	hidden_auxes: [], slots: [], hidden: [], groups: { names: {}, custom: [], assign: {}, order: [] }, ...over,
})
const tracks = {
	'0.0': track('Kick', 18), '0.1': track('Snare', 18), '0.2': track('Bass', 7), '0.3': track('Mara', 30), '0.4': track('Voc 1 ME', 30),
	'0.5': track('Timo', 30), '0.6': track('Voc 2 ME', 30), '0.7': track('Channel 8', 13), '0.8': track('Video', 24), '0.9': track('Spotify', 24),
	'1.0': track('Speak', 9), '0.10': track('Pastor', 9), '0.11': track('Host', 9),
	'12.0': track('Drums', 18), '12.4': track('Vocals', 30), '12.6': track('Speak', 24), '25.4': track('Mara IE', 3),
}
const sends = Object.fromEntries(Object.keys(tracks).filter((k) => !k.startsWith('12.')).map((k) => [k, send(-144, false)]))
const auxes = [{ key: '25.4', name: 'Mara IE', kind: 'nx' as const, mix: true, in_ear: true, users: [], hidden: [] as string[] }]
const slots = [{ aux: '25.4', vocal: '0.3', me: '0.4' }, { aux: '25.5', vocal: '0.5', me: '0.6' }]

test('groups follow the colors of the desk', () => {
	const l = layout({ tracks, auxes, cfg: cfg({ slots }), prefs: {}, sends, aux: '25.4' })
	assert.equal(l.mine, '0.4')
	assert.deepEqual(l.groups.map((g) => [g.name, g.members]), [
		['Drums', ['0.0', '0.1']], ['Bass', ['0.2']], ['Vocals', ['0.3', '0.5']], ['Speak', ['0.8', '0.9']], ['Pastor', ['0.10', '0.11', '1.0']],
	])
})

test('an FX bus open to musicians is still a source, an in-ear bus is not', () => {
	const bus = (key: string, name: string, in_ear: boolean) => ({ ...auxes[0], key, name, in_ear })
	const l = layout({
		tracks: { ...tracks, '2.0': track('Drum Verb', 2), '2.7': track('Khang IE', 3) }, auxes: [...auxes, bus('2.0', 'Drum Verb', false), bus('2.7', 'Khang IE', true)],
		cfg: cfg({ slots }), prefs: {}, sends: { ...sends, '2.0': send(-10), '2.7': send(-10) }, aux: '25.4',
	})
	assert.ok(l.all.includes('2.0') && !l.all.includes('2.7'))
})

test('foreign ME channels and unused channels appear when they can be heard', () => {
	const l = layout({ tracks, auxes, cfg: cfg({ slots }), prefs: {}, sends: { ...sends, '0.6': send(-5), '0.7': send(-5) }, aux: '25.4' })
	assert.ok(l.all.includes('0.6') && l.all.includes('0.7'))
})

test('assignments, own groups and hidden channels', () => {
	const c = cfg({ groups: { names: { c18: 'Schlagzeug' }, custom: [{ id: 'x1', name: 'Low End', color: '#ff0000' }], assign: { '0.0': 'x1', '0.2': 'x1' }, order: ['x1'] } })
	const prefs = { hidden: [{ key: '0.9', name: 'Spotify' }], groups: [{ id: 'p1', name: 'Rhythm', color: '#fff', members: [{ key: '0.99', name: 'Kick' }, { key: '0.2', name: 'Bass' }] }] }
	const l = layout({ tracks, auxes, cfg: c, prefs, sends, aux: null })
	assert.deepEqual(l.groups[1], { id: 'x1', name: 'Low End', color: '#ff0000', members: ['0.0', '0.2'], own: false })
	assert.equal(l.groups[2].name, 'Schlagzeug')
	assert.ok(!l.groups.some((g) => g.members.includes('0.9')))
	assert.deepEqual([l.groups[0].name, l.groups[0].members, l.groups[0].own], ['Rhythm', ['0.0', '0.2'], true])
})

test('channels hidden at the desk are gone, even if they can be heard', () => {
	const desk = [{ ...auxes[0], hidden: ['0.0', '0.4', '0.5'] }, { ...auxes[0], key: '25.5', hidden: ['0.1'] }]
	const prefs = { groups: [{ id: 'p1', name: 'Rhythm', color: '#fff', members: [{ key: '0.0', name: 'Kick' }, { key: '0.2', name: 'Bass' }] }] }
	const l = layout({ tracks, auxes: desk, cfg: cfg({ slots }), prefs, sends: { ...sends, '0.5': send(-5) }, aux: '25.4' })
	assert.ok(!l.all.includes('0.0') && !l.all.includes('0.5') && l.all.includes('0.1'))
	assert.deepEqual(l.groups[0].members, ['0.2'])
	assert.equal(l.mine, '0.4', 'the own channel of the position stays')
	assert.equal(layout({ tracks, auxes: desk, cfg: cfg(), prefs: { mine: { key: '0.5', name: 'Timo' } }, sends, aux: '25.4' }).mine, null)
})

test('favorites are shown on their own and stay in their group', () => {
	const fav = (...names: string[]) => names.map((name) => ({ key: '0.99', name }))
	const l = layout({ tracks, auxes, cfg: cfg({ slots }), prefs: { favorites: fav('Snare', 'Bass', 'Voc 1 ME', 'Gone', 'Spotify'), hidden: fav('Spotify') }, sends, aux: '25.4' })
	assert.deepEqual(l.favorites, ['0.1', '0.2'], 'not the own channel, nothing hidden or missing')
	assert.deepEqual(l.groups[0].members, ['0.0', '0.1'])
	assert.deepEqual(overview(l).map((g) => g.name), ['Drums', 'Vocals', 'Video', 'Speak'], 'Bass is not there twice')
})

test('a whole group can be me', () => {
	const own = [{ id: 'p1', name: 'Rhythm', color: '#fff', members: [{ key: '0.0', name: 'Kick' }, { key: '0.2', name: 'Bass' }] }]
	const at = (group: string, name: string, over = {}) => layout({ tracks, auxes, cfg: cfg(), prefs: { mine: { group, name }, groups: own }, sends, aux: '25.4', ...over })
	const l = at('c18', 'Drums')
	assert.deepEqual([l.mine, l.myGroup?.name, myId(l), myKeys(l)], [null, 'Drums', 'c18', ['0.0', '0.1']])
	assert.ok(l.groups.includes(l.myGroup!) && !overview(l).includes(l.myGroup!), 'can be opened, but is not there twice')
	assert.equal(at('c7', 'Drums').myGroup?.id, 'c18', 'another color today: found by name')
	assert.equal(at('c18', 'Old name').myGroup?.id, 'c18')
	assert.equal(at('gone', 'Gone').myGroup, null)
	const r = at('p1', 'Rhythm')
	assert.deepEqual(r.myGroup?.members, ['0.0', '0.2'])
	assert.deepEqual(r.groups.find((g) => g.id === 'c18')?.members, ['0.1'], 'the group of the desk does not move me')
	const slot = at('c18', 'Drums', { cfg: cfg({ slots }) })
	assert.deepEqual([slot.mine, slot.myGroup], ['0.4', null], 'a vocal position comes first')

	const s = { ...sends, '0.0': send(-5), '0.1': send(-9), '0.2': send(-20) }
	const { list, rest } = parts(l, s, { name: 'Me', color: '#fff' })
	assert.deepEqual([list[0].name, list[0].srcs, list[0].mine], ['Me', ['0.0', '0.1'], true])
	assert.ok(![...list.slice(1), ...rest].some((p) => p.id === 'c18'))
	assert.deepEqual(silence(list, s), { '0.2': { on: false } }, 'building a mix leaves me on')
	const step: Step = { id: 1, kind: 'drag', srcs: ['0.1', '0.0'], time: 0, count: 2, level: null, on: false, moved: false, others: false }
	assert.equal(describe(step, l, (k) => k, (k) => k), 'me')
})

test('width is drawn to both sides of the channel', () => {
	assert.equal(widthArc(0, 0, 10, 45, 1), 'M0.00 -10.00A10 10 0 0 1 10.00 -0.00')
	assert.equal(widthArc(0, 0, 10, 0, 1, 120), 'M-8.66 5.00A10 10 0 1 1 8.66 5.00')
	assert.equal(widthArc(0, 0, 10, 0, 0), 'M0.00 -10.00A10 10 0 0 1 0.00 -10.00')
})

test('the place of a group does not depend on how loud it is', () => {
	const at = (by: number) => ({ a: send(-5 + by), b: send(-45 + by), c: send(-10, false), d: send(-144) })
	for (const by of [0, -60, -95]) assert.deepEqual(counting(['a', 'b', 'c', 'd', 'gone'], at(by)), ['a', 'b'])
	assert.deepEqual(counting(['a', 'b'], { a: send(-100), b: send(-143.9) }), ['a', 'b'])
	assert.deepEqual(counting(['a', 'b'], { a: send(-5, false), b: send(-144, false) }), ['a'], 'muted')
	assert.deepEqual(counting(['a'], { a: send(-144, false) }), ['a'])
})

test('group fader', () => {
	const s = { a: send(-5), b: send(3, false), c: send(-20) }
	assert.deepEqual(groupState(['a', 'b', 'c'], s), { on: true, level: -5 })
	assert.deepEqual(groupState(['b'], s), { on: false, level: -144 })
})

test('EQ axes are those of the curves the desk sends', () => {
	// Seen on the real desk: a band at 1 kHz peaks at 575 of 1000 points, one at 100 Hz at 255.
	assert.deepEqual([16, 100, 1000, 21357].map((f) => Math.round(freqPos(f) * 1000)), [0, 255, 575, 1000])
	for (const f of [16, 92, 371, 1584, 10992, 21357]) assert.equal(freqAt(freqPos(f)), f)
	assert.deepEqual([freqAt(-1), freqAt(2)], [16, 21357])
	assert.deepEqual([18, 0, -18].map(gainPos), [0, 0.5, 1])
	assert.equal(curvePath([], 100, 36), 'M0 18.00H100')
	assert.equal(curvePath([0, 18, -18], 100, 36), 'M0.0 18.00L50.0 0.00L100.0 36.00')
	assert.equal(curvePath([0, 12], 100, 24, 12), 'M0.0 12.00L100.0 0.00')
	assert.deepEqual([sum([1, 2], [-3, 0]), sum([], [-3, 0]), sum([1, 2], []), sum([], [])], [[-2, 2], [-3, 0], [1, 2], []])
})
test('Q of a band', () => {
	for (const q of [0.05, 0.8, 2.35, 6.5]) assert.equal(qAt(qPos(q)), q)
	assert.deepEqual([qAt(-1), qAt(2)], [0.05, 6.5])
	assert.deepEqual(fresh('2'), { gain: 0, q: 0.8, on: true, freq: 351 })
})

test('typed frequencies', () => {
	assert.deepEqual(['1500', '1,5k', '2.5 kHz', '80 Hz', '5', '99999', 'x', ''].map(parseHz), [1500, 1500, 2500, 80, 16, 21357, null, null])
})

test('meters go from -60 dB to full scale', () => {
	assert.deepEqual([-144, -60, -30, 0, 6].map(meterPos), [0, 0, 0.5, 1, 1])
})

test('a row of strips rests at the closest strip or at the end', () => {
	const starts = [0, 80, 160, 240]
	assert.equal(rest(30, starts, 200), 0)
	assert.equal(rest(50, starts, 200), 80)
	assert.equal(rest(175, starts, 200), 160)
	assert.equal(rest(190, starts, 200), 200)
	assert.equal(rest(0, starts, 0), 0)
})

test('in the room the distance is the volume', () => {
	assert.deepEqual([radiusOf(-144), radiusOf(10)], [OUT, IN])
	for (let db = -99.5; db <= 10; db += 0.5) assert.equal(levelAt(reach(radiusOf(db))), db)
	assert.equal(levelAt(reach(OUT + 40)), -144, 'pushed over the edge it is gone')
	assert.equal(levelAt(reach(0)), 10)
})

test('dots at the same place move apart', () => {
	for (const depth of [true, false]) {
		const taken: Disc[] = []
		for (let i = 0; i < 9; i++) {
			const s = free(0, 110, 24, taken, depth)
			const [r, a] = [110 + s.dr, (s.off * Math.PI) / 180]
			const d = { x: 200 + r * Math.sin(a), y: 200 - r * Math.cos(a), r: 24 }
			if (!i) assert.equal(s, HERE, 'the first one is where it belongs')
			for (const q of taken) assert.ok(Math.hypot(d.x - q.x, d.y - q.y) >= 48 * CLOSE - 1e-6)
			taken.push(d)
		}
	}
})

test('what was just moved keeps its place, the others make room', () => {
	const list = [{ id: 'me', level: -10 }, { id: 'loud', level: 0 }, { id: 'a', level: -20 }, { id: 'b', level: -30 }]
	const ids = (recent: string[]) => inOrder(list, recent, 'me').map((d) => d.id)
	assert.deepEqual(ids([]), ['me', 'loud', 'a', 'b'])
	assert.deepEqual(ids(['b', 'gone', 'a']), ['b', 'a', 'me', 'loud'])
})

test('steps in words', () => {
	const l = layout({ tracks, auxes, cfg: cfg({ slots }), prefs: {}, sends, aux: '25.4' })
	const step = (over: Partial<Step>): Step => ({ id: 1, kind: 'drag', srcs: ['0.0'], time: 0, count: 1, level: null, on: null, moved: false, others: false, ...over })
	const words = (over: Partial<Step>) => describe(step(over), l, (k) => tracks[k as keyof typeof tracks].name, (k, v) => k + (v ? v.n : ''))
	assert.equal(words({ level: [-12, -5] }), 'Kick')
	assert.equal(words({ srcs: ['0.4'], level: [0, 0], others: true }), 'me')
	assert.equal(words({ srcs: ['0.1', '0.0'], on: false }), 'Drums', 'a group by its name, in any order')
	assert.equal(words({ srcs: ['0.0', '0.2'], moved: true }), 'step_channels2')
	assert.equal(words({ kind: 'load', count: 12 }), 'step_load')
	assert.equal(words({ kind: 'reset', count: 12, level: [-5, -144] }), 'step_reset')
})

test('building a mix: silence, then one after the other', () => {
	const s = { ...sends, '0.4': send(0), '0.0': send(-5), '0.1': send(-9), '0.2': send(-40), '0.8': send(-3, false) }
	const l = layout({ tracks, auxes, cfg: cfg({ slots }), prefs: {}, sends: s, aux: '25.4' })
	const me = { name: 'Me', color: '#fff' }
	const { list, rest } = parts(l, s, me)
	assert.deepEqual(list.map((p) => p.name), ['Me', 'Drums', 'Bass'])
	assert.deepEqual(rest.map((p) => p.name), ['Vocals', 'Speak', 'Pastor'], 'what was off is only offered')
	assert.deepEqual(silence(list, s), { '0.0': { on: false }, '0.1': { on: false }, '0.2': { on: false } }, 'not the own channel, and nothing that is off anyway')
	const [mine, drums, bass] = list
	assert.deepEqual(enter(mine, -25), {}, 'the own channel stays as it is')
	assert.deepEqual(enter(drums, -25), { '0.0': { level: -25, on: true }, '0.1': { level: -29, on: true } }, 'the balance in the group stays')
	assert.deepEqual(enter(bass, -25), { '0.2': { level: -40, on: true } }, 'never louder than it was')
	const on = { level: -25, on: true }
	assert.deepEqual(enter(rest[0], -25), { '0.3': on, '0.5': on })
	assert.deepEqual(enter(rest[2], -25), { '0.10': on, '0.11': on }, 'not the group bus as well')
	assert.equal(parts(l, sends, me).list.length, 6, 'an empty mix: everything comes up')
	assert.deepEqual(leaveOut(drums), { '0.0': { on: false, level: -5 }, '0.1': { on: false, level: -9 } })
})

test('a reset takes every channel of the musician, but not talkback', () => {
	const t = { ...tracks, '8.0': track('Talkback', 9) }
	const s = { ...sends, '8.0': send(-10) }
	const here = [{ ...auxes[0], hidden: ['0.8'] }]
	const keys = resettable(layout({ tracks: t, auxes: here, cfg: cfg({ slots }), prefs: { hidden: [{ key: '0.2', name: 'Bass' }] }, sends: s, aux: '25.4' }))
	assert.ok(['0.0', '0.2', '0.4'].every((k) => keys.includes(k)), 'also the own channel and what they do not look at')
	assert.ok(!keys.includes('8.0') && !keys.includes('0.8'), 'nor what the engineer has hidden')
	assert.equal(new Set(keys).size, keys.length)
})

test('who starts to play lights up', () => {
	const keys = ['a', 'b', 'c']
	let h: Record<string, Heard> = lit({}, { a: -60, b: -20, c: -60 }, keys, 0)
	h = lit(h, { a: -15, b: -18, c: -50 }, keys, 100)
	assert.deepEqual(keys.map((k) => h[k].on), [true, false, false], 'not what goes on all the time, and no noise')
	h = lit(h, { a: -60, b: -18, c: -50 }, keys, 700)
	assert.ok(h.a.on, 'glows for a moment')
	assert.ok(!lit(h, { a: -60, b: -18, c: -50 }, keys, 1400).a.on)
})

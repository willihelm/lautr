// What is new in a version: the release notes from GitHub, written by tools/release-notes.sh as "### " headings
// over "- " lists. Only text comes out of here, never markup.

export interface Line {
	kind: 'heading' | 'item' | 'text'
	text: string
}

const plain = (s: string) => s.replace(/\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/(\*\*|__|`)/g, '').trim()
/** GitHub's "Full Changelog: …" and other bare links lead nowhere here. */
const onlyLink = (s: string) => /^(\*\*)?full changelog(\*\*)?:/i.test(s) || /^<?https?:\/\/\S+>?$/.test(s)

export function parseNotes(notes: string): Line[] {
	const lines = notes.split(/\r?\n/).map((l) => l.trim()).filter((l) => l && !onlyLink(l))
	return lines
		.map((l): Line => {
			const [, heading] = /^#{1,6}\s+(.*)$/.exec(l) ?? []
			const [, item] = /^[-*+]\s+(.*)$/.exec(l) ?? []
			return heading ? { kind: 'heading', text: plain(heading) } : item ? { kind: 'item', text: plain(item) } : { kind: 'text', text: plain(l) }
		})
		.filter((l) => l.text)
}

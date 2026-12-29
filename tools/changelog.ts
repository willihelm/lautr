// What is new in each version, from the commit subjects between the tags, newest first.
//
//   node tools/changelog.ts [v1.2.3]        as JSON, up to this tag (default: the current commit)
//
// The commits follow Conventional Commits, so the type already says which list a change belongs in. Only what a user of
// the app notices is listed: `feat`, `fix` and `perf`. The scope and a plan reference like `(P26)` are dropped.
//
// It ends up on the release page, in `latest.json` for the update dialog (.github/workflows/release.yml) and in the web
// app for "What's new" (web/vite.config.ts). `web/src/lib/notes.ts` reads the notes.
import { execFileSync } from 'node:child_process'

export interface Change {
	version: string
	/** 2026-12-30 */
	date: string
	/** Markdown: "### " headings over "- " lists */
	notes: string
}

const SECTIONS = [['New', 'feat'], ['Fixed', 'fix'], ['Faster', 'perf']] as const

export function notes(subjects: string[]): string {
	const sections = SECTIONS.map(([title, type]) => {
		const items = subjects.flatMap((s) => {
			const [, text] = new RegExp(`^${type}(?:\\([^)]*\\))?!?: +(.*)$`).exec(s) ?? []
			return text ? [`- ${text[0].toUpperCase()}${text.slice(1).replace(/ \(P\d+\)$/, '')}`] : []
		})
		return items.length ? `### ${title}\n\n${items.join('\n')}` : ''
	})
	return sections.filter(Boolean).join('\n\n') || 'Maintenance release with no visible changes.'
}

const git = (...args: string[]) => execFileSync('git', args, { cwd: import.meta.dirname, encoding: 'utf8' }).split('\n').filter(Boolean)

/** Pre-releases (v1.2.3-beta.1) are left out, unless it is the one asked for: their changes belong to the version after them. */
export function changelog(until = 'HEAD'): Change[] {
	const tags = git('tag', '--merged', until, '--sort=-v:refname').filter((t) => t === until || /^v\d+\.\d+\.\d+$/.test(t))
	if (until !== 'HEAD') tags.sort((a, b) => Number(b === until) - Number(a === until))
	return tags.map((tag, i) => ({
		version: tag.slice(1),
		date: git('log', '-1', '--format=%cs', tag)[0],
		notes: notes(git('log', '--no-merges', '--format=%s', i + 1 < tags.length ? `${tags[i + 1]}..${tag}` : tag)),
	}))
}

if (import.meta.main) console.log(JSON.stringify(changelog(process.argv[2]), null, '\t'))

import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig, type Plugin } from 'vite'
import { changelog } from '../tools/changelog.ts'

/** Svelte writes `:where(.svelte-x)`, and Safari 12 drops every rule with a selector it does not know. */
const plainSelectors: Plugin = {
	name: 'plain-selectors',
	generateBundle(_, bundle) {
		for (const f of Object.values(bundle)) {
			if (f.type === 'asset' && f.fileName.endsWith('.css')) f.source = f.source.toString().replace(/:where\((\.svelte-\w+)\)/g, '$1')
		}
	},
}

/** From the tags of git. Without git, or in a copy without tags, the app just does not offer it. */
function changes() {
	try {
		return changelog()
	} catch (e) {
		console.warn(`no changelog: ${e instanceof Error ? e.message : e}`)
		return []
	}
}

// npm run dev serves the page itself and passes /api on to the Rust server on port 8080
// (another one: LAUTR_SERVER=http://localhost:8099 npm run dev).
export default defineConfig({
	plugins: [svelte(), plainSelectors],
	define: { __CHANGELOG__: JSON.stringify(changes()) },
	// Old iPads stay at iOS 12. The rest of what they need is in src/old.ts.
	build: { target: 'safari12' },
	server: { host: true, proxy: { '/api': { target: process.env.LAUTR_SERVER ?? 'http://localhost:8080', ws: true } } },
})

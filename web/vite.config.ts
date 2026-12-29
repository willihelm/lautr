import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig, type Plugin } from 'vite'

/** Svelte writes `:where(.svelte-x)`, and Safari 12 drops every rule with a selector it does not know. */
const plainSelectors: Plugin = {
	name: 'plain-selectors',
	generateBundle(_, bundle) {
		for (const f of Object.values(bundle)) {
			if (f.type === 'asset' && f.fileName.endsWith('.css')) f.source = f.source.toString().replace(/:where\((\.svelte-\w+)\)/g, '$1')
		}
	},
}

// npm run dev serves the page itself and passes /api on to the Rust server on port 8080
// (another one: LAUTR_SERVER=http://localhost:8099 npm run dev).
export default defineConfig({
	plugins: [svelte(), plainSelectors],
	// Old iPads stay at iOS 12. The rest of what they need is in src/old.ts.
	build: { target: 'safari12' },
	server: { host: true, proxy: { '/api': { target: process.env.LAUTR_SERVER ?? 'http://localhost:8080', ws: true } } },
})

import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

// npm run dev serves the page itself and passes /api on to the Rust server on port 8080
// (another one: MONMIX=http://localhost:8099 npm run dev).
export default defineConfig({
	plugins: [svelte()],
	build: { target: 'es2022' },
	server: { host: true, proxy: { '/api': { target: process.env.MONMIX ?? 'http://localhost:8080', ws: true } } },
})

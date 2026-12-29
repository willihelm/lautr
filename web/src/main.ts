import './old.ts'
import '@fontsource/barlow-semi-condensed/latin-400.css'
import '@fontsource/barlow-semi-condensed/latin-ext-400.css'
import '@fontsource/barlow-semi-condensed/latin-600.css'
import '@fontsource/barlow-semi-condensed/latin-ext-600.css'
import './app.css'
import { mount } from 'svelte'
import App from './App.svelte'
import { stayAtTop } from './lib/top.ts'

stayAtTop()

export default mount(App, { target: document.getElementById('app')! })

import { mount } from 'svelte'
import { getCurrentWindow } from '@tauri-apps/api/window'
import './app.css'
import App from './App.svelte'
import OutputWindow from './OutputWindow.svelte'

let isOutputWindow = false
try {
  isOutputWindow =
    getCurrentWindow().label === 'live-output' ||
    new URLSearchParams(window.location.search).get('output') === '1'
} catch {
  isOutputWindow =
    typeof window !== 'undefined' &&
    new URLSearchParams(window.location.search).get('output') === '1'
}

if (isOutputWindow) {
  document.documentElement.style.background = '#000'
  document.body.style.background = '#000'
}

const app = mount(isOutputWindow ? OutputWindow : App, {
  target: document.getElementById('app')!,
})

export default app

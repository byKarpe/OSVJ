import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [svelte()],
  server: {
    port: 5173,
    strictPort: true,
    watch: {
      // Evita recargas en bucle cuando Cargo recompila el backend Tauri.
      ignored: ['**/src-tauri/**'],
    },
  },
})

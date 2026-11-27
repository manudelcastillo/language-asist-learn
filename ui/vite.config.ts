import react from '@vitejs/plugin-react'
import { defineConfig } from 'vitest/config'

// https://vite.dev/config/
export default defineConfig({
  plugins: [react()],
  // Tauri espera el servidor de desarrollo en un puerto fijo.
  server: { port: 5173, strictPort: true },
  clearScreen: false,
  test: { environment: 'jsdom', setupFiles: ['./src/test/setup.ts'] },
})

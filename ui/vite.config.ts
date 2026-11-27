import react from '@vitejs/plugin-react'
import { defineConfig } from 'vitest/config'

// https://vite.dev/config/
export default defineConfig({
  plugins: [react()],
  // Tauri espera el servidor de desarrollo en un puerto fijo.
  server: { port: 5173, strictPort: true },
  clearScreen: false,
  // Dependencias en tres trozos para que ninguno pase del aviso de 500 kB
  // (el resaltado de sintaxis de <Markdown> es el más grande). Todo se sirve
  // en local: no cambia nada para la CSP.
  build: {
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [
            { name: 'highlight', test: /node_modules[\\/].*(highlight\.js|lowlight)[\\/]/ },
            {
              name: 'react',
              test: /node_modules[\\/].*(react|react-dom|react-router|scheduler)[\\/]/,
            },
            { name: 'vendor', test: /node_modules[\\/]/ },
          ],
        },
      },
    },
  },
  test: { environment: 'jsdom', setupFiles: ['./src/test/setup.ts'] },
})

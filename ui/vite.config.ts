import react from '@vitejs/plugin-react'
import { defineConfig } from 'vitest/config'

// https://vite.dev/config/
export default defineConfig({
  plugins: [react()],
  // Tauri espera el servidor de desarrollo en un puerto fijo.
  server: { port: 5173, strictPort: true },
  clearScreen: false,
  // Dependencias del arranque en tres trozos para que ninguno pase de 500 kB
  // (el resaltado de sintaxis de <Markdown> es el más grande). Todo se sirve
  // en local: no cambia nada para la CSP.
  build: {
    // Solo por Monaco (~3,2 MB minificado; el núcleo del editor solo ya son
    // ~2,8 MB), que va en su propio trozo y se carga bajo demanda al abrir un
    // editor. No se parte con `maxSize`: sus módulos tienen ciclos y, repartidos
    // en varios trozos, se evalúan en mal orden ("Class extends value
    // undefined"). Los trozos del arranque siguen por debajo de 500 kB.
    chunkSizeWarningLimit: 3500,
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [
            // El ayudante de los import dinámicos lo usa el arranque: si no,
            // acabaría dentro de Monaco (que también lo usa) y arrastraría
            // todo Monaco al arranque.
            { name: 'preload-helper', test: /vite[\\/]preload-helper/ },
            // Monaco y lo que solo usa él: fuera del arranque, se carga con
            // el import dinámico de `components/monaco.ts`.
            {
              name: 'monaco',
              test: /node_modules[\\/].*(monaco-editor|dompurify|marked|@vscode[\\/]diff)[\\/]/,
            },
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

// Comprueba el build: lo que carga el arranque (lo que nombra
// `dist/index.html` y lo que eso importa de forma estática) no pasa de
// 500 kB por trozo ni incluye Monaco, que solo se carga bajo demanda.
// `chunkSizeWarningLimit` está subido por Monaco; esta es la guarda del arranque.

import { readFileSync, statSync } from 'node:fs'
import { dirname, join, posix } from 'node:path'
import { fileURLToPath } from 'node:url'

const LIMIT_BYTES = 500 * 1000
const dist = join(dirname(fileURLToPath(import.meta.url)), '..', 'dist')

const html = readFileSync(join(dist, 'index.html'), 'utf8')
const referenced = [...html.matchAll(/(?:src|href)="\/(assets\/[^"]+\.(?:js|css))"/g)].map((m) => m[1])

// Importaciones estáticas entre trozos (`import ... from "./x.js"`, `import "./x.js"`),
// sin los `import("./x.js")` dinámicos.
const STATIC_IMPORT = /(?:\bfrom\s*|\bimport\s*)["'](\.\/[^"']+\.js)["']/g

const startup = new Set()
const queue = [...referenced]
while (queue.length > 0) {
  const file = queue.pop()
  if (startup.has(file)) continue
  startup.add(file)
  if (!file.endsWith('.js')) continue
  const code = readFileSync(join(dist, file), 'utf8')
  for (const [, spec] of code.matchAll(STATIC_IMPORT)) {
    queue.push(posix.join(posix.dirname(file), spec))
  }
}

const problems = []
for (const file of [...startup].sort()) {
  const size = statSync(join(dist, file)).size
  if (size > LIMIT_BYTES) problems.push(`${file}: ${(size / 1000).toFixed(1)} kB en el arranque (máximo 500 kB)`)
  if (/(^|\/)monaco-/.test(file)) problems.push(`${file}: Monaco no debe cargarse al arrancar`)
}

if (problems.length > 0) {
  console.error(`check-bundle: el arranque no cumple:\n  ${problems.join('\n  ')}`)
  process.exit(1)
}
console.log(`check-bundle: ${startup.size} archivos en el arranque, todos bajo 500 kB y sin Monaco`)

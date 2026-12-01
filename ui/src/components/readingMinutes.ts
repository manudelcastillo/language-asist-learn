const WORDS_PER_MINUTE = 200

/**
 * Minutos de lectura de un Markdown: palabras a 200 por minuto, sin contar
 * los bloques de código cercados (``` o ~~~), redondeado hacia arriba y con
 * mínimo 1.
 */
export function readingMinutes(markdown: string): number {
  let fence: string | null = null
  let words = 0
  for (const line of markdown.split('\n')) {
    const marker = /^\s*(`{3,}|~{3,})/.exec(line)?.[1]
    if (fence === null) {
      if (marker) {
        fence = marker[0]
        continue
      }
      words += line.split(/\s+/).filter(Boolean).length
    } else if (marker && marker[0] === fence) {
      fence = null
    }
  }
  return Math.max(1, Math.ceil(words / WORDS_PER_MINUTE))
}

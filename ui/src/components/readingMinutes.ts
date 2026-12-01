const WORDS_PER_MINUTE = 200

/**
 * Minutos de lectura de un Markdown: palabras a 200 por minuto, sin contar
 * los bloques de código cercados (``` o ~~~), redondeado hacia arriba y con
 * mínimo 1.
 */
export function readingMinutes(markdown: string): number {
  // Marcador de apertura del bloque cercado en curso, o null fuera de uno.
  let openingFence: string | null = null
  let words = 0
  for (const line of markdown.split('\n')) {
    if (openingFence === null) {
      const opening = /^\s*(`{3,}|~{3,})/.exec(line)?.[1]
      if (opening) openingFence = opening
      else words += line.split(/\s+/).filter(Boolean).length
    } else {
      // Cierra el mismo carácter, con al menos su longitud y nada detrás.
      const closing = /^\s*(`{3,}|~{3,})\s*$/.exec(line)?.[1]
      if (closing && closing[0] === openingFence[0] && closing.length >= openingFence.length) {
        openingFence = null
      }
    }
  }
  return Math.max(1, Math.ceil(words / WORDS_PER_MINUTE))
}

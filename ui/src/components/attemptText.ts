// Textos de un intento de "Ejecutar" o "Comprobar".

import type { Attempt } from '../api/types'

/** Milisegundos como segundos con un decimal en el idioma de la interfaz ("4,1"). */
export function formatSeconds(ms: number, language: string): string {
  return new Intl.NumberFormat(language, { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(
    ms / 1000,
  )
}

/** Hora del día de un instante RFC 3339 en el idioma de la interfaz. */
export function formatTime(iso: string, language: string): string {
  return new Intl.DateTimeFormat(language, { timeStyle: 'short' }).format(new Date(iso))
}

/** Clave de `exercise.output.*` del veredicto; "Ejecutar" no tiene veredicto, solo termina. */
export type Verdict = 'passed' | 'failed' | 'timedOut' | 'finished'

export function verdictOf(attempt: Attempt): Verdict {
  if (attempt.timedOut) return 'timedOut'
  if (attempt.kind === 'run') return 'finished'
  return attempt.passed ? 'passed' : 'failed'
}

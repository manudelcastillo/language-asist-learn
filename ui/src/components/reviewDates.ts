import type { Grade } from '../api/types'

// Copia de `crates/learn-core/src/review/schedule.rs`: cambiar las dos a la vez.
/** `INTERVALS_DAYS`: días hasta el próximo repaso tras subir a la caja 1 a 5. */
export const INTERVALS_DAYS = [1, 3, 7, 16, 35]
export const MAX_LEVEL = 5

/** Caja tras calificar con `grade` desde la caja `level` (`schedule`). */
export function nextLevel(level: number, grade: Grade): number {
  return grade === 'again' ? 0 : Math.min(level + (grade === 'easy' ? 2 : 1), MAX_LEVEL)
}

/**
 * Días hasta el próximo repaso tras calificar con `grade` desde la caja
 * `level`. En la app, solo para el rótulo: la programación la decide el core.
 */
export function daysAfter(level: number, grade: Grade): number {
  const next = nextLevel(level, grade)
  return next === 0 ? 1 : INTERVALS_DAYS[next - 1]
}

/** `YYYY-MM-DD` de la fecha local, `days` días después de hoy (como `dueOn`). */
export function localDate(days = 0): string {
  const d = new Date()
  d.setDate(d.getDate() + days)
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
}

/** Días de calendario (fecha local) de hoy a `dueOn`; 0 si toca hoy o ya pasó. */
export function daysUntil(dueOn: string): number {
  const [y, m, d] = dueOn.split('-').map(Number)
  const now = new Date()
  const due = Date.UTC(y, m - 1, d)
  const today = Date.UTC(now.getFullYear(), now.getMonth(), now.getDate())
  return Math.max(0, Math.round((due - today) / 86_400_000))
}

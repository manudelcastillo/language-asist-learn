import type { TFunction } from 'i18next'

/** Añade a un texto de confirmación cuántos ejercicios quedarán sin sección (nada si no hay ninguno). */
export function withLosingSection(message: string, count: number, t: TFunction): string {
  return count > 0 ? `${message} ${t('learning.exercises.willLoseSection', { count })}` : message
}

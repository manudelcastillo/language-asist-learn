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

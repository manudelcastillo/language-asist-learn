const UNITS = ['KB', 'MB', 'GB'] as const

/** Tamaño legible (KB, MB o GB, con un decimal) en el idioma `locale`. */
export function formatBytes(bytes: number, locale: string): string {
  let value = bytes / 1024
  let unit = 0
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024
    unit++
  }
  const number = new Intl.NumberFormat(locale, { minimumFractionDigits: 1, maximumFractionDigits: 1 })
  return `${number.format(value)} ${UNITS[unit]}`
}

/** Fecha y hora de un instante RFC 3339 en el idioma de la interfaz. */
export function formatDateTime(iso: string, language: string): string {
  return new Intl.DateTimeFormat(language, { dateStyle: 'long', timeStyle: 'short' }).format(
    new Date(iso),
  )
}

import { useEffect, useRef, useState } from 'react'
import { useApi } from '../api/ApiContext'
import type { ReviewSummary } from '../api/types'

const EVENT = 'lal:review-changed'

/** Avisa a la app de que los repasos han cambiado (para refrescar contadores). */
export function notifyReviewChanged(): void {
  window.dispatchEvent(new CustomEvent(EVENT))
}

/** Ejecuta `callback` cada vez que los repasos cambian, mientras el componente está montado. */
export function useReviewChanged(callback: () => void): void {
  const latest = useRef(callback)
  useEffect(() => {
    latest.current = callback
  })
  useEffect(() => {
    const listener = () => latest.current()
    window.addEventListener(EVENT, listener)
    return () => window.removeEventListener(EVENT, listener)
  }, [])
}

/**
 * Lo que toca hoy y las sugerencias pendientes, para los contadores. Se pide
 * al montar, cada vez que cambia `refreshKey` (p. ej. al navegar) y cuando
 * los repasos cambian; sin sondeo. `null` mientras llega, si falla o si no
 * está activo (`enabled = false`).
 */
export function useReviewSummary(enabled = true, refreshKey?: unknown): ReviewSummary | null {
  const api = useApi()
  const [summary, setSummary] = useState<ReviewSummary | null>(null)
  const [changes, setChanges] = useState(0)
  useReviewChanged(() => setChanges((n) => n + 1))

  useEffect(() => {
    if (!enabled) return
    let active = true
    api.reviewSummary().then(
      (next) => {
        if (active) setSummary(next)
      },
      // Un contador que no llega no merece un error en pantalla: simplemente no se muestra.
      () => {
        if (active) setSummary(null)
      },
    )
    return () => {
      active = false
    }
  }, [api, enabled, refreshKey, changes])

  return enabled ? summary : null
}

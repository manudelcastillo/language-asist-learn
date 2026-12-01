import { useEffect, useRef } from 'react'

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

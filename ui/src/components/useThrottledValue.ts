import { useEffect, useRef, useState } from 'react'

/**
 * `value`, pero cambiando como mucho una vez cada `intervalMs`: el primer
 * cambio tras una pausa se ve enseguida y, si siguen llegando, el último se
 * muestra al cumplirse el intervalo (nunca se pierde).
 */
export function useThrottledValue<T>(value: T, intervalMs: number): T {
  const [shown, setShown] = useState(value)
  const lastShownAt = useRef(0)

  useEffect(() => {
    if (Object.is(value, shown)) return
    const show = () => {
      lastShownAt.current = Date.now()
      setShown(value)
    }
    const wait = lastShownAt.current + intervalMs - Date.now()
    if (wait <= 0) {
      show()
      return
    }
    const timer = setTimeout(show, wait)
    return () => clearTimeout(timer)
  }, [value, shown, intervalMs])

  return shown
}

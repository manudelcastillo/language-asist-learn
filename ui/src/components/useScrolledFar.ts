import { useCallback, useEffect, useRef, useState } from 'react'

/** A partir de cuántos píxeles de desplazamiento una zona se considera "larga hacia abajo". */
export const SCROLLED_FAR_PX = 600

/** Las zonas con desplazamiento propio de la app llevan este atributo. */
const SCROLL_ROOT = '[data-scroll-root]'

/**
 * Sigue la última zona desplazable (`data-scroll-root`) que se ha movido.
 * La ventana en sí nunca se desplaza: así los elementos fijos de la
 * interfaz no dependen de la posición de scroll ni dan saltos.
 *
 * `far` es `true` mientras esa zona está más de `SCROLLED_FAR_PX` abajo;
 * `scrollToTop` la devuelve al principio.
 */
export function useScrolledFar(): { far: boolean; scrollToTop(): void } {
  const [far, setFar] = useState(false)
  const active = useRef<Element | null>(null)

  useEffect(() => {
    const onScroll = (event: Event) => {
      const target = event.target
      if (!(target instanceof Element) || !target.matches(SCROLL_ROOT)) return
      active.current = target
      setFar(target.scrollTop > SCROLLED_FAR_PX)
    }
    // `scroll` no burbujea: se escucha en captura para ver el de cualquier zona.
    document.addEventListener('scroll', onScroll, { capture: true, passive: true })
    return () => document.removeEventListener('scroll', onScroll, { capture: true })
  }, [])

  const scrollToTop = useCallback(() => {
    const zone = active.current
    if (!zone) return
    const smooth = !window.matchMedia('(prefers-reduced-motion: reduce)').matches
    if (typeof zone.scrollTo === 'function') {
      zone.scrollTo({ top: 0, behavior: smooth ? 'smooth' : 'auto' })
    } else {
      zone.scrollTop = 0
    }
  }, [])

  return { far, scrollToTop }
}

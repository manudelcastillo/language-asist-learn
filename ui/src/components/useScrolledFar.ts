import { useEffect, useState } from 'react'

/** A partir de cuántos píxeles de desplazamiento la página se considera "larga hacia abajo". */
export const SCROLLED_FAR_PX = 600

/** `true` mientras la ventana está desplazada más de `SCROLLED_FAR_PX` hacia abajo. */
export function useScrolledFar(): boolean {
  const [far, setFar] = useState(() => window.scrollY > SCROLLED_FAR_PX)

  useEffect(() => {
    const update = () => setFar(window.scrollY > SCROLLED_FAR_PX)
    update()
    window.addEventListener('scroll', update, { passive: true })
    return () => window.removeEventListener('scroll', update)
  }, [])

  return far
}

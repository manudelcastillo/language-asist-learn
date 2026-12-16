import { createContext, useContext, useEffect } from 'react'

/** Un tramo de las migas: con `to` es un enlace; el último es la página actual. */
export interface Crumb {
  label: string
  to?: string
}

export const SetCrumbs = createContext<(crumbs: Crumb[]) => void>(() => {})
export const Crumbs = createContext<Crumb[]>([])

/** La página dice dónde está (sin contar Inicio); al salir se quitan. */
export function useBreadcrumbs(crumbs: Crumb[]) {
  const set = useContext(SetCrumbs)
  // Por valor: un array nuevo en cada render no debe volver a lanzar el efecto.
  const key = JSON.stringify(crumbs)
  useEffect(() => {
    set(JSON.parse(key) as Crumb[])
    return () => set([])
  }, [set, key])
}

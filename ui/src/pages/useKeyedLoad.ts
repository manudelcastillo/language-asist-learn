import { useCallback, useEffect, useState } from 'react'
import { useApi } from '../api/ApiContext'
import { AppError, type ApiClient } from '../api/client'

export type Load<T> =
  | { status: 'loading' }
  | { status: 'notFound' }
  | { status: 'error'; error: unknown }
  | { status: 'ready'; data: T }

/**
 * Carga los datos de una página por su id (`key`). Al cambiar de id vuelve a
 * "cargando" y la respuesta del id anterior se descarta. `fetch` debe ser
 * estable (definida fuera del componente). Devuelve también `update`, que
 * solo cambia los datos si siguen siendo del id `forKey`: una respuesta
 * tardía de otro id se descarta.
 */
export function useKeyedLoad<T>(
  key: string,
  fetch: (api: ApiClient, key: string) => Promise<T>,
): [Load<T>, (forKey: string, change: (data: T) => T) => void] {
  const api = useApi()
  const [loaded, setLoaded] = useState<{ key: string; load: Load<T> } | null>(null)
  const load: Load<T> = loaded?.key === key ? loaded.load : { status: 'loading' }

  useEffect(() => {
    let cancelled = false
    fetch(api, key).then(
      (data) => {
        if (!cancelled) setLoaded({ key, load: { status: 'ready', data } })
      },
      (error: unknown) => {
        if (cancelled) return
        const notFound = AppError.from(error).kind === 'notFound'
        setLoaded({ key, load: notFound ? { status: 'notFound' } : { status: 'error', error } })
      },
    )
    return () => {
      cancelled = true
    }
  }, [api, key, fetch])

  const update = useCallback((forKey: string, change: (data: T) => T) => {
    setLoaded((current) =>
      current?.key === forKey && current.load.status === 'ready'
        ? { key: forKey, load: { status: 'ready', data: change(current.load.data) } }
        : current,
    )
  }, [])

  return [load, update]
}

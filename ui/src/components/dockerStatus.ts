// Estado de Docker compartido por las puertas (`<DockerGate>`) de una
// página: se comprueba una vez al montar el proveedor y otra cada vez que
// alguien pide "Volver a comprobar".

import {
  createContext,
  createElement,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from 'react'
import { useApi } from '../api/ApiContext'
import type { DockerReport } from '../api/types'

/**
 * `id` de la sección de Ajustes que explica cómo dejar Docker listo; el
 * enlace "Ver cómo arreglarlo" lleva a `/settings#<id>`.
 */
export const DOCKER_SETTINGS_SECTION = 'settings-exercises'

/** Lo que se sabe de Docker. */
export interface DockerReadiness {
  /** Docker responde y se puede usar. */
  ready: boolean
  /** Hay una comprobación en marcha (la primera o "Volver a comprobar"). */
  checking: boolean
  /**
   * El último estado conocido: `checking` hasta el primer resultado y
   * `unknown` si la comprobación falló (el error está en `error`).
   */
  state: DockerReport['state'] | 'checking' | 'unknown'
  /** El último informe recibido, con los comandos que lo arreglan. */
  report: DockerReport | null
  /** Por qué falló la última comprobación; `null` si no falló. */
  error: unknown
  /** Vuelve a pedir el estado (lo comparten todas las puertas del proveedor). */
  recheck(): void
}

const DockerContext = createContext<DockerReadiness | null>(null)

/**
 * Comprueba Docker al montar y comparte el resultado con las puertas y los
 * `useDockerReady` de dentro. Va en las páginas que lo necesitan (una
 * `<DockerGate>` sin proveedor encima monta el suyo).
 */
export function DockerStatusProvider({ children }: { children: ReactNode }) {
  const api = useApi()
  const [report, setReport] = useState<DockerReport | null>(null)
  const [error, setError] = useState<unknown>(null)
  const [checking, setChecking] = useState(true)
  // Cada "Volver a comprobar" lo sube y vuelve a pedir el estado; la
  // respuesta de una petición anterior se descarta.
  const [attempt, setAttempt] = useState(0)

  useEffect(() => {
    let current = true
    api.dockerStatus().then(
      (next) => {
        if (!current) return
        setReport(next)
        setError(null)
        setChecking(false)
      },
      (failure: unknown) => {
        if (!current) return
        setReport(null)
        setError(failure)
        setChecking(false)
      },
    )
    return () => {
      current = false
    }
  }, [api, attempt])

  const recheck = useCallback(() => {
    setChecking(true)
    setAttempt((n) => n + 1)
  }, [])

  const value = useMemo<DockerReadiness>(() => {
    const state = report?.state ?? (error === null ? 'checking' : 'unknown')
    return { ready: state === 'ready', checking, state, report, error, recheck }
  }, [report, error, checking, recheck])

  return createElement(DockerContext.Provider, { value }, children)
}

/** El estado de Docker del `DockerStatusProvider` (o `<DockerGate>`) más cercano. */
export function useDockerReady(): DockerReadiness {
  const value = useContext(DockerContext)
  if (!value) {
    throw new Error('useDockerReady debe usarse dentro de <DockerStatusProvider> o <DockerGate>')
  }
  return value
}

/** Como `useDockerReady`, pero `null` sin proveedor encima. */
export function useOptionalDockerReady(): DockerReadiness | null {
  return useContext(DockerContext)
}

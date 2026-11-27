import { createContext, useContext, type ReactNode } from 'react'
import type { ApiClient } from './client'

const ApiContext = createContext<ApiClient | null>(null)

/** Da acceso al `ApiClient` (real o falso) a todo el árbol. */
export function ApiProvider({ client, children }: { client: ApiClient; children: ReactNode }) {
  return <ApiContext.Provider value={client}>{children}</ApiContext.Provider>
}

// El hook va junto a su provider (fichero fijado por el plan); solo cuesta
// recarga completa en fast refresh.
// oxlint-disable-next-line react/only-export-components
export function useApi(): ApiClient {
  const client = useContext(ApiContext)
  if (!client) throw new Error('useApi debe usarse dentro de <ApiProvider>')
  return client
}

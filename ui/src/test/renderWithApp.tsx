import { render } from '@testing-library/react'
import { useState, type ReactElement, type ReactNode } from 'react'
import { Toaster } from 'sonner'
import { vi } from 'vitest'
import { ApiProvider } from '../api/ApiContext'
import type { FakeClient } from '../api/fakeClient'
import type { AppSettings, LearnerProfile } from '../api/types'
import { AppStateProvider } from '../appState'
import { OperationsProvider } from '../operations'

/**
 * Renderiza `ui` con el `ApiClient`, el almacén de operaciones (alimentado
 * por `client.emit`) y un estado de app real, cargado del cliente.
 * `setSettings` y `setProfile` son espías que además actualizan el
 * estado, para comprobar que los formularios avisan a la app tras guardar.
 */
export async function renderWithApp(ui: ReactElement, client: FakeClient) {
  const initialSettings = await client.getSettings()
  const initialProfile = await client.getProfile()
  const setSettings = vi.fn<(settings: AppSettings) => void>()
  const setProfile = vi.fn<(profile: LearnerProfile) => void>()

  function Providers({ children }: { children: ReactNode }) {
    const [settings, setSettingsState] = useState(initialSettings)
    const [profile, setProfileState] = useState(initialProfile)
    const state = {
      settings,
      profile,
      setSettings(next: AppSettings) {
        setSettings(next)
        setSettingsState(next)
      },
      setProfile(next: LearnerProfile) {
        setProfile(next)
        setProfileState(next)
      },
    }
    return (
      <ApiProvider client={client}>
        <AppStateProvider value={state}>
          <OperationsProvider>{children}</OperationsProvider>
          <Toaster />
        </AppStateProvider>
      </ApiProvider>
    )
  }

  const result = render(ui, { wrapper: Providers })
  return { ...result, setSettings, setProfile }
}

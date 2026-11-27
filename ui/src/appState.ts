import { createContext, useContext } from 'react'
import type { AppSettings, LearnerProfile } from './api/types'

/** Estado global cargado al arrancar. Las páginas lo leen y lo actualizan tras guardar. */
export interface AppState {
  settings: AppSettings
  /** `null` hasta completar el onboarding. */
  profile: LearnerProfile | null
  /** Llamar tras `saveSettings`: aplica el idioma de la interfaz. */
  setSettings(settings: AppSettings): void
  /** Llamar tras `saveProfile`: con perfil, la app sale del onboarding. */
  setProfile(profile: LearnerProfile): void
}

const AppStateContext = createContext<AppState | null>(null)

export const AppStateProvider = AppStateContext.Provider

export function useAppState(): AppState {
  const state = useContext(AppStateContext)
  if (!state) throw new Error('useAppState debe usarse dentro de <AppStateProvider>')
  return state
}

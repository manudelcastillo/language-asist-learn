import { Toaster } from 'sonner'
import { lazy, Suspense, useCallback, useEffect, useMemo, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { createHashRouter, Navigate, RouterProvider } from 'react-router'
import { useApi } from './api/ApiContext'
import type { AppSettings, LearnerProfile } from './api/types'
import { AppStateProvider, type AppState } from './appState'
import ErrorMessage from './components/ErrorMessage'
import Layout from './components/Layout'
import { useScrolledFar } from './components/useScrolledFar'
import { OperationsProvider } from './operations'
import Home from './pages/Home'
import ExercisePage from './pages/ExercisePage'
import LearningPage from './pages/LearningPage'
import LessonView from './pages/learning/LessonView'
import PracticeView from './pages/learning/PracticeView'
import NewLearning from './pages/NewLearning'
import Onboarding from './pages/Onboarding'
import RepoPage from './pages/RepoPage'
import ConceptsPage from './pages/ConceptsPage'
import ReviewPage from './pages/ReviewPage'
import Settings from './pages/Settings'

// Muestra de la guía de estilo: solo en desarrollo; el build de producción la descarta.
const StyleGuide = import.meta.env.DEV ? lazy(() => import('./pages/StyleGuide')) : null
const devRoutes = StyleGuide
  ? [
      {
        path: 'estilo',
        element: (
          <Suspense fallback={null}>
            <StyleGuide />
          </Suspense>
        ),
      },
    ]
  : []

const routes = [
  {
    path: '/',
    element: <Layout />,
    children: [
      { index: true, element: <Home /> },
      { path: 'onboarding', element: <Onboarding /> },
      { path: 'new', element: <NewLearning /> },
      { path: 'repos/:repoId', element: <RepoPage /> },
      {
        path: 'learnings/:learningId',
        element: <LearningPage />,
        children: [
          { index: true, element: <LessonView /> },
          { path: 'practice', element: <PracticeView /> },
        ],
      },
      { path: 'exercises/:exerciseId', element: <ExercisePage /> },
      { path: 'repaso', element: <ReviewPage /> },
      { path: 'repaso/conceptos', element: <ConceptsPage /> },
      { path: 'settings', element: <Settings /> },
      ...devRoutes,
      { path: '*', element: <Navigate to="/" replace /> },
    ],
  },
]

type LoadState =
  | { status: 'loading' }
  | { status: 'error'; error: unknown }
  | { status: 'ready'; settings: AppSettings; profile: LearnerProfile | null }

/** Carga ajustes y perfil, aplica el idioma y monta las rutas. */
export default function App() {
  const api = useApi()
  const { t, i18n } = useTranslation()
  const [load, setLoad] = useState<LoadState>({ status: 'loading' })

  useEffect(() => {
    let cancelled = false
    Promise.all([api.getSettings(), api.getProfile()]).then(
      async ([settings, profile]) => {
        await i18n.changeLanguage(settings.uiLanguage)
        if (!cancelled) setLoad({ status: 'ready', settings, profile })
      },
      (error: unknown) => {
        if (!cancelled) setLoad({ status: 'error', error })
      },
    )
    return () => {
      cancelled = true
    }
  }, [api, i18n])

  switch (load.status) {
    case 'loading':
      return <main className="app-main app-main--status">{t('app.loading')}</main>
    case 'error':
      return (
        <main className="app-main app-main--status">
          <ErrorMessage error={load.error} />
        </main>
      )
    case 'ready':
      return <LoadedApp initialSettings={load.settings} initialProfile={load.profile} />
  }
}

function LoadedApp({
  initialSettings,
  initialProfile,
}: {
  initialSettings: AppSettings
  initialProfile: LearnerProfile | null
}) {
  const { t, i18n } = useTranslation()
  const [settings, setSettingsState] = useState(initialSettings)
  const [profile, setProfile] = useState(initialProfile)
  // Un router por montaje: los tests montan la app varias veces.
  const [router] = useState(() => createHashRouter(routes))
  const { far: scrolledFar } = useScrolledFar()

  const setSettings = useCallback(
    (next: AppSettings) => {
      void i18n.changeLanguage(next.uiLanguage)
      setSettingsState(next)
    },
    [i18n],
  )

  const appState = useMemo<AppState>(
    () => ({ settings, profile, setSettings, setProfile }),
    [settings, profile, setSettings],
  )

  return (
    <AppStateProvider value={appState}>
      <OperationsProvider>
        <RouterProvider router={router} />
      </OperationsProvider>
      <Toaster
        position="bottom-right"
        // Con el botón de volver arriba a la vista, los avisos se pintan por encima de él.
        offset={scrolledFar ? { bottom: '5rem' } : undefined}
        theme="system"
        richColors
        closeButton
        containerAriaLabel={t('toast.region')}
        toastOptions={{ closeButtonAriaLabel: t('toast.close') }}
      />
    </AppStateProvider>
  )
}

import { Settings } from 'lucide-react'
import { useEffect, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import { Navigate, NavLink, Outlet, useLocation } from 'react-router'
import { useAppState } from '../appState'
import Breadcrumbs, { BreadcrumbsProvider } from './Breadcrumbs'
import { useReviewSummary } from './reviewEvents'
import ScrollToTop from './ScrollToTop'

/** El elemento al que apunta el hash de la URL; `null` si no hay, no existe o el hash está mal formado. */
function hashTarget(hash: string): HTMLElement | null {
  if (hash.length <= 1) return null
  try {
    return document.getElementById(decodeURIComponent(hash.slice(1)))
  } catch {
    return null
  }
}

/** Disposición de la página según la ruta. */
type PageKind = 'exercise' | 'learning' | 'document'

function pageKind(pathname: string): PageKind {
  if (pathname.startsWith('/exercises/')) return 'exercise'
  if (pathname.startsWith('/learnings/')) return 'learning'
  return 'document'
}

/**
 * Clases del marco según la página. Dos marcos: las pantallas de trabajo
 * (plan, práctica y ejercicio) ocupan toda la ventana con paneles que se
 * desplazan por su cuenta; las de documento (Inicio incluido) van en la
 * columna centrada de siempre.
 */
const FRAME: Record<PageKind, { scroll: string; main: string }> = {
  exercise: { scroll: 'app-scroll app-scroll--panes', main: 'app-main app-main--work' },
  learning: { scroll: 'app-scroll app-scroll--panes', main: 'app-main app-main--work' },
  document: { scroll: 'app-scroll', main: 'app-main' },
}

/** Marco de la app (cabecera + contenido). Sin perfil, todo lleva al onboarding. */
export default function Layout() {
  const { t } = useTranslation()
  const { profile } = useAppState()
  const { pathname, hash, key } = useLocation()

  // Cada página empieza arriba, salvo que la URL apunte a un elemento (por
  // ejemplo `/settings#settings-exercises`): entonces se muestra ese. Un
  // `key` nuevo con el mismo destino (pulsar de nuevo el enlace) también cuenta.
  const scrollRef = useRef<HTMLDivElement>(null)
  const lastPathname = useRef<string | null>(null)
  useEffect(() => {
    const root = scrollRef.current
    if (!root) return
    const changedPage = lastPathname.current !== pathname
    lastPathname.current = pathname
    const target = hashTarget(hash)
    if (target && root.contains(target)) target.scrollIntoView({ block: 'start' })
    else if (changedPage) root.scrollTop = 0
  }, [pathname, hash, key])

  // Pendientes de hoy: se vuelven a pedir al navegar (`key`) y al cambiar los repasos.
  const due = useReviewSummary(profile !== null, key)?.due ?? 0

  const frame = FRAME[pageKind(pathname)]

  if (!profile && pathname !== '/onboarding') {
    return <Navigate to="/onboarding" replace />
  }

  return (
    <BreadcrumbsProvider>
      <div className="app-shell">
        <header className="app-header">
          <Breadcrumbs />
          {profile && (
            <nav className="app-header__nav" aria-label={t('nav.main')}>
              <NavLink
                to="/repaso"
                className="app-header__review"
                aria-label={due > 0 ? t('nav.reviewDue', { count: due }) : undefined}
              >
                {t('nav.review')}
                {due > 0 && (
                  <span className="chip chip--recommended app-header__count" aria-hidden="true">
                    {due}
                  </span>
                )}
              </NavLink>
              <NavLink to="/settings" className="app-header__icon" aria-label={t('nav.settings')} title={t('nav.settings')}>
                <Settings size={18} strokeWidth={1.5} aria-hidden="true" />
              </NavLink>
            </nav>
          )}
        </header>
        {/* La ventana nunca se desplaza: lo hace esta zona (o, en el plan y el ejercicio, sus paneles). */}
        <div ref={scrollRef} className={frame.scroll} data-scroll-root>
          <main className={frame.main}>
            <Outlet />
          </main>
        </div>
        {/* Cada página empieza arriba: el botón se reinicia al cambiar de ruta. */}
        {/* En el ejercicio cada panel se desplaza por su cuenta y el botón taparía sus controles. */}
        {pageKind(pathname) !== 'exercise' && <ScrollToTop key={pathname} />}
      </div>
    </BreadcrumbsProvider>
  )
}

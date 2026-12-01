import { useEffect, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, Navigate, NavLink, Outlet, useLocation } from 'react-router'
import { useAppState } from '../appState'
import BrandMark from './BrandMark'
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
type PageKind = 'exercise' | 'learning' | 'home' | 'form'

function pageKind(pathname: string): PageKind {
  if (pathname.startsWith('/exercises/')) return 'exercise'
  if (pathname.startsWith('/learnings/')) return 'learning'
  if (pathname === '/') return 'home'
  return 'form'
}

/**
 * Clases del marco según la página. El plan lleva índice y contenido en dos
 * columnas con desplazamiento propio y necesita más ancho; el ejercicio
 * (explorador, editor y enunciado) ocupa además toda la ventana, con márgenes
 * estrechos (`app-shell--full`).
 */
const FRAME: Record<PageKind, { shell: string; scroll: string; main: string }> = {
  exercise: {
    shell: 'app-shell app-shell--full',
    scroll: 'app-scroll app-scroll--panes',
    main: 'app-main app-main--wide app-main--full',
  },
  learning: { shell: 'app-shell', scroll: 'app-scroll app-scroll--panes', main: 'app-main app-main--wide' },
  home: { shell: 'app-shell', scroll: 'app-scroll', main: 'app-main app-main--page' },
  form: { shell: 'app-shell', scroll: 'app-scroll', main: 'app-main' },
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
    <div className={frame.shell}>
      <header className="app-header">
        <Link to="/" className="app-header__name">
          <BrandMark />
          {t('app.name')}
        </Link>
        {profile && (
          <nav className="app-header__nav">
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
            <NavLink to="/settings">{t('nav.settings')}</NavLink>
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
  )
}

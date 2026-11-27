import { useEffect, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, Navigate, NavLink, Outlet, useLocation } from 'react-router'
import { useAppState } from '../appState'
import ScrollToTop from './ScrollToTop'

/** Marco de la app (cabecera + contenido). Sin perfil, todo lleva al onboarding. */
export default function Layout() {
  const { t } = useTranslation()
  const { profile } = useAppState()
  const { pathname } = useLocation()

  // Cada página empieza arriba: la zona desplazable es la misma para todas.
  const scrollRef = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (scrollRef.current) scrollRef.current.scrollTop = 0
  }, [pathname])

  // La página del plan (y la de un ejercicio) lleva índice y contenido en dos columnas: necesita más ancho.
  const wide = pathname.startsWith('/learnings/') || pathname.startsWith('/exercises/')

  if (!profile && pathname !== '/onboarding') {
    return <Navigate to="/onboarding" replace />
  }

  return (
    <div className="app-shell">
      <header className="app-header">
        <Link to="/" className="app-header__name">
          {t('app.name')}
        </Link>
        {profile && (
          <nav className="app-header__nav">
            <NavLink to="/settings">{t('nav.settings')}</NavLink>
          </nav>
        )}
      </header>
      {/* La ventana nunca se desplaza: lo hace esta zona (o, en el plan, sus dos paneles). */}
      <div ref={scrollRef}
        className={wide ? 'app-scroll app-scroll--panes' : 'app-scroll'}
        data-scroll-root
      >
        <main className={wide ? 'app-main app-main--wide' : 'app-main'}>
          <Outlet />
        </main>
      </div>
      {/* Cada página empieza arriba: el botón se reinicia al cambiar de ruta. */}
      <ScrollToTop key={pathname} />
    </div>
  )
}

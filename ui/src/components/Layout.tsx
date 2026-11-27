import { useTranslation } from 'react-i18next'
import { Link, Navigate, NavLink, Outlet, useLocation } from 'react-router'
import { useAppState } from '../appState'
import ScrollToTop from './ScrollToTop'

/** Marco de la app (cabecera + contenido). Sin perfil, todo lleva al onboarding. */
export default function Layout() {
  const { t } = useTranslation()
  const { profile } = useAppState()
  const { pathname } = useLocation()

  // La página del plan lleva índice y contenido en dos columnas: necesita más ancho.
  const wide = pathname.startsWith('/learnings/')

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
      <main className={wide ? 'app-main app-main--wide' : 'app-main'}>
        <Outlet />
      </main>
      <ScrollToTop />
    </div>
  )
}

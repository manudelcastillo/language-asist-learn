import { useTranslation } from 'react-i18next'
import { Link, Navigate, NavLink, Outlet, useLocation } from 'react-router'
import { useAppState } from '../appState'

/** Marco de la app (cabecera + contenido). Sin perfil, todo lleva al onboarding. */
export default function Layout() {
  const { t } = useTranslation()
  const { profile } = useAppState()
  const { pathname } = useLocation()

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
      <main className="app-main">
        <Outlet />
      </main>
    </div>
  )
}

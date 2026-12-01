import { useEffect, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, Navigate, NavLink, Outlet, useLocation } from 'react-router'
import { useAppState } from '../appState'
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

/** Modificadores de ancho de `app-main` según la ruta. */
function mainModifiers(pathname: string): string[] {
  if (pathname.startsWith('/exercises/')) return ['app-main--wide', 'app-main--full']
  if (pathname.startsWith('/learnings/')) return ['app-main--wide']
  if (pathname === '/') return ['app-main--page']
  return []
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

  // La página del plan lleva índice y contenido en dos columnas: necesita más ancho. La de
  // un ejercicio (explorador, editor y enunciado) ocupa todo el ancho de la ventana.
  const exercise = pathname.startsWith('/exercises/')
  const wide = pathname.startsWith('/learnings/') || exercise
  const mainClass = ['app-main', ...mainModifiers(pathname)].join(' ')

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
      {/* La ventana nunca se desplaza: lo hace esta zona (o, en el plan y el ejercicio, sus paneles). */}
      <div ref={scrollRef}
        className={wide ? 'app-scroll app-scroll--panes' : 'app-scroll'}
        data-scroll-root
      >
        <main className={mainClass}>
          <Outlet />
        </main>
      </div>
      {/* Cada página empieza arriba: el botón se reinicia al cambiar de ruta. */}
      <ScrollToTop key={pathname} />
    </div>
  )
}

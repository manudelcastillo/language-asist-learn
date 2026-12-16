import { useContext, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import BrandMark from './BrandMark'
import { Crumbs, SetCrumbs, type Crumb } from './breadcrumbsContext'

/** Guarda las migas que pone la página abierta; la cabecera las pinta. */
export function BreadcrumbsProvider({ children }: { children: ReactNode }) {
  const [crumbs, setCrumbs] = useState<Crumb[]>([])
  return (
    <SetCrumbs.Provider value={setCrumbs}>
      <Crumbs.Provider value={crumbs}>{children}</Crumbs.Provider>
    </SetCrumbs.Provider>
  )
}

/** "LIA › React › Componentes › Práctica": el nombre de la app lleva a Inicio. */
export default function Breadcrumbs() {
  const { t } = useTranslation()
  const crumbs = useContext(Crumbs)
  return (
    <nav className="breadcrumbs" aria-label={t('nav.breadcrumbs')}>
      <ol>
        <li>
          <Link to="/" className="app-header__name" aria-current={crumbs.length === 0 ? 'page' : undefined}>
            <BrandMark />
            {t('app.name')}
          </Link>
        </li>
        {crumbs.map((crumb, i) => {
          const last = i === crumbs.length - 1
          return (
            <li key={i}>
              {crumb.to && !last ? (
                <Link to={crumb.to}>{crumb.label}</Link>
              ) : (
                <span aria-current={last ? 'page' : undefined}>{crumb.label}</span>
              )}
            </li>
          )
        })}
      </ol>
    </nav>
  )
}

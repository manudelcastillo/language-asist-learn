import { useId } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { useReviewSummary } from './reviewEvents'

/**
 * "Repaso de hoy" en Inicio: cuántos conceptos tocan, con "Repasar", y las
 * sugerencias pendientes con enlace a Mis conceptos. Sin pendientes ni
 * sugerencias (o mientras llega el resumen) no se muestra.
 */
export default function ReviewHomeCard() {
  const { t } = useTranslation()
  const titleId = useId()
  const summary = useReviewSummary()
  if (!summary || (summary.due === 0 && summary.suggested === 0)) return null
  const { due, suggested } = summary

  return (
    <section className="card review-home" aria-labelledby={titleId}>
      <div className="review-home__text">
        <h2 id={titleId}>{t('review.home.title')}</h2>
        {due > 0 && <p>{t('review.home.due', { count: due })}</p>}
        {suggested > 0 && (
          <p>
            <Link to="/repaso/conceptos">{t('review.home.suggested', { count: suggested })}</Link>
          </p>
        )}
      </div>
      {due > 0 && (
        <Link to="/repaso" className="button button--primary button--large review-home__action">
          {t('review.home.action')}
        </Link>
      )}
    </section>
  )
}

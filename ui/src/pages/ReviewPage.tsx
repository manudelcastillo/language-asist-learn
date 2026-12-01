import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { useApi } from '../api/ApiContext'
import type { Concept } from '../api/types'
import ErrorMessage from '../components/ErrorMessage'
import ProgressBar from '../components/ProgressBar'
import ReviewCard from '../components/ReviewCard'

type Load =
  | { status: 'loading' }
  | { status: 'error'; error: unknown }
  | { status: 'ready'; concepts: Concept[] }

/** `YYYY-MM-DD` de mañana en la fecha local, como `dueOn`. */
function tomorrow(): string {
  const d = new Date()
  d.setDate(d.getDate() + 1)
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
}

/**
 * "Repaso de hoy" (`/repaso`): los conceptos que tocan, uno cada vez, con
 * "N de M" y barra de progreso. La lista se pide una vez al entrar y la
 * sesión avanza por ella: lo calificado (también con "Otra vez") no vuelve
 * a salir hasta otra sesión.
 */
export default function ReviewPage() {
  const { t } = useTranslation()
  const api = useApi()
  const [load, setLoad] = useState<Load>({ status: 'loading' })
  const [index, setIndex] = useState(0)
  // Fechas del próximo repaso de lo calificado en esta sesión.
  const [nextDates, setNextDates] = useState<string[]>([])

  useEffect(() => {
    let active = true
    api.dueConcepts().then(
      (concepts) => {
        if (active) setLoad({ status: 'ready', concepts })
      },
      (error: unknown) => {
        if (active) setLoad({ status: 'error', error })
      },
    )
    return () => {
      active = false
    }
  }, [api])

  const title = <h1>{t('review.session.title')}</h1>
  const conceptsLink = <Link to="/repaso/conceptos">{t('review.session.myConcepts')}</Link>

  if (load.status === 'loading') {
    return (
      <section>
        {title}
        <p className="hint">{t('app.loading')}</p>
      </section>
    )
  }
  if (load.status === 'error') {
    return (
      <section>
        {title}
        <ErrorMessage error={load.error} />
      </section>
    )
  }

  const { concepts } = load
  if (concepts.length === 0) {
    return (
      <section className="review-page">
        {title}
        <p className="lead">{t('review.session.empty')}</p>
        <p>{conceptsLink}</p>
      </section>
    )
  }

  if (index >= concepts.length) {
    const backTomorrow = nextDates.filter((date) => date === tomorrow()).length
    return (
      <section className="review-page">
        {title}
        <ProgressBar done={concepts.length} total={concepts.length} label={t('review.session.title')} />
        <p className="lead" role="status">
          {t('review.session.done')}
        </p>
        {backTomorrow > 0 && <p>{t('review.session.backTomorrow', { n: backTomorrow })}</p>}
        <p>{conceptsLink}</p>
      </section>
    )
  }

  const current = concepts[index]
  return (
    <section className="review-page">
      {title}
      <div className="review-page__progress">
        <p className="review-page__count">
          {t('review.session.position', { n: index + 1, total: concepts.length })}
        </p>
        <ProgressBar done={index} total={concepts.length} label={t('review.session.title')} />
      </div>
      <ReviewCard
        key={current.id}
        concept={current}
        onGraded={(graded) => {
          setNextDates((dates) => [...dates, graded.dueOn])
          setIndex((i) => i + 1)
        }}
        onSkip={() => setIndex((i) => i + 1)}
      />
    </section>
  )
}

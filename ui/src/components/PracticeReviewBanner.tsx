import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useNavigate } from 'react-router'
import { useApi } from '../api/ApiContext'
import type { Concept, ExerciseDetail } from '../api/types'
import { localDate } from './reviewDates'
import ReviewGradeButtons from './ReviewGradeButtons'

/**
 * Hay un "Comprobar" superado desde que empezó el repaso. Sin hora de inicio
 * (no se pulsó "Rehacer ejercicio") no cuenta ninguno.
 */
function passedSince(exercise: ExerciseDetail, startedAt: string | null): boolean {
  if (startedAt === null) return false
  const since = Date.parse(startedAt)
  return exercise.attempts.some(
    (a) => a.kind === 'check' && a.passed === true && Date.parse(a.createdAt) > since,
  )
}

/**
 * Aviso del modo repaso en la página del ejercicio (`?repaso=<conceptId>`):
 * "Repasando «nombre»" y las calificaciones. Con tests, Bien y Fácil esperan
 * a un "Comprobar" superado; solo de revisión, los tres desde el principio.
 * Calificar vuelve a `/repaso`. Solo aparece con un práctico activo de este
 * ejercicio que toca hoy o tiene un repaso empezado: tras calificar (y volver
 * con "atrás") ya no se puede calificar otra vez.
 */
export default function PracticeReviewBanner({
  conceptId,
  exercise,
}: {
  conceptId: string
  exercise: ExerciseDetail
}) {
  const { t } = useTranslation()
  const api = useApi()
  const navigate = useNavigate()
  const [concept, setConcept] = useState<Concept | null>(null)

  useEffect(() => {
    let active = true
    api.listConcepts().then(
      (all) => {
        if (active) setConcept(all.find((c) => c.id === conceptId) ?? null)
      },
      (error: unknown) => {
        // Sin la lista no hay aviso: el ejercicio sigue funcionando igual.
        console.error('no se pudo cargar el concepto del repaso', error)
      },
    )
    return () => {
      active = false
    }
  }, [api, conceptId])

  if (
    concept === null ||
    concept.status !== 'active' ||
    concept.kind !== 'practice' ||
    concept.exerciseId !== exercise.id ||
    (concept.dueOn > localDate() && concept.reviewStartedAt === null)
  ) {
    return null
  }

  const title = t('review.banner.title', { name: concept.name })
  const reviewOnly = exercise.kind === 'reviewOnly'
  const passed = reviewOnly ? undefined : passedSince(exercise, concept.reviewStartedAt)
  return (
    <section className="review-banner" aria-label={title}>
      <p className="review-banner__title">{title}</p>
      {passed === false && <p className="review-banner__hint">{t('review.banner.checkFirst')}</p>}
      <ReviewGradeButtons concept={concept} passed={passed} onGraded={() => void navigate('/repaso')} />
    </section>
  )
}

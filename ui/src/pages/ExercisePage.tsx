import { useCallback, useEffect, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, useParams, useSearchParams } from 'react-router'
import { useApi } from '../api/ApiContext'
import { AppError } from '../api/client'
import type { ExerciseDetail, LearningDetail } from '../api/types'
import { useBreadcrumbs } from '../components/breadcrumbsContext'
import ErrorMessage from '../components/ErrorMessage'
import ExerciseStatusChip, { DifficultyChip } from '../components/ExerciseStatusChip'
import PracticeReviewBanner from '../components/PracticeReviewBanner'
import ExercisePreparation from './ExercisePreparation'
import ExerciseWorkbench from './ExerciseWorkbench'

type Load =
  | { status: 'loading' }
  | { status: 'notFound' }
  | { status: 'error'; error: unknown }
  | { status: 'ready'; exercise: ExerciseDetail }

/**
 * Página de un ejercicio (`/exercises/:exerciseId`), a todo el ancho y alto
 * de la ventana: sin preparar, su preparación; preparado, los archivos, el
 * editor y el enunciado, cada zona con su propio desplazamiento.
 */
export default function ExercisePage() {
  const { t } = useTranslation()
  const api = useApi()
  const { exerciseId = '' } = useParams()
  // Con el ejercicio al que corresponde: al cambiar de ejercicio vuelve a "cargando".
  const [loaded, setLoaded] = useState<{ exerciseId: string; load: Load } | null>(null)
  const load: Load = loaded?.exerciseId === exerciseId ? loaded.load : { status: 'loading' }

  useEffect(() => {
    let cancelled = false
    api.getExercise(exerciseId).then(
      (exercise) => {
        if (!cancelled) setLoaded({ exerciseId, load: { status: 'ready', exercise } })
      },
      (error: unknown) => {
        if (cancelled) return
        const notFound = AppError.from(error).kind === 'notFound'
        setLoaded({ exerciseId, load: notFound ? { status: 'notFound' } : { status: 'error', error } })
      },
    )
    return () => {
      cancelled = true
    }
  }, [api, exerciseId])

  // Una respuesta tardía de otro ejercicio se descarta.
  const setExercise = useCallback((exercise: ExerciseDetail) => {
    setLoaded((current) =>
      current?.exerciseId === exercise.id ? { ...current, load: { status: 'ready', exercise } } : current,
    )
  }, [])

  switch (load.status) {
    case 'loading':
      return <p className="hint">{t('app.loading')}</p>
    case 'error':
      return <ErrorMessage error={load.error} />
    case 'notFound':
      return (
        <section>
          <h1>{t('exercise.notFound')}</h1>
          <Link to="/">{t('exercise.backHome')}</Link>
        </section>
      )
    case 'ready':
      return <LoadedExercise key={load.exercise.id} exercise={load.exercise} setExercise={setExercise} />
  }
}

function LoadedExercise({
  exercise,
  setExercise,
}: {
  exercise: ExerciseDetail
  setExercise(exercise: ExerciseDetail): void
}) {
  const { t } = useTranslation()
  const api = useApi()
  const [reloadError, setReloadError] = useState<unknown>(null)
  const plan = usePlan(exercise.learningId)
  const planGone = plan === 'gone'
  const prepared = exercise.status === 'ready' || exercise.status === 'passed'
  // Modo repaso: viene de "Rehacer ejercicio" en "Repaso de hoy".
  const [searchParams] = useSearchParams()
  const reviewConceptId = searchParams.get('repaso')

  const reload = useCallback(
    (): Promise<ExerciseDetail | null> =>
      api.getExercise(exercise.id).then(
        (fresh) => {
          setReloadError(null)
          setExercise(fresh)
          return fresh
        },
        (error: unknown) => {
          setReloadError(error)
          return null
        },
      ),
    [api, exercise.id, setExercise],
  )

  // Con sección, a su práctica; sin ella, a la lección del plan, donde se listan.
  const planPath =
    exercise.sectionId === null
      ? `/learnings/${exercise.learningId}`
      : `/learnings/${exercise.learningId}/practice?s=${exercise.sectionId}`

  const exitPath = planGone ? '/' : planPath

  // Plan › sección › Práctica › Ejercicio N (lo que se sepa del plan).
  const known = plan !== 'gone' && plan !== null ? plan : null
  const section = known?.sections.find((s) => s.id === exercise.sectionId)
  useBreadcrumbs([
    ...(known ? [{ label: known.technology, to: `/learnings/${known.id}` }] : []),
    ...(known && section
      ? [
          { label: section.title, to: `/learnings/${known.id}?s=${section.id}` },
          { label: t('nav.practice'), to: planPath },
        ]
      : []),
    { label: t('nav.exercise', { position: exercise.position }) },
  ])

  const header = (menu?: ReactNode) => (
    <header className="exercise-page__header">
      <div className="exercise-page__title">
        <h1>{t('exercise.heading', { position: exercise.position, title: exercise.title })}</h1>
        <DifficultyChip difficulty={exercise.difficulty} />
        <ExerciseStatusChip exercise={exercise} />
        {menu}
      </div>
      {reviewConceptId && <PracticeReviewBanner conceptId={reviewConceptId} exercise={exercise} />}
      {prepared && reloadError !== null && <ErrorMessage error={reloadError} />}
    </header>
  )

  return (
    <div className="exercise-page">
      {prepared ? (
        <ExerciseWorkbench exercise={exercise} onReload={reload} exitPath={exitPath} header={header} />
      ) : (
        <>
          {header()}
          <div className="exercise-page__prep" data-scroll-root>
            <ExercisePreparation
              exercise={exercise}
              onPrepared={() => void reload()}
              reloadError={reloadError}
            />
          </div>
        </>
      )}
    </div>
  )
}

/** El plan del ejercicio ya no existe (la vuelta lleva entonces a Inicio). */
function usePlan(learningId: string): LearningDetail | 'gone' | null {
  const api = useApi()
  const [plan, setPlan] = useState<LearningDetail | 'gone' | null>(null)
  useEffect(() => {
    let active = true
    api.getLearning(learningId).then(
      (detail) => {
        if (active) setPlan(detail)
      },
      (error: unknown) => {
        // Con otro error el enlace al plan sigue valiendo (sin nombres en las migas).
        if (active) setPlan(AppError.from(error).kind === 'notFound' ? 'gone' : null)
      },
    )
    return () => {
      active = false
    }
  }, [api, learningId])
  return plan
}

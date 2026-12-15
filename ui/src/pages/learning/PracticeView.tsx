import { useId, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, Navigate } from 'react-router'
import { toast } from 'sonner'
import { useApi } from '../../api/ApiContext'
import type { Exercise, Section } from '../../api/types'
import DockerGate from '../../components/DockerGate'
import ErrorMessage from '../../components/ErrorMessage'
import { AppError } from '../../api/client'
import { errorTitle } from '../../components/errorText'
import ExerciseStatusChip, { DifficultyChip } from '../../components/ExerciseStatusChip'
import PracticePanel from './PracticePanel'
import { usePlan } from './PlanContext'
import QuizPractice from './QuizPractice'
import { recommendedExercise } from './recommended'

/**
 * Vista de práctica del plan (`/learnings/:id/practice?s=<sección>`). Solo
 * tiene sentido con una sección con contenido ya generado: si no, lleva a su
 * lección.
 */
export default function PracticeView() {
  const { detail, selected, selectedIsExplicit, generation } = usePlan()
  const lessonPath = `/learnings/${detail.id}`

  if (!selected || !selectedIsExplicit) return <Navigate to={lessonPath} replace />
  const generating = generation.operation?.status === 'running' || generation.starting
  if (selected.content === null || generating) {
    return <Navigate to={`${lessonPath}?s=${selected.id}`} replace />
  }
  return <Practice key={selected.id} section={selected} />
}

/** Cabecera con el interruptor de ejercicios de código y el modo que toque. */
function Practice({ section }: { section: Section }) {
  const { t } = useTranslation()
  const api = useApi()
  const { detail, setDetail } = usePlan()
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<unknown>(null)
  const code = section.codeExercises

  // Solo guarda el interruptor: nunca lanza IA ni toca Docker.
  async function toggleCode() {
    setSaving(true)
    setError(null)
    try {
      setDetail(await api.setSectionCodeExercises(section.id, !code))
    } catch (e) {
      setError(e)
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="practice-view">
      <header className="practice-view__header">
        <h1>{t('practice.pageTitle', { section: section.title })}</h1>
        <p className="practice-view__subtitle">{t(code ? 'practice.pageSubtitle' : 'quiz.pageSubtitle')}</p>
        <div className="practice-view__bar">
          <Link to={`/learnings/${detail.id}?s=${section.id}`} className="practice-view__back">
            <span aria-hidden="true">← </span>
            {t('practice.backToLesson')}
          </Link>
          <button
            type="button"
            role="switch"
            aria-checked={code}
            className="switch"
            disabled={saving}
            onClick={() => void toggleCode()}
          >
            <span className="switch__track" aria-hidden="true" />
            {t('practice.codeExercises')}
          </button>
        </div>
        {error !== null && <ErrorMessage error={error} />}
      </header>
      {code ? <CodePractice section={section} /> : <QuizPractice section={section} />}
    </div>
  )
}

/**
 * Los ejercicios de la sección (el recomendado en grande y el resto en
 * rejilla) y el panel "Tu progreso". Proponer ejercicios espera a la IA: el
 * estado de la propuesta lo guarda la página del plan, así que sobrevive a
 * cambiar de vista o de sección y no se pide dos veces. Preparar un
 * ejercicio (con Docker) se hace en su página; sin Docker se avisa ya, para
 * no descubrirlo después de pagar los esquemas.
 */
function CodePractice({ section }: { section: Section }) {
  const { t } = useTranslation()
  const api = useApi()
  const { detail, planLocked, reload, isProposing, setProposing } = usePlan()
  const othersId = useId()
  // Error al proponer.
  const [error, setError] = useState<unknown>(null)

  const exercises = detail.exercises
    .filter((e) => e.sectionId === section.id)
    .sort((a, b) => a.position - b.position)
  const recommended = recommendedExercise(exercises)
  const others = exercises.filter((e) => e !== recommended)
  const proposing = isProposing(section.id)

  async function propose() {
    if (isProposing(section.id)) return
    const sectionId = section.id
    setProposing(sectionId, true)
    setError(null)
    try {
      await api.proposeExercises(sectionId)
    } catch (e) {
      setError(e)
      setProposing(sectionId, false)
      // Si ya se salió de la vista, el error de arriba se pierde: el aviso se ve siempre.
      const { kind, message } = AppError.from(e)
      toast.error(errorTitle(t, kind), { description: message || undefined })
      return
    }
    toast.success(t('practice.proposed'))
    // Sigue ocupado hasta tener los ejercicios nuevos en pantalla.
    reload(() => setProposing(sectionId, false))
  }

  /** "Practicar" (principal, sin ejercicios) u "Otros ejercicios" (tenue). */
  const proposeButton = (first: boolean) => (
    <DockerGate inline later={t('practice.dockerLater')}>
      <button
        type="button"
        className={first ? 'button--primary button--large' : 'button--quiet button--large'}
        disabled={planLocked || proposing}
        aria-busy={proposing}
        onClick={() => void propose()}
      >
        {proposing && <span className="spinner" aria-hidden="true" />}
        {proposing ? t('practice.preparing') : first ? t('practice.start') : t('practice.more')}
      </button>
    </DockerGate>
  )

  return (
      <div className="practice-view__body">
        <PracticePanel section={section} error={exercises.length > 0 ? error : null}>
          {exercises.length > 0 && proposeButton(false)}
        </PracticePanel>
        <div className="practice-view__exercises">
          {exercises.length === 0 ? (
            <div className="card practice-view__empty">
              <p>{t('practice.intro')}</p>
              {error !== null && <ErrorMessage error={error} />}
              {proposeButton(true)}
            </div>
          ) : (
            <>
              {recommended && <ExerciseCard exercise={recommended} recommended />}
              {others.length > 0 && (
                <div className="practice-view__others">
                  <h2 id={othersId}>{recommended ? t('practice.others') : t('practice.label')}</h2>
                  <ul className="card-grid practice-view__grid" aria-labelledby={othersId}>
                    {others.map((exercise) => (
                      <li key={exercise.id}>
                        <ExerciseCard exercise={exercise} />
                      </li>
                    ))}
                  </ul>
                </div>
              )}
            </>
          )}
        </div>

      </div>
  )
}

/**
 * Tarjeta de un ejercicio: toda ella lleva a su página (el enlace del título
 * se extiende sobre la tarjeta, así el nombre accesible es solo el título).
 */
function ExerciseCard({ exercise, recommended = false }: { exercise: Exercise; recommended?: boolean }) {
  const { t } = useTranslation()
  const Title = recommended ? 'h2' : 'h3'
  return (
    <article className={recommended ? 'card exercise-card exercise-card--recommended' : 'card card--compact exercise-card'}>
      <Title className="exercise-card__title">
        <Link to={`/exercises/${exercise.id}`} className="exercise-card__link">
          {exercise.title}
        </Link>
      </Title>
      {recommended && <p className="exercise-card__goal">{exercise.goal}</p>}
      <div className="exercise-card__chips">
        <DifficultyChip difficulty={exercise.difficulty} />
        {recommended && <span className="chip chip--recommended">{t('practice.recommended')}</span>}
        <ExerciseStatusChip exercise={exercise} />
      </div>
      {exercise.status === 'failed' && exercise.note && <p className="exercise-card__note">{exercise.note}</p>}
    </article>
  )
}

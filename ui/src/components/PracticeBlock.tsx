import { useId, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { toast } from 'sonner'
import { useApi } from '../api/ApiContext'
import type { Exercise, Section } from '../api/types'
import DockerGate from './DockerGate'
import ErrorMessage from './ErrorMessage'
import ExerciseStatusChip, { DifficultyChip } from './ExerciseStatusChip'

interface Props {
  section: Section
  /** Los ejercicios de esta sección, por posición. */
  exercises: Exercise[]
  /** No se puede pedir nada (se explora el repo o se regenera el plan). */
  locked: boolean
  /** Se están (re)generando el contenido de la sección: no se ofrece nada. */
  generating?: boolean
  /** Hay una propuesta en curso para esta sección (la lleva la página: sobrevive al cambiar de sección). */
  proposing: boolean
  onProposingChange(active: boolean): void
  /** Se han propuesto ejercicios: hay que volver a leer el plan. */
  onChange(): void
}

/**
 * Práctica de una sección con contenido: sus ejercicios (enlazados a su
 * página) y "Practicar" / "Otros ejercicios", que esperan a la IA. Preparar
 * un ejercicio (con Docker) se hace en su página, no aquí; sin Docker se
 * avisa ya, para no descubrirlo después de pagar los esquemas.
 */
export default function PracticeBlock({
  section,
  exercises,
  locked,
  generating = false,
  proposing,
  onProposingChange,
  onChange,
}: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const titleId = useId()
  const [error, setError] = useState<unknown>(null)

  if (section.content === null || generating) return null

  async function propose() {
    onProposingChange(true)
    setError(null)
    try {
      await api.proposeExercises(section.id)
      toast.success(t('practice.proposed'))
      onChange()
    } catch (e) {
      setError(e)
    } finally {
      onProposingChange(false)
    }
  }

  return (
    <section className="panel practice" aria-labelledby={titleId}>
      <h3 id={titleId}>{t('practice.title')}</h3>
      {exercises.length === 0 && <p className="hint">{t('practice.intro')}</p>}
      {exercises.length > 0 && (
        <ul className="exercise-list" aria-label={t('practice.label')}>
          {exercises.map((exercise) => (
            <li key={exercise.id} className="exercise-list__item">
              <div className="exercise-list__head">
                <Link to={`/exercises/${exercise.id}`}>{exercise.title}</Link>
                <DifficultyChip difficulty={exercise.difficulty} />
                <ExerciseStatusChip exercise={exercise} />
              </div>
              <p className="exercise-list__goal">{exercise.goal}</p>
              {exercise.status === 'failed' && exercise.note && (
                <p className="exercise-list__note hint">{exercise.note}</p>
              )}
            </li>
          ))}
        </ul>
      )}
      {error !== null && <ErrorMessage error={error} />}
      <DockerGate inline later={t('practice.dockerLater')}>
        <div className="actions">
          <button
            type="button"
            className={exercises.length === 0 ? 'button--primary' : undefined}
            disabled={locked || proposing}
            aria-busy={proposing}
            onClick={() => void propose()}
          >
            {proposing && <span className="spinner" aria-hidden="true" />}
            {proposing
              ? t('practice.preparing')
              : exercises.length === 0
                ? t('practice.start')
                : t('practice.more')}
          </button>
        </div>
      </DockerGate>
    </section>
  )
}

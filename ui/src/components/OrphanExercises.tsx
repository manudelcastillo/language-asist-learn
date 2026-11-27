import { useId, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { toast } from 'sonner'
import { useApi } from '../api/ApiContext'
import type { Exercise } from '../api/types'
import ConfirmButton from './ConfirmButton'
import ErrorMessage from './ErrorMessage'
import ExerciseStatusChip from './ExerciseStatusChip'

interface Props {
  /** Los ejercicios del plan que ya no tienen sección. */
  exercises: Exercise[]
  /** Se ha borrado alguno: hay que volver a leer el plan. */
  onChange(): void
}

/** "Ejercicios de secciones anteriores": con enlace, estado y "Borrar" (la carpeta de archivos se conserva). */
export default function OrphanExercises({ exercises, onChange }: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const titleId = useId()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>(null)

  if (exercises.length === 0) return null

  async function remove(exercise: Exercise) {
    setBusy(true)
    setError(null)
    try {
      await api.deleteExercise(exercise.id)
      toast.success(t('practice.orphans.deleted'))
      onChange()
    } catch (e) {
      setError(e)
    } finally {
      setBusy(false)
    }
  }

  return (
    <section className="panel practice" aria-labelledby={titleId}>
      <h2 id={titleId}>{t('practice.orphans.title')}</h2>
      <p className="hint">{t('practice.orphans.intro')}</p>
      {error !== null && <ErrorMessage error={error} />}
      <ul className="exercise-list">
        {exercises.map((exercise) => (
          <li key={exercise.id} className="exercise-list__item">
            <div className="exercise-list__head">
              <Link to={`/exercises/${exercise.id}`}>{exercise.title}</Link>
              <ExerciseStatusChip exercise={exercise} />
              <ConfirmButton
                label={t('practice.orphans.delete')}
                message={
                  exercise.workspacePath
                    ? t('practice.orphans.deleteConfirmPath', { path: exercise.workspacePath })
                    : t('practice.orphans.deleteConfirm')
                }
                disabled={busy}
                onConfirm={() => void remove(exercise)}
              />
            </div>
          </li>
        ))}
      </ul>
    </section>
  )
}

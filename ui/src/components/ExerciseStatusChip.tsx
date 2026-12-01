import { useTranslation } from 'react-i18next'
import type { Difficulty, Exercise } from '../api/types'
import { useOperation } from '../operations'

type StatusKey = 'outlined' | 'preparing' | 'ready' | 'passed' | 'reviewOnly' | 'failed'

/** El estado que se muestra: una preparación en curso o `reviewOnly` pasan por delante. */
function statusKey(exercise: Exercise, preparing: boolean): StatusKey {
  if (preparing) return 'preparing'
  if (exercise.status === 'ready' && exercise.kind === 'reviewOnly') return 'reviewOnly'
  return exercise.status
}

/** Estado de un ejercicio en forma de pastilla; "Preparando…" sale de la operación `prepare` en curso. */
export default function ExerciseStatusChip({ exercise }: { exercise: Exercise }) {
  const { t } = useTranslation()
  const prepare = useOperation({ kind: 'prepare', exerciseId: exercise.id })
  const preparing = prepare?.status === 'running'
  const key = statusKey(exercise, preparing)
  return (
    <span className={`chip chip--${key}`}>
      {preparing && <span className="spinner" aria-hidden="true" />}
      {t(`practice.status.${key}`)}
    </span>
  )
}

/** Dificultad de un ejercicio en forma de pastilla. */
export function DifficultyChip({ difficulty }: { difficulty: Difficulty }) {
  const { t } = useTranslation()
  return <span className={`chip chip--${difficulty}`}>{t(`practice.difficulty.${difficulty}`)}</span>
}

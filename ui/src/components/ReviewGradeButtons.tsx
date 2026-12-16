import { useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useApi } from '../api/ApiContext'
import type { Concept, Grade } from '../api/types'
import ErrorMessage from './ErrorMessage'
import { daysAfter } from './reviewDates'
import { notifyReviewChanged } from './reviewEvents'

const GRADES: Grade[] = ['again', 'good', 'easy']

interface Props {
  concept: Concept
  /** Tras calificar, con el concepto ya reprogramado. */
  onGraded(concept: Concept): void
  /** Deshabilita los tres (p. ej. mientras otra acción está en curso). */
  busy?: boolean
  /**
   * Repaso práctico con tests: `false` hasta un "Comprobar" superado (solo
   * queda Otra vez); `true` lo resalta. Sin indicar, los tres activos.
   */
  passed?: boolean
}

/**
 * Otra vez / Bien / Fácil, cada uno con cuándo vuelve el concepto
 * ("mañana", "en 3 días"…). Califica una sola vez aunque se pulse dos y
 * avisa del cambio a la app.
 */
export default function ReviewGradeButtons({ concept, onGraded, busy = false, passed }: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const [grading, setGrading] = useState(false)
  const [error, setError] = useState<unknown>(null)
  // El estado tarda un render: el doble clic se corta aquí.
  const inFlight = useRef(false)

  const grade = (value: Grade) => {
    if (inFlight.current) return
    inFlight.current = true
    setGrading(true)
    setError(null)
    api.gradeConcept(concept.id, value).then(
      (updated) => {
        notifyReviewChanged()
        // Sigue deshabilitado: quien lo usa pasa al siguiente o sale.
        onGraded(updated)
      },
      (failure: unknown) => {
        inFlight.current = false
        setGrading(false)
        setError(failure)
      },
    )
  }

  return (
    <div className="review-grade">
      <div role="group" aria-label={t('review.grade.label')} className="actions">
        {GRADES.map((value) => {
          const days = daysAfter(concept.level, value)
          const needsPass = value !== 'again' && passed === false
          const primary = value === 'good' && passed !== false
          return (
            <button
              key={value}
              type="button"
              className={`review-grade__button${primary ? ' button--primary' : ''}`}
              disabled={busy || grading || needsPass}
              onClick={() => grade(value)}
            >
              <span>{t(`review.grade.${value}`)}</span>
              <span className="review-grade__when">
                {days === 1 ? t('review.grade.tomorrow') : t('review.grade.inDays', { n: days })}
              </span>
            </button>
          )
        })}
      </div>
      {error !== null && <ErrorMessage error={error} />}
    </div>
  )
}

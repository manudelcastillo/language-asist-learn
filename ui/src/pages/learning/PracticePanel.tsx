import { useId, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import type { Section } from '../../api/types'
import ErrorMessage from '../../components/ErrorMessage'
import ProgressBar from '../../components/ProgressBar'
import { usePlan } from './PlanContext'
import { useToggleDone } from './useToggleDone'

/**
 * Franja "Tu progreso" de la práctica (código o preguntas), encima del contenido. `children` es la
 * acción propia de cada modo ("Pedir más ejercicios", "Nueva ronda") y `error`
 * su fallo, si lo hay.
 */
export default function PracticePanel({
  section,
  error = null,
  children,
}: {
  section: Section
  error?: unknown
  children?: ReactNode
}) {
  const { t } = useTranslation()
  const { detail, setDetail, next, regenerating } = usePlan()
  const progressId = useId()
  const toggleDone = useToggleDone(section, setDetail)
  const sections = detail.sections
  const done = sections.filter((s) => s.done).length

  return (
    <aside className="card card--compact practice-progress" aria-labelledby={progressId}>
      <div className="practice-progress__summary">
        <h2 id={progressId}>{t('practice.progress.title')}</h2>
        <p className="practice-progress__count">{t('practice.progress.count', { done, total: sections.length })}</p>
        <ProgressBar
          done={done}
          total={sections.length}
          label={t('home.learnings.progress', { technology: detail.technology })}
        />
      </div>
      {toggleDone.error !== null && <ErrorMessage error={toggleDone.error} />}
      {error !== null && <ErrorMessage error={error} />}
      <div className="practice-progress__actions">
        {next && (
          <Link to={`/learnings/${detail.id}?s=${next.id}`} className="button button--primary button--large">
            {t('learning.section.next')}
          </Link>
        )}
        <button
          type="button"
          className="button--large"
          disabled={regenerating || toggleDone.busy}
          onClick={toggleDone.toggle}
        >
          {section.done ? t('learning.section.markPending') : t('learning.section.markDone')}
        </button>
        {children}
      </div>
    </aside>
  )
}

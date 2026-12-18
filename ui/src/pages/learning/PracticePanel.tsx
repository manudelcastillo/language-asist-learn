import { ICON } from '../../components/icon'
import { ArrowRight, Check, Undo2 } from 'lucide-react'
import { useId, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import type { Section } from '../../api/types'
import ErrorMessage from '../../components/ErrorMessage'
import ProgressBar from '../../components/ProgressBar'
import { usePlan } from './PlanContext'
import { useToggleDone } from './useToggleDone'
import StableLabel from '../../components/StableLabel'

/**
 * Panel "Tu progreso" de la práctica (código o preguntas), en la barra lateral
 * del plan, donde en la lección va el índice. `children` es la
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
  const { detail, setDetail, next, regenerating, sideSlot } = usePlan()
  const progressId = useId()
  const toggleDone = useToggleDone(section, setDetail)
  const sections = detail.sections
  const done = sections.filter((s) => s.done).length

  const panel = (
    <aside className="card practice-progress" aria-labelledby={progressId}>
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
            <ArrowRight {...ICON} />
          </Link>
        )}
        <button
          type="button"
          className="button--large"
          disabled={regenerating || toggleDone.busy}
          onClick={toggleDone.toggle}
        >
          {section.done ? <Undo2 {...ICON} /> : <Check {...ICON} />}
          <StableLabel
            shown={t(section.done ? 'learning.section.markPending' : 'learning.section.markDone')}
            labels={[t('learning.section.markPending'), t('learning.section.markDone')]}
          />
        </button>
        {children}
      </div>
    </aside>
  )
  // Sin hueco (aún sin montar, o fuera de la página del plan) se pinta en su sitio.
  return sideSlot ? createPortal(panel, sideSlot) : panel
}

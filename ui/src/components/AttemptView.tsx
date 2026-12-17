import { Check, Dot, Timer, X, type LucideIcon } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import type { Attempt } from '../api/types'
import { formatSeconds, formatTime, verdictOf, type Verdict } from './attemptText'

const MARKS: Record<Verdict, LucideIcon> = { passed: Check, failed: X, timedOut: Timer, finished: Dot }

/**
 * Un intento de "Ejecutar" o "Comprobar": el veredicto con su duración y la
 * salida en monoespaciado, con su propio desplazamiento y seleccionable.
 */
export default function AttemptView({ attempt }: { attempt: Attempt }) {
  const { t, i18n } = useTranslation()
  const verdict = verdictOf(attempt)
  const Mark = MARKS[verdict]
  return (
    <div className="attempt">
      <p className={`attempt__verdict attempt__verdict--${verdict}`}>
        <Mark className="attempt__mark" size={16} strokeWidth={2} aria-hidden="true" />
        <span>{t(`exercise.output.${verdict}`, { code: attempt.exitCode ?? '—' })}</span>
        <span className="attempt__meta">
          {' · '}
          {t('exercise.output.duration', { seconds: formatSeconds(attempt.durationMs, i18n.language) })}
          {' · '}
          {formatTime(attempt.createdAt, i18n.language)}
        </span>
      </p>
      {attempt.output === '' ? (
        <p className="hint">{t('exercise.output.noOutput')}</p>
      ) : (
        <pre
          className="attempt__output"
          aria-label={t('exercise.output.outputLabel')}
          tabIndex={0}
          data-scroll-root
        >
          {attempt.output}
        </pre>
      )}
    </div>
  )
}

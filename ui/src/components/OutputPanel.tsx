import { ICON } from './icon'
import { ChevronDown, ChevronRight, FlaskConical, Hammer, MessageSquareText, Play } from 'lucide-react'
import { useEffect, useId, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'
import { useApi } from '../api/ApiContext'
import type { Attempt, ExerciseDetail, Operation } from '../api/types'
import { useExerciseAction, type ExerciseAction } from '../pages/useExerciseAction'
import AttemptView from './AttemptView'
import DockerGate from './DockerGate'
import ErrorMessage from './ErrorMessage'
import { formatSeconds, formatTime, verdictOf } from './attemptText'

interface Props {
  exercise: ExerciseDetail
  /** Guarda lo pendiente; devuelve lo que no se ha podido guardar. */
  save(): Promise<string[]>
  /** Recarga el ejercicio; `null` si no se ha podido. */
  onReload(): Promise<ExerciseDetail | null>
  /** "Reconstruir entorno" (compartido con el menú "Más"). */
  rebuild: ExerciseAction
  onRequestReview(): void
  reviewBusy: boolean
  /** "Ejecutar" o "Comprobar" pasan a estar (o dejan de estar) pedidos y aún sin operación. */
  onStartingChange?(starting: boolean): void
}

/**
 * Franja bajo el editor: "Ejecutar", "Comprobar" y "Pedir revisión", lo que
 * se está ejecutando, el resultado del último intento y el historial. Se
 * pliega a una sola barra.
 */
export default function OutputPanel({
  exercise,
  save,
  onReload,
  rebuild,
  onRequestReview,
  reviewBusy,
  onStartingChange,
}: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const [expanded, setExpanded] = useState(true)
  const [selectedId, setSelectedId] = useState<string | null>(null)

  function onFinished(operation: Operation) {
    void onReload().then((fresh) => {
      if (operation.status !== 'done') return
      setSelectedId(null)
      const newest = fresh?.attempts[0]
      if (operation.kind === 'check' && newest?.kind === 'check' && newest.passed) {
        toast.success(t('exercise.output.passedToast'))
      }
    })
  }
  const run = useExerciseAction({ exerciseId: exercise.id, kind: 'run', save, onFinished })
  const check = useExerciseAction({ exerciseId: exercise.id, kind: 'check', save, onFinished })
  const tested = exercise.kind === 'tested'
  const startingPractice = run.starting || check.starting
  useEffect(() => {
    onStartingChange?.(startingPractice)
  }, [startingPractice, onStartingChange])
  const actions = [run, check, rebuild]
  const busy = actions.some((a) => a.busy) || !run.loaded
  const current = actions.find((a) => a.running)
  const unsaved = run.unsaved.length > 0 ? run.unsaved : check.unsaved
  const shown = exercise.attempts.find((a) => a.id === selectedId) ?? exercise.attempts[0]

  function actionButton(action: ExerciseAction, label: string, icon: ReactNode, call: () => Promise<string>, ready: boolean) {
    return (
      <button
        type="button"
        disabled={!ready || busy}
        aria-busy={action.busy}
        onClick={() => void action.start(call)}
      >
        {action.busy ? <span className="spinner" aria-hidden="true" /> : icon}
        {label}
      </button>
    )
  }

  return (
    <section className="exercise-editor__output output-panel" aria-label={t('exercise.output.label')}>
      <div className="output-panel__bar">
        <button
          type="button"
          className="output-panel__toggle"
          aria-expanded={expanded}
          onClick={() => setExpanded((open) => !open)}
        >
          {expanded ? <ChevronDown {...ICON} /> : <ChevronRight {...ICON} />}
          {t('exercise.output.label')}
        </button>
        {tested && (
          <div className="output-panel__actions">
            <DockerGate inline>
              {(docker) =>
                !exercise.envReady ? (
                  <>
                    <span className="output-panel__note">{t('exercise.output.envMissing')}</span>
                    {actionButton(rebuild, t('exercise.output.rebuild'), <Hammer {...ICON} />, () => api.startRebuild(exercise.id), docker.ready)}
                  </>
                ) : (
                  <>
                    {exercise.canRun &&
                      actionButton(run, t('exercise.output.run'), <Play {...ICON} />, () => api.startRun(exercise.id), docker.ready)}
                    {actionButton(check, t('exercise.output.check'), <FlaskConical {...ICON} />, () => api.startCheck(exercise.id), docker.ready)}
                  </>
                )
              }
            </DockerGate>
            {current && (
              <button type="button" disabled={current.cancelling} onClick={current.cancel}>
                {t('operation.cancel')}
              </button>
            )}
          </div>
        )}
        <button
          type="button"
          className={exercise.status === 'passed' ? 'button--primary' : undefined}
          disabled={reviewBusy}
          onClick={onRequestReview}
        >
          <MessageSquareText {...ICON} />
          {t('exercise.output.review')}
        </button>
      </div>
      {expanded && (
        <div className="output-panel__body" data-scroll-root>
          {unsaved.length > 0 && (
            <p role="alert" className="error-message">
              {t('exercise.unsaved', { files: unsaved.join(', ') })}
            </p>
          )}
          {actions.map(
            // Lista fija (ejecutar, comprobar, reconstruir): la posición sirve de clave.
            (action, index) => action.error !== null && <ErrorMessage key={index} error={action.error} />,
          )}
          {current?.operation && <RunningStatus operation={current.operation} />}
          {shown ? (
            <AttemptView attempt={shown} />
          ) : (
            !current && <p className="hint">{t(tested ? 'exercise.output.empty' : 'exercise.output.emptyReviewOnly')}</p>
          )}
          {exercise.attempts.length > 1 && (
            <History
              attempts={exercise.attempts.slice(1)}
              selectedId={shown?.id ?? null}
              onSelect={setSelectedId}
            />
          )}
        </div>
      )}
    </section>
  )
}

/** Lo que se está ejecutando, comprobando o reconstruyendo (con su fase). */
function RunningStatus({ operation }: { operation: Operation }) {
  const { t } = useTranslation()
  const text =
    operation.kind !== 'prepare'
      ? t(`operation.running.${operation.kind}`)
      : operation.stage === null
        ? t('exercise.stage.starting')
        : operation.stage === 'pullingImage' && operation.percent !== null
          ? t('exercise.stage.pullingImagePercent', { percent: Math.round(operation.percent) })
          : t(`exercise.stage.${operation.stage}`)
  return (
    <p role="status" className="output-panel__running">
      <span className="spinner" aria-hidden="true" />
      {text}
    </p>
  )
}

/** Intentos anteriores, plegados; elegir uno muestra su salida. */
function History({
  attempts,
  selectedId,
  onSelect,
}: {
  attempts: Attempt[]
  selectedId: string | null
  onSelect(id: string): void
}) {
  const { t, i18n } = useTranslation()
  const [open, setOpen] = useState(false)
  const listId = useId()
  const label = t('exercise.output.history', { count: attempts.length })
  return (
    <div className="output-panel__history">
      <button type="button" aria-expanded={open} aria-controls={listId} onClick={() => setOpen((o) => !o)}>
        {open ? <ChevronDown {...ICON} /> : <ChevronRight {...ICON} />}
        {label}
      </button>
      {open && (
        <ul id={listId} aria-label={label} className="output-panel__attempts">
          {attempts.map((attempt) => (
            <li key={attempt.id}>
              <button type="button" aria-pressed={attempt.id === selectedId} onClick={() => onSelect(attempt.id)}>
                {t(`exercise.output.kind.${attempt.kind}`)}
                {' · '}
                {t(`exercise.output.${verdictOf(attempt)}`, { code: attempt.exitCode ?? '—' })}
                {' · '}
                {formatTime(attempt.createdAt, i18n.language)}
                {' · '}
                {t('exercise.output.duration', { seconds: formatSeconds(attempt.durationMs, i18n.language) })}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useApi } from '../api/ApiContext'
import type { ExerciseDetail, Operation } from '../api/types'
import DockerGate from '../components/DockerGate'
import ErrorMessage from '../components/ErrorMessage'
import { DockerStatusProvider } from '../components/dockerStatus'
import { useExerciseAction, type ExerciseAction } from './useExerciseAction'

interface Props {
  /** Un ejercicio sin preparar (`outlined` o `failed`). */
  exercise: ExerciseDetail
  /** La preparación ha terminado bien: hay que recargar el ejercicio (también "Recargar"). */
  onPrepared(): void
  /** Error de la última recarga del ejercicio. */
  reloadError: unknown
}

/**
 * Ejercicio sin preparar: su objetivo y "Preparar ejercicio" (con Docker
 * listo). Nunca se prepara solo: cuesta una llamada a la IA. Con la
 * preparación en curso (también una que ya lo estaba al entrar), su etapa y
 * Cancelar; si falla, el error y "Reintentar".
 */
export default function ExercisePreparation({ exercise, onPrepared, reloadError }: Props) {
  const { t } = useTranslation()
  const api = useApi()
  // La preparación que ha terminado bien en esta visita: se espera a la recarga.
  const [preparedId, setPreparedId] = useState<string | null>(null)
  const action = useExerciseAction({
    exerciseId: exercise.id,
    kind: 'prepare',
    pastFailure: true,
    onFinished: (done) => {
      if (done.status !== 'done') return
      setPreparedId(done.id)
      onPrepared()
    },
  })
  const { operation, loaded, starting } = action
  const running = operation?.status === 'running'
  const reloading = operation !== undefined && operation.id === preparedId

  const failed = operation ? operation.status === 'failed' : exercise.status === 'failed'

  // El estado de Docker se comprueba una vez y se mantiene mientras se prepara.
  return (
    <DockerStatusProvider>
      <section className="panel exercise-prep">
        <h2>{t('exercise.goal')}</h2>
        <p>{exercise.goal}</p>
        {running ? (
          <PreparationProgress operation={operation} action={action} />
        ) : reloading ? (
          reloadError !== null ? (
            <>
              <ErrorMessage error={reloadError} />
              <div className="actions">
                <button type="button" onClick={onPrepared}>
                  {t('exercise.reload')}
                </button>
              </div>
            </>
          ) : (
            <p role="status" className="hint">
              {t('exercise.loadingPrepared')}
            </p>
          )
        ) : (
          <>
            {!operation && exercise.status === 'failed' && exercise.note && (
              <p className="exercise-prep__note">{t('exercise.failedNote', { note: exercise.note })}</p>
            )}
            {operation?.status === 'cancelled' && <p className="hint">{t('exercise.prepareCancelled')}</p>}
            {action.error !== null && <ErrorMessage error={action.error} />}
            {!failed && <p className="hint">{t('exercise.prepareIntro')}</p>}
            <DockerGate inline>
              {(docker) => (
                <div className="actions">
                  <button
                    type="button"
                    className="button--primary"
                    disabled={!docker.ready || !loaded || starting}
                    aria-busy={starting}
                    onClick={() => void action.start(() => api.startExercise(exercise.id))}
                  >
                    {starting && <span className="spinner" aria-hidden="true" />}
                    {failed ? t('exercise.retry') : t('exercise.prepare')}
                  </button>
                </div>
              )}
            </DockerGate>
          </>
        )}
      </section>
    </DockerStatusProvider>
  )
}

/** La etapa de la preparación en curso y Cancelar (con su error, si falla). */
function PreparationProgress({ operation, action }: { operation: Operation; action: ExerciseAction }) {
  const { t } = useTranslation()

  const stage =
    operation.stage === null
      ? t('exercise.stage.starting')
      : operation.stage === 'pullingImage' && operation.percent !== null
        ? t('exercise.stage.pullingImagePercent', { percent: Math.round(operation.percent) })
        : t(`exercise.stage.${operation.stage}`)


  return (
    <div className="exercise-prep__progress">
      <p role="status" className="exercise-prep__stage">
        {stage}
      </p>
      <div className="operation-progress__bar" aria-hidden="true" />
      <div className="actions">
        <button type="button" disabled={action.cancelling} onClick={action.cancel}>
          {t('operation.cancel')}
        </button>
      </div>
      {action.error !== null && <ErrorMessage error={action.error} />}
    </div>
  )
}

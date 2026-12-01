import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useApi } from '../api/ApiContext'
import { AppError } from '../api/client'
import type { ExerciseDetail, Operation } from '../api/types'
import DockerGate from '../components/DockerGate'
import ErrorMessage from '../components/ErrorMessage'
import { DockerStatusProvider } from '../components/dockerStatus'
import { useOperation, useOperationDone, useOperationsLoaded } from '../operations'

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
  const loaded = useOperationsLoaded()
  const operation = useOperation({ kind: 'prepare', exerciseId: exercise.id })
  // Pedido y aún sin ver su operación en el almacén (o sin respuesta).
  const [starting, setStarting] = useState<{ operationId?: string } | null>(null)
  // Lo mismo, sin esperar al render: dos clics seguidos.
  const startingRef = useRef(false)
  const [startError, setStartError] = useState<unknown>(null)
  const mounted = useRef(true)

  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])

  if (starting?.operationId !== undefined && operation?.id === starting.operationId) setStarting(null)
  useEffect(() => {
    if (starting === null) startingRef.current = false
  }, [starting])

  // La preparación que ha terminado bien en esta visita: se espera a la recarga.
  const [preparedId, setPreparedId] = useState<string | null>(null)
  useOperationDone(operation, (done) => {
    setPreparedId(done.id)
    onPrepared()
  })
  const reloading = operation !== undefined && operation.id === preparedId

  function start() {
    if (startingRef.current) return
    startingRef.current = true
    setStarting({})
    setStartError(null)
    api.startExercise(exercise.id).then(
      (operationId) => {
        if (mounted.current) setStarting({ operationId })
      },
      (error: unknown) => {
        startingRef.current = false
        if (!mounted.current) return
        setStarting(null)
        setStartError(error)
      },
    )
  }

  const running = operation?.status === 'running'
  const failed = operation ? operation.status === 'failed' : exercise.status === 'failed'

  // El estado de Docker se comprueba una vez y se mantiene mientras se prepara.
  return (
    <DockerStatusProvider>
      <section className="panel exercise-prep">
        <h2>{t('exercise.goal')}</h2>
        <p>{exercise.goal}</p>
        {running ? (
          <PreparationProgress key={operation.id} operation={operation} />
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
            {operation?.status === 'failed' && (
              <ErrorMessage
                error={new AppError(operation.error?.kind ?? 'internal', operation.error?.message ?? '')}
              />
            )}
            {operation?.status === 'cancelled' && <p className="hint">{t('exercise.prepareCancelled')}</p>}
            {startError !== null && <ErrorMessage error={startError} />}
            {!failed && <p className="hint">{t('exercise.prepareIntro')}</p>}
            <DockerGate inline>
              {(docker) => (
                <div className="actions">
                  <button
                    type="button"
                    className="button--primary"
                    disabled={!docker.ready || !loaded || starting !== null}
                    aria-busy={starting !== null}
                    onClick={start}
                  >
                    {starting !== null && <span className="spinner" aria-hidden="true" />}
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
function PreparationProgress({ operation }: { operation: Operation }) {
  const { t } = useTranslation()
  const api = useApi()
  const [cancelling, setCancelling] = useState(false)
  const [cancelError, setCancelError] = useState<unknown>(null)

  const stage =
    operation.stage === null
      ? t('exercise.stage.starting')
      : operation.stage === 'pullingImage' && operation.percent !== null
        ? t('exercise.stage.pullingImagePercent', { percent: Math.round(operation.percent) })
        : t(`exercise.stage.${operation.stage}`)

  function cancel() {
    setCancelling(true)
    setCancelError(null)
    api.cancelOperation(operation.id).catch((error: unknown) => {
      setCancelling(false)
      setCancelError(error)
    })
  }

  return (
    <div className="exercise-prep__progress">
      <p role="status" className="exercise-prep__stage">
        {stage}
      </p>
      <div className="operation-progress__bar" aria-hidden="true" />
      <div className="actions">
        <button type="button" disabled={cancelling} onClick={cancel}>
          {t('operation.cancel')}
        </button>
      </div>
      {cancelError !== null && <ErrorMessage error={cancelError} />}
    </div>
  )
}

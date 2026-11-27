import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { AppError } from '../api/client'
import type { Operation } from '../api/types'
import ErrorMessage from './ErrorMessage'

/** KB con un decimal por debajo de 10 y sin decimales a partir de ahí. */
function formatKb(bytes: number, language: string): string {
  const kb = bytes / 1024
  const digits = kb < 10 ? 1 : 0
  return new Intl.NumberFormat(language, {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  }).format(kb)
}

/**
 * Estado de una operación en segundo plano. En curso: qué hace, indicador
 * indeterminado, el avance de la exploración si lo hay (actividad tal cual,
 * "N/M pasos · X KB leídos") y Cancelar, que se desactiva al pulsarlo (la
 * operación sigue `running` hasta que el core la termina). Fallida: el error.
 * Cancelada: un aviso. Terminada bien: nada; la página muestra el resultado.
 */
export default function OperationProgress({
  operation,
  onCancel,
}: {
  operation: Operation
  onCancel: () => void
}) {
  const { t, i18n } = useTranslation()
  // Por id: si el componente pasa a mostrar otra operación, Cancelar vuelve a estar activo.
  const [cancelledId, setCancelledId] = useState<string | null>(null)
  const cancelling = cancelledId === operation.id

  switch (operation.status) {
    case 'done':
      return null
    case 'failed':
      return (
        <ErrorMessage
          error={
            operation.error
              ? new AppError(operation.error.kind, operation.error.message)
              : new AppError('internal', '')
          }
        />
      )
    case 'cancelled':
      return <p className="operation-progress__cancelled">{t('operation.cancelled')}</p>
  }

  const { progress } = operation
  const label = t(`operation.running.${operation.kind}`)
  return (
    <div className="operation-progress">
      <p className="operation-progress__label">{label}</p>
      <div className="operation-progress__bar" role="progressbar" aria-label={label} />
      {progress?.activity && (
        <code className="operation-progress__activity">{progress.activity}</code>
      )}
      {progress && (
        <p className="operation-progress__counts">
          {t('operation.progress', {
            steps: progress.steps,
            maxSteps: progress.maxSteps,
            kb: formatKb(progress.bytesRead, i18n.language),
          })}
        </p>
      )}
      <div className="actions">
        <button
          type="button"
          disabled={cancelling}
          onClick={() => {
            setCancelledId(operation.id)
            onCancel()
          }}
        >
          {t('operation.cancel')}
        </button>
      </div>
    </div>
  )
}

import { useEffect, useId, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import { useAppState } from '../appState'
import type { AiNotice } from './aiNotice'

/**
 * Explica, antes del primer envío a la IA en este equipo, que se envían el
 * código del ejercicio y la última salida al proveedor configurado.
 */
export default function AiNoticeDialog({ notice }: { notice: AiNotice }) {
  const { t } = useTranslation()
  const { settings } = useAppState()
  const messageId = useId()
  const acceptRef = useRef<HTMLButtonElement>(null)

  useEffect(() => {
    if (notice.asking) acceptRef.current?.focus()
  }, [notice.asking])

  if (!notice.asking) return null
  const provider = t(`aiSetup.providers.${settings.ai.provider}`)
  return (
    <div
      role="alertdialog"
      aria-label={t('exercise.aiNotice.title')}
      aria-describedby={messageId}
      className="confirm ai-notice"
    >
      <p id={messageId} className="confirm__message">
        {t('exercise.aiNotice.message', { provider })}
      </p>
      <div className="actions">
        <button ref={acceptRef} type="button" className="button--primary" onClick={notice.accept}>
          {t('exercise.aiNotice.accept')}
        </button>
        <button type="button" onClick={notice.dismiss}>
          {t('exercise.aiNotice.cancel')}
        </button>
      </div>
    </div>
  )
}

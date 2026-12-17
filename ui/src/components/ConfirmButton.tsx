import { useEffect, useRef, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'

interface Props {
  /** Texto del botón; también nombra el grupo de confirmación. */
  label: string
  /** Qué va a pasar, para que el usuario decida. */
  message: string
  onConfirm(): void
  disabled?: boolean
  /** Clases del botón que abre la confirmación. */
  className?: string
  /** Icono decorativo delante del texto del botón. */
  icon?: ReactNode
}

/**
 * Botón de una acción que hay que confirmar (sin `window.confirm`, que no
 * es fiable en el webview de Tauri). Al pulsarlo se sustituye por una fila
 * con el aviso, "Confirmar" (que recibe el foco) y "Cancelar" (que lo
 * devuelve al botón).
 */
export default function ConfirmButton({ label, message, onConfirm, disabled = false, className, icon }: Props) {
  const { t } = useTranslation()
  const [asking, setAsking] = useState(false)
  const confirmRef = useRef<HTMLButtonElement>(null)
  const triggerRef = useRef<HTMLButtonElement>(null)
  // Solo se devuelve el foco tras cancelar, no al montar.
  const restoreFocus = useRef(false)

  useEffect(() => {
    if (asking) {
      confirmRef.current?.focus()
    } else if (restoreFocus.current) {
      restoreFocus.current = false
      triggerRef.current?.focus()
    }
  }, [asking])

  if (!asking) {
    return (
      <button
        ref={triggerRef}
        type="button"
        className={className}
        disabled={disabled}
        onClick={() => setAsking(true)}
      >
        {icon}
        {label}
      </button>
    )
  }

  return (
    <div role="group" aria-label={label} className="confirm">
      <p className="confirm__message">{message}</p>
      <div className="actions">
        <button
          ref={confirmRef}
          type="button"
          className="button--danger"
          disabled={disabled}
          onClick={() => {
            setAsking(false)
            onConfirm()
          }}
        >
          {t('confirm.confirm')}
        </button>
        <button
          type="button"
          onClick={() => {
            restoreFocus.current = true
            setAsking(false)
          }}
        >
          {t('confirm.cancel')}
        </button>
      </div>
    </div>
  )
}

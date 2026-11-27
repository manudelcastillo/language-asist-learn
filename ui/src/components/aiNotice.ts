// Aviso de la primera vez que se envía el código de un ejercicio a la IA
// (pistas y revisión): se recuerda en este equipo. Sin almacenamiento local
// disponible, se pregunta una vez por sesión.

import { useCallback, useRef, useState } from 'react'

/** Clave de `localStorage` con el aviso aceptado. */
export const AI_NOTICE_KEY = 'lal.aiNoticeAccepted'

// Solo se usa si `localStorage` no funciona.
let acceptedThisSession = false

export function aiNoticeAccepted(): boolean {
  try {
    if (localStorage.getItem(AI_NOTICE_KEY) === '1') return true
  } catch {
    // Sin almacenamiento: vale lo de esta sesión.
  }
  return acceptedThisSession
}

export function acceptAiNotice(): void {
  try {
    localStorage.setItem(AI_NOTICE_KEY, '1')
  } catch {
    acceptedThisSession = true
  }
}

export interface AiNotice {
  /** Hay un envío esperando a que se acepte el aviso. */
  asking: boolean
  /** Llama a `send` ya si el aviso se aceptó antes; si no, pregunta primero. */
  confirm(send: () => void): void
  /** "Entendido, enviar": lo recuerda y envía. */
  accept(): void
  /** "Cancelar": no envía nada. */
  dismiss(): void
}

/** Estado del aviso para quien envía algo a la IA (lo pinta `AiNoticeDialog`). */
export function useAiNotice(): AiNotice {
  const [asking, setAsking] = useState(false)
  const pending = useRef<(() => void) | null>(null)

  const confirm = useCallback((send: () => void) => {
    if (aiNoticeAccepted()) {
      send()
      return
    }
    pending.current = send
    setAsking(true)
  }, [])

  const accept = useCallback(() => {
    const send = pending.current
    pending.current = null
    setAsking(false)
    acceptAiNotice()
    send?.()
  }, [])

  const dismiss = useCallback(() => {
    pending.current = null
    setAsking(false)
  }, [])

  return { asking, confirm, accept, dismiss }
}

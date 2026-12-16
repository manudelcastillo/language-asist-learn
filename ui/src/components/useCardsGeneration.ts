import { useRef, useState } from 'react'
import { useApi } from '../api/ApiContext'
import { useOperation } from '../operations'

/**
 * La generación de tarjetas de un concepto: su operación, si está en curso o
 * recién pedida, el error al pedirla y `generate`, que nunca lanza dos a la vez.
 */
export function useCardsGeneration(conceptId: string) {
  const api = useApi()
  const operation = useOperation({ kind: 'cards', conceptId })
  const generating = operation?.status === 'running'
  // Lanzada desde aquí: `true` hasta que el id se ve en las operaciones conocidas.
  const [pending, setPending] = useState<{ id: string | null } | null>(null)
  const [startError, setStartError] = useState<unknown>(null)
  const startingRef = useRef(false)
  const starting = pending !== null && (pending.id === null || operation?.id !== pending.id)

  const generate = () => {
    // Nunca dos a la vez: ni por doble clic ni con una en curso o recién pedida.
    if (startingRef.current || starting || generating) return
    startingRef.current = true
    setPending({ id: null })
    setStartError(null)
    api.startConceptCards(conceptId).then(
      (id) => {
        startingRef.current = false
        setPending({ id })
      },
      (error: unknown) => {
        startingRef.current = false
        setPending(null)
        setStartError(error)
      },
    )
  }

  return { operation, generating, starting, startError, generate }
}

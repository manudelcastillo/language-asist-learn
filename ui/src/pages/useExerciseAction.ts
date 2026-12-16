import { useCallback, useEffect, useRef, useState } from 'react'
import { useApi } from '../api/ApiContext'
import { AppError } from '../api/client'
import type { Operation, OperationKind } from '../api/types'
import { useOperation, useOperationsLoaded } from '../operations'

interface Options {
  exerciseId: string
  kind: OperationKind
  /**
   * Guarda lo pendiente antes de lanzar (el core lee los archivos del
   * disco); devuelve las rutas que no se han podido guardar. Con alguna, no
   * se lanza.
   */
  save?: () => Promise<string[]>
  /**
   * Una operación de esta visita (lanzada aquí o en curso al entrar) ha
   * terminado: bien, mal o cancelada. Normalmente, recargar el ejercicio.
   */
  onFinished?: (operation: Operation) => void
  /**
   * Muestra también el error de la última operación aunque ya hubiera
   * fallado al entrar (la preparación: sin él no se sabe por qué falló).
   */
  pastFailure?: boolean
}

export interface ExerciseAction {
  /** La última operación de este tipo del ejercicio, en curso o terminada. */
  operation: Operation | undefined
  running: boolean
  /** Pedida y aún sin ver su operación (o sin respuesta). */
  starting: boolean
  /** `running` o `starting`: no se puede lanzar otra. */
  busy: boolean
  /**
   * Ya se sabe qué operaciones había al arrancar: hasta entonces no se lanza
   * nada (podría duplicar una en curso).
   */
  loaded: boolean
  /** Archivos que no se pudieron guardar en el último intento. */
  unsaved: string[]
  /** Error al pedirla, de la última que falló en esta visita o al cancelar. */
  error: unknown
  /** Se ha pedido cancelar la operación en curso. */
  cancelling: boolean
  /**
   * Guarda (con `save`) y lanza con `call` una sola vez aunque se pulse dos
   * veces; `true` si ha empezado.
   */
  start(call: () => Promise<string>): Promise<boolean>
  cancel(): void
}

/**
 * Una acción sobre el ejercicio que lanza una operación en segundo plano
 * ("guardar → lanzar una vez → seguir la operación → recargar al
 * terminar"). Nunca lanza nada sola: solo con `start`.
 */
export function useExerciseAction({
  exerciseId,
  kind,
  save,
  onFinished,
  pastFailure = false,
}: Options): ExerciseAction {
  const api = useApi()
  const loaded = useOperationsLoaded()
  const operation = useOperation({ kind, exerciseId })
  const [starting, setStarting] = useState<{ operationId?: string } | null>(null)
  // Lo mismo, sin esperar al render: dos clics seguidos.
  const startingRef = useRef(false)
  const [unsaved, setUnsaved] = useState<string[]>([])
  const [startError, setStartError] = useState<unknown>(null)
  const [cancel, setCancel] = useState<{ id: string; error: unknown } | null>(null)
  const latest = useRef({ save, onFinished, loaded })
  useEffect(() => {
    latest.current = { save, onFinished, loaded }
  })
  const mounted = useRef(true)
  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])

  // La operación pedida ya está en el almacén: deja de estar pendiente.
  if (starting?.operationId !== undefined && operation?.id === starting.operationId) setStarting(null)
  useEffect(() => {
    if (starting === null) startingRef.current = false
  }, [starting])

  // Operaciones de esta visita: vistas en curso o lanzadas aquí. Las que ya
  // habían terminado al entrar ni avisan ni muestran su error.
  const [visit, setVisit] = useState<ReadonlySet<string>>(() => new Set())
  if (operation?.status === 'running' && !visit.has(operation.id)) {
    setVisit(new Set(visit).add(operation.id))
  }
  const notified = useRef(new Set<string>())
  useEffect(() => {
    if (!operation || operation.status === 'running' || !visit.has(operation.id)) return
    if (notified.current.has(operation.id)) return
    notified.current.add(operation.id)
    latest.current.onFinished?.(operation)
  }, [operation, visit])
  // Al lanzar otra deja de verse (la nueva pasa a ser la última).
  const failure =
    starting === null && operation?.status === 'failed' && (pastFailure || visit.has(operation.id))
      ? new AppError(operation.error?.kind ?? 'internal', operation.error?.message ?? '')
      : null

  const start = useCallback(async (call: () => Promise<string>) => {
    if (startingRef.current || !latest.current.loaded) return false
    startingRef.current = true
    setStarting({})
    setStartError(null)
    setUnsaved([])
    setCancel(null)
    const stop = () => {
      startingRef.current = false
      if (mounted.current) setStarting(null)
    }
    try {
      const pending = (await latest.current.save?.()) ?? []
      if (pending.length > 0) {
        stop()
        if (mounted.current) setUnsaved(pending)
        return false
      }
      const operationId = await call()
      if (mounted.current) {
        setVisit((ids) => new Set(ids).add(operationId))
        setStarting({ operationId })
      }
      return true
    } catch (error) {
      stop()
      if (mounted.current) setStartError(error)
      return false
    }
  }, [])

  const running = operation?.status === 'running'
  const cancelling = running && cancel?.id === operation.id && cancel.error === null

  const cancelRunning = useCallback(() => {
    if (!operation || operation.status !== 'running') return
    const id = operation.id
    setCancel({ id, error: null })
    api.cancelOperation(id).catch((error: unknown) => {
      if (mounted.current) setCancel({ id, error })
    })
  }, [api, operation])

  return {
    operation,
    running,
    starting: starting !== null,
    busy: running || starting !== null,
    loaded,
    unsaved,
    error: startError ?? failure ?? cancel?.error ?? null,
    cancelling,
    start,
    cancel: cancelRunning,
  }
}

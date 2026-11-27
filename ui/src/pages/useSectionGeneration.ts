import { useCallback, useEffect, useRef, useState } from 'react'
import { useApi } from '../api/ApiContext'
import type { Operation, Section, Usage } from '../api/types'
import { useOperation, useOperations, useOperationsLoaded, useSectionStream } from '../operations'

/**
 * Dice si una operación es de esta visita a la página: en curso, o terminada
 * después de entrar. Las que ya habían terminado al entrar (el almacén guarda
 * las de los últimos minutos) no cuentan. Hasta que llega la lista inicial
 * del almacén no se sabe cuáles son esas, y ninguna terminada cuenta.
 */
export function useIsFromThisVisit(): (operation: Operation | undefined) => operation is Operation {
  const operations = useOperations()
  const loaded = useOperationsLoaded()
  const [finishedBefore, setFinishedBefore] = useState<ReadonlySet<string> | null>(() =>
    loaded ? finishedIds(operations) : null,
  )
  // La foto se toma en el primer render con la lista cargada (ajuste de
  // estado durante el render, sin un render intermedio sin ella).
  if (finishedBefore === null && loaded) setFinishedBefore(finishedIds(operations))

  return useCallback(
    (operation): operation is Operation =>
      operation !== undefined &&
      (operation.status === 'running' ||
        (finishedBefore !== null && !finishedBefore.has(operation.id))),
    [finishedBefore],
  )
}

function finishedIds(operations: Operation[]): ReadonlySet<string> {
  return new Set(operations.filter((op) => op.status !== 'running').map((op) => op.id))
}

export interface SectionGeneration {
  /**
   * La operación de la sección: en curso, fallida o cancelada (aunque sea de
   * una visita anterior), o terminada bien en esta visita.
   */
  operation: Operation | undefined
  /** Markdown recibido hasta ahora mientras la operación está en curso. */
  stream: string
  /** Error de `startSection` (la operación ni siquiera empezó). */
  startError: unknown
  /** Se ha pedido generar y el core aún no ha avisado de la operación. */
  starting: boolean
  /** Uso de la última generación de la sección terminada en esta visita. */
  usage: Usage | undefined
  start(): void
}

interface Options {
  learningId: string
  section: Section | undefined
  /** No generar ahora (se explora el repo, se regenera o se recarga el plan). */
  blocked: boolean
  /** Una sección del plan ha terminado bien: hay que recargar el detalle. */
  onDone(): void
}

/** Generación pedida: hasta ver su operación en el almacén (o que falle). */
interface Pending {
  sectionId: string
  /** Id devuelto por `startSection`, cuando ya ha respondido. */
  operationId?: string
}

/**
 * Generación del contenido de la sección elegida. Una sección sin contenido
 * se genera sola, una vez por sección y visita, y solo con el almacén de
 * operaciones ya cargado. No se genera sola si la sección tiene una
 * operación en curso, una que terminó bien en esta visita (se está
 * recargando) o una fallida o cancelada, aunque sea de una visita anterior:
 * por coste, reintentar lo decide el usuario. Al terminar bien cualquier
 * sección del plan se avisa con `onDone`.
 */
export function useSectionGeneration({
  learningId,
  section,
  blocked,
  onDone,
}: Options): SectionGeneration {
  const api = useApi()
  const sectionId = section?.id ?? ''
  const loaded = useOperationsLoaded()
  const operations = useOperations()
  const isFromThisVisit = useIsFromThisVisit()
  const latest = useOperation({ kind: 'section', sectionId })
  const operation = latest?.status === 'done' && !isFromThisVisit(latest) ? undefined : latest
  const stream = useSectionStream(sectionId)
  const [startErrors, setStartErrors] = useState<Record<string, unknown>>({})
  const [usages, setUsages] = useState<Record<string, Usage>>({})
  const [pending, setPending] = useState<Pending | null>(null)
  // Lo mismo que `pending`, sin esperar al render: dos clics seguidos.
  const pendingRef = useRef(false)
  // Secciones ya generadas solas en esta visita; un ref sobrevive al doble
  // efecto de StrictMode y a los re-renders.
  const autoStarted = useRef(new Set<string>())
  const mounted = useRef(true)

  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])

  // La generación pedida ya está en el almacén: deja de estar pendiente.
  if (
    pending?.operationId !== undefined &&
    operations.some((op) => op.id === pending.operationId)
  ) {
    setPending(null)
  }
  useEffect(() => {
    if (pending === null) pendingRef.current = false
  }, [pending])

  const start = useCallback(
    (id: string) => {
      if (pendingRef.current) return
      pendingRef.current = true
      setPending({ sectionId: id })
      setStartErrors(({ [id]: _cleared, ...rest }) => rest)
      api.startSection(id).then(
        (operationId) => {
          if (mounted.current) setPending({ sectionId: id, operationId })
        },
        (e: unknown) => {
          pendingRef.current = false
          if (!mounted.current) return
          setPending(null)
          setStartErrors((errors) => ({ ...errors, [id]: e }))
        },
      )
    },
    [api],
  )

  const needsContent = section !== undefined && section.content === null
  useEffect(() => {
    if (!loaded || !needsContent || blocked || operation !== undefined || pending !== null) return
    if (autoStarted.current.has(sectionId)) return
    autoStarted.current.add(sectionId)
    start(sectionId)
  }, [loaded, needsContent, blocked, operation, pending, sectionId, start])

  useSectionsDone(learningId, (op) => {
    if (op.sectionId !== null) setUsages((u) => ({ ...u, [op.sectionId!]: op.usage }))
    onDone()
  })

  return {
    operation,
    stream,
    startError: startErrors[sectionId] ?? null,
    starting: pending?.sectionId === sectionId,
    usage: usages[sectionId],
    start: () => start(sectionId),
  }
}

/**
 * Llama a `onDone` cuando una operación de sección del plan termina bien en
 * esta visita, sea o no la de la sección elegida (el usuario puede cambiar de
 * sección mientras otra se genera).
 */
function useSectionsDone(learningId: string, onDone: (operation: Operation) => void): void {
  const operations = useOperations()
  const isFromThisVisit = useIsFromThisVisit()
  const latest = useRef(onDone)
  const notified = useRef(new Set<string>())

  useEffect(() => {
    latest.current = onDone
  })

  useEffect(() => {
    for (const op of operations) {
      if (op.kind !== 'section' || op.learningId !== learningId || op.status !== 'done') continue
      if (!isFromThisVisit(op) || notified.current.has(op.id)) continue
      notified.current.add(op.id)
      latest.current(op)
    }
  }, [operations, learningId, isFromThisVisit])
}

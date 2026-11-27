import { useCallback, useEffect, useRef, useState } from 'react'
import { useApi } from '../api/ApiContext'
import type { Operation, Section, Usage } from '../api/types'
import { useOperation, useOperations, useSectionStream } from '../operations'

/**
 * Dice si una operación es de esta visita a la página: en curso, o terminada
 * después de entrar. Las que ya habían terminado al entrar (el almacén guarda
 * las de los últimos minutos) no se muestran ni cuentan como un intento.
 */
export function useIsFromThisVisit(): (operation: Operation | undefined) => operation is Operation {
  const operations = useOperations()
  const [finishedBefore] = useState(
    () => new Set(operations.filter((op) => op.status !== 'running').map((op) => op.id)),
  )
  return useCallback(
    (operation): operation is Operation =>
      operation !== undefined && (operation.status === 'running' || !finishedBefore.has(operation.id)),
    [finishedBefore],
  )
}

export interface SectionGeneration {
  /** La operación de la sección, si es de esta visita (en curso o recién terminada). */
  operation: Operation | undefined
  /** Markdown recibido hasta ahora mientras la operación está en curso. */
  stream: string
  /** Error de `startSection` (la operación ni siquiera empezó). */
  startError: unknown
  /** Uso de la última generación de la sección terminada en esta visita. */
  usage: Usage | undefined
  start(): void
}

interface Options {
  learningId: string
  section: Section | undefined
  /** No generar ahora (se explora el repo o se regenera el plan). */
  blocked: boolean
  /** Una sección del plan ha terminado bien: hay que recargar el detalle. */
  onDone(): void
}

/**
 * Generación del contenido de la sección elegida. Una sección sin contenido
 * se genera sola, una vez por sección y visita, salvo que ya tenga una
 * operación en curso o una que haya fallado o se haya cancelado en esta
 * visita: entonces no se reintenta sola (no gastar tokens en bucle) y queda
 * el botón de reintentar. Al terminar bien cualquier sección del plan se
 * avisa con `onDone`.
 */
export function useSectionGeneration({ learningId, section, blocked, onDone }: Options): SectionGeneration {
  const api = useApi()
  const sectionId = section?.id ?? ''
  const isFromThisVisit = useIsFromThisVisit()
  const latest = useOperation({ kind: 'section', sectionId })
  const operation = isFromThisVisit(latest) ? latest : undefined
  const stream = useSectionStream(sectionId)
  const [startErrors, setStartErrors] = useState<Record<string, unknown>>({})
  const [usages, setUsages] = useState<Record<string, Usage>>({})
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

  const start = useCallback(
    (id: string) => {
      setStartErrors(({ [id]: _cleared, ...rest }) => rest)
      api.startSection(id).catch((e: unknown) => {
        if (mounted.current) setStartErrors((errors) => ({ ...errors, [id]: e }))
      })
    },
    [api],
  )

  const needsContent = section !== undefined && section.content === null
  useEffect(() => {
    if (!needsContent || blocked || operation !== undefined) return
    if (autoStarted.current.has(sectionId)) return
    autoStarted.current.add(sectionId)
    start(sectionId)
  }, [needsContent, blocked, operation, sectionId, start])

  useSectionsDone(learningId, (op) => {
    if (op.sectionId !== null) setUsages((u) => ({ ...u, [op.sectionId!]: op.usage }))
    onDone()
  })

  return {
    operation,
    stream,
    startError: startErrors[sectionId] ?? null,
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

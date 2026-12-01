// Estado de las operaciones en segundo plano (detección, exploración,
// sección y las de ejercicio), alimentado por los eventos `app-event` del
// core. Sigue vivo al cambiar de pantalla: las páginas solo leen con
// `useOperation`, `useSectionStream` y `useTextStream`.

import {
  createContext,
  createElement,
  useContext,
  useEffect,
  useReducer,
  useRef,
  type ReactNode,
} from 'react'
import { useApi } from './api/ApiContext'
import type { AppEvent, Operation, OperationKind } from './api/types'

/** Texto generado de una sección y la operación que lo está generando. */
interface SectionStream {
  operationId: string
  text: string
}

interface OperationsState {
  byId: Readonly<Record<string, Operation>>
  /** Ids en orden de inicio. */
  order: readonly string[]
  /** Por `sectionId`, mientras su operación no termina. */
  streams: Readonly<Record<string, SectionStream>>
  /** Texto de las pistas y revisiones por id de operación, mientras no termina. */
  texts: Readonly<Record<string, string>>
  /** Ya ha llegado (o ha fallado) la lista inicial de `listOperations`. */
  loaded: boolean
}

type Action =
  | { type: 'event'; event: AppEvent }
  | { type: 'loaded'; operations: Operation[] }
  | { type: 'loadFailed' }

const EMPTY: OperationsState = { byId: {}, order: [], streams: {}, texts: {}, loaded: false }

function isTerminal(op: Operation): boolean {
  return op.status !== 'running'
}

/**
 * Guarda el estado de una operación. Una operación terminada ya no cambia
 * (los eventos pueden llegar desordenados), y al terminar se borra su texto
 * acumulado (de sección o de pista/revisión): con `done` la página recarga
 * lo guardado, y con fallo o cancelación el texto parcial no debe quedarse.
 */
function applyOperation(state: OperationsState, op: Operation): OperationsState {
  const current = state.byId[op.id]
  if (current && isTerminal(current)) return state
  const byId = { ...state.byId, [op.id]: op }
  const order = current ? state.order : [...state.order, op.id]
  let streams = state.streams
  const stream = op.sectionId === null ? undefined : streams[op.sectionId]
  if (op.sectionId !== null && isTerminal(op) && stream?.operationId === op.id) {
    const { [op.sectionId]: _cleared, ...rest } = streams
    streams = rest
  }
  let texts = state.texts
  if (isTerminal(op) && op.id in texts) {
    const { [op.id]: _cleared, ...rest } = texts
    texts = rest
  }
  return { ...state, byId, order, streams, texts }
}

/**
 * Acumula un fragmento. Uno de una operación terminada se ignora; uno de una
 * operación aún no vista se acumula (puede llegar antes que su primer evento
 * `operation`). Una operación nueva sobre la misma sección empieza de cero.
 */
function applyDelta(
  state: OperationsState,
  operationId: string,
  sectionId: string,
  delta: string,
): OperationsState {
  const op = state.byId[operationId]
  if (op && isTerminal(op)) return state
  const previous = state.streams[sectionId]
  const text = previous?.operationId === operationId ? previous.text + delta : delta
  return { ...state, streams: { ...state.streams, [sectionId]: { operationId, text } } }
}

/** Como `applyDelta`, para el texto de una pista o revisión (por operación). */
function applyTextDelta(state: OperationsState, operationId: string, delta: string): OperationsState {
  const op = state.byId[operationId]
  if (op && isTerminal(op)) return state
  const text = (state.texts[operationId] ?? '') + delta
  return { ...state, texts: { ...state.texts, [operationId]: text } }
}

/**
 * Combina la lista inicial con los eventos recibidos mientras se cargaba: lo
 * recibido por evento gana salvo que la lista ya la dé por terminada, y lo
 * que no está en la lista empezó después.
 */
function applyLoaded(state: OperationsState, operations: Operation[]): OperationsState {
  let next = state
  for (const op of operations) {
    const current = next.byId[op.id]
    if (!current || isTerminal(op)) next = applyOperation(next, op)
  }
  const listed = new Set(operations.map((op) => op.id))
  const order = [...operations.map((op) => op.id), ...next.order.filter((id) => !listed.has(id))]
  return { ...next, order, loaded: true }
}

function reduce(state: OperationsState, action: Action): OperationsState {
  if (action.type === 'loaded') return applyLoaded(state, action.operations)
  if (action.type === 'loadFailed') return { ...state, loaded: true }
  const { event } = action
  if (event.type === 'sectionDelta') {
    return applyDelta(state, event.operationId, event.sectionId, event.delta)
  }
  if (event.type === 'textDelta') return applyTextDelta(state, event.operationId, event.delta)
  const { type: _type, ...op } = event
  return applyOperation(state, op)
}

const OperationsContext = createContext<OperationsState | null>(null)

/**
 * Escucha los eventos del core y carga las operaciones en curso o recién
 * terminadas al montar. Va una sola vez, dentro de `<ApiProvider>`.
 */
export function OperationsProvider({ children }: { children: ReactNode }) {
  const api = useApi()
  const [state, dispatch] = useReducer(reduce, EMPTY)

  useEffect(() => {
    let active = true
    // Primero la suscripción, para no perder lo que pase mientras carga.
    const unsubscribe = api.subscribe((event) => dispatch({ type: 'event', event }))
    api.listOperations().then(
      (operations) => {
        if (active) dispatch({ type: 'loaded', operations })
      },
      (error: unknown) => {
        // Sin la lista, las operaciones se conocen al llegar su próximo evento.
        console.error('no se pudieron cargar las operaciones', error)
        if (active) dispatch({ type: 'loadFailed' })
      },
    )
    return () => {
      active = false
      unsubscribe()
    }
  }, [api])

  return createElement(OperationsContext.Provider, { value: state }, children)
}

function useOperationsState(): OperationsState {
  const state = useContext(OperationsContext)
  if (!state) {
    throw new Error('los hooks de operaciones deben usarse dentro de <OperationsProvider>')
  }
  return state
}

/** Qué operación buscar: su tipo y, si se indican, sus ids. */
export interface OperationMatch {
  kind: OperationKind
  repoId?: string
  learningId?: string
  sectionId?: string
  technologyId?: string
  exerciseId?: string
  conceptId?: string
}

function matches(op: Operation, match: OperationMatch): boolean {
  return (
    op.kind === match.kind &&
    (match.repoId === undefined || op.repoId === match.repoId) &&
    (match.learningId === undefined || op.learningId === match.learningId) &&
    (match.sectionId === undefined || op.sectionId === match.sectionId) &&
    (match.technologyId === undefined || op.technologyId === match.technologyId) &&
    (match.exerciseId === undefined || op.exerciseId === match.exerciseId) &&
    (match.conceptId === undefined || op.conceptId === match.conceptId)
  )
}

/**
 * `true` cuando ya se sabe qué operaciones había al arrancar (la lista inicial
 * ha llegado o ha fallado). Antes, que no se vea una operación no significa
 * que no exista: no hay que lanzar nada que pueda duplicarla.
 */
export function useOperationsLoaded(): boolean {
  return useOperationsState().loaded
}

/** Todas las operaciones conocidas (en curso y recién terminadas), en orden de inicio. */
export function useOperations(): Operation[] {
  const { byId, order } = useOperationsState()
  return order.map((id) => byId[id])
}

/**
 * La operación iniciada más recientemente que coincide con `match`, esté en
 * curso o recién terminada (para mostrar su error), o `undefined`.
 */
export function useOperation(match: OperationMatch): Operation | undefined {
  const { byId, order } = useOperationsState()
  for (let i = order.length - 1; i >= 0; i--) {
    const op = byId[order[i]]
    if (matches(op, match)) return op
  }
  return undefined
}

/**
 * Llama a `onDone` una sola vez cuando `operation` pasa de `running` a
 * `done` mientras el componente está montado. Una operación que ya había
 * terminado al montar (el usuario vuelve a la página) no avisa: cuenta la
 * transición, no el estado.
 */
export function useOperationDone(
  operation: Operation | undefined,
  onDone: (operation: Operation) => void,
): void {
  const latest = useRef(onDone)
  const seen = useRef<Pick<Operation, 'id' | 'status'> | null>(null)

  useEffect(() => {
    latest.current = onDone
  })

  useEffect(() => {
    if (!operation) return
    const previous = seen.current
    seen.current = { id: operation.id, status: operation.status }
    if (previous?.id === operation.id && previous.status === 'running' && operation.status === 'done') {
      latest.current(operation)
    }
  }, [operation])
}

/**
 * Markdown generado hasta ahora para la sección mientras su operación está
 * en curso; `''` si no hay ninguna o al terminar (entonces hay que recargar
 * el contenido guardado).
 */
export function useSectionStream(sectionId: string): string {
  return useOperationsState().streams[sectionId]?.text ?? ''
}

/**
 * Texto de la pista o la revisión que genera la operación `operationId`
 * mientras está en curso; `''` sin operación o al terminar (entonces hay que
 * recargar el ejercicio, que ya tiene el mensaje o la revisión guardados).
 */
export function useTextStream(operationId: string | undefined): string {
  const { texts } = useOperationsState()
  return operationId === undefined ? '' : (texts[operationId] ?? '')
}

import { act, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, test, vi } from 'vitest'
import { ApiProvider } from './api/ApiContext'
import { FakeClient, makeOperation } from './api/fakeClient'
import type { Operation } from './api/types'
import {
  OperationsProvider,
  useOperation,
  useOperationDone,
  useOperations,
  useOperationsLoaded,
  useSectionStream,
  useTextStream,
  type OperationMatch,
} from './operations'

const SECTION = '22222222-2222-4222-8222-222222222222'

function Probe({ match, sectionId = SECTION }: { match: OperationMatch; sectionId?: string }) {
  const operation = useOperation(match)
  const stream = useSectionStream(sectionId)
  const all = useOperations()
  const loaded = useOperationsLoaded()
  return (
    <>
      <p data-testid="loaded">{String(loaded)}</p>
      <p data-testid="operation">
        {operation ? `${operation.id}:${operation.status}` : 'ninguna'}
      </p>
      <p data-testid="stream">{stream}</p>
      <p data-testid="count">{all.length}</p>
    </>
  )
}

function renderProbe(client: FakeClient, match: OperationMatch) {
  return render(
    <ApiProvider client={client}>
      <OperationsProvider>
        <Probe match={match} />
      </OperationsProvider>
    </ApiProvider>,
  )
}

const text = (id: string) => screen.getByTestId(id).textContent

function emitOperation(client: FakeClient, op: Operation) {
  act(() => client.emit({ type: 'operation', ...op }))
}

function emitDelta(client: FakeClient, operationId: string, delta: string) {
  act(() => client.emit({ type: 'sectionDelta', operationId, sectionId: SECTION, delta }))
}

describe('operaciones', () => {
  afterEach(() => {
    vi.restoreAllMocks()
  })

  test('un evento operation actualiza useOperation', () => {
    const client = new FakeClient()
    renderProbe(client, { kind: 'detect', repoId: 'r1' })
    expect(text('operation')).toBe('ninguna')

    const op = makeOperation({ kind: 'detect', repoId: 'r1' })
    emitOperation(client, op)
    expect(text('operation')).toBe(`${op.id}:running`)

    emitOperation(client, { ...op, status: 'done' })
    expect(text('operation')).toBe(`${op.id}:done`)
  })

  test('useOperation filtra por tipo e ids y devuelve la más reciente', () => {
    const client = new FakeClient()
    renderProbe(client, { kind: 'explore', technologyId: 't1' })
    const older = makeOperation({ kind: 'explore', technologyId: 't1', status: 'running' })
    const otherTech = makeOperation({ kind: 'explore', technologyId: 't2' })
    const otherKind = makeOperation({ kind: 'detect', technologyId: 't1' })
    const newer = makeOperation({ kind: 'explore', technologyId: 't1' })

    emitOperation(client, older)
    emitOperation(client, otherTech)
    emitOperation(client, otherKind)
    expect(text('operation')).toBe(`${older.id}:running`)

    emitOperation(client, { ...older, status: 'failed' })
    emitOperation(client, newer)
    expect(text('operation')).toBe(`${newer.id}:running`)
    // Un evento posterior de la antigua no la vuelve la más reciente.
    emitOperation(client, { ...older, status: 'failed' })
    expect(text('operation')).toBe(`${newer.id}:running`)
    expect(text('count')).toBe('4')
  })

  test('los eventos de una operación terminada se ignoran', () => {
    const client = new FakeClient()
    renderProbe(client, { kind: 'detect' })
    const op = makeOperation({ kind: 'detect' })
    emitOperation(client, { ...op, status: 'cancelled' })
    emitOperation(client, { ...op, status: 'running' })
    expect(text('operation')).toBe(`${op.id}:cancelled`)
  })

  test('tres sectionDelta se concatenan y el done de la sección limpia el texto', () => {
    const client = new FakeClient()
    renderProbe(client, { kind: 'section', sectionId: SECTION })
    const op = makeOperation({ kind: 'section', sectionId: SECTION })
    emitOperation(client, op)

    emitDelta(client, op.id, '# Tí')
    emitDelta(client, op.id, 'tulo\n\n')
    emitDelta(client, op.id, 'Texto')
    expect(text('stream')).toBe('# Título\n\nTexto')

    emitOperation(client, { ...op, status: 'done' })
    expect(text('stream')).toBe('')
    // Un fragmento tardío de la operación terminada no reaparece.
    emitDelta(client, op.id, 'tarde')
    expect(text('stream')).toBe('')
  })

  test.each(['failed', 'cancelled'] as const)(
    'una sección %s no deja el texto parcial',
    (status) => {
      const client = new FakeClient()
      renderProbe(client, { kind: 'section' })
      const op = makeOperation({ kind: 'section', sectionId: SECTION })
      emitOperation(client, op)
      emitDelta(client, op.id, 'parcial')
      emitOperation(client, { ...op, status })
      expect(text('stream')).toBe('')
    },
  )

  test('un fragmento que llega antes que la operación se acumula', () => {
    const client = new FakeClient()
    renderProbe(client, { kind: 'section' })
    const op = makeOperation({ kind: 'section', sectionId: SECTION })
    emitDelta(client, op.id, 'antes ')
    emitOperation(client, op)
    emitDelta(client, op.id, 'después')
    expect(text('stream')).toBe('antes después')
  })

  test('carga listOperations al montar y la combina con los eventos de entretanto', async () => {
    const client = new FakeClient()
    const listed = makeOperation({ kind: 'detect', repoId: 'r1' })
    const finishedMeanwhile = makeOperation({ kind: 'detect', repoId: 'r1', status: 'running' })
    const startedMeanwhile = makeOperation({ kind: 'detect', repoId: 'r1' })
    let resolveList: (ops: Operation[]) => void = () => {}
    vi.spyOn(client, 'listOperations').mockReturnValue(
      new Promise((resolve) => {
        resolveList = resolve
      }),
    )
    renderProbe(client, { kind: 'detect', repoId: 'r1' })

    emitOperation(client, { ...finishedMeanwhile, status: 'done' })
    emitOperation(client, startedMeanwhile)
    await act(async () => resolveList([listed, finishedMeanwhile]))

    expect(text('count')).toBe('3')
    // Lo recibido por evento gana a la foto de la lista, y lo que no estaba
    // en ella empezó después.
    expect(text('operation')).toBe(`${startedMeanwhile.id}:running`)
    emitOperation(client, { ...startedMeanwhile, status: 'cancelled' })
    expect(text('operation')).toBe(`${startedMeanwhile.id}:cancelled`)
  })

  test.each([
    ['con operaciones', (resolve: (ops: Operation[]) => void) => resolve([makeOperation()])],
    ['vacía', (resolve: (ops: Operation[]) => void) => resolve([])],
  ])('useOperationsLoaded pasa a true cuando la lista inicial llega (%s)', async (_name, settle) => {
    const client = new FakeClient()
    let resolveList: (ops: Operation[]) => void = () => {}
    vi.spyOn(client, 'listOperations').mockReturnValue(
      new Promise((resolve) => {
        resolveList = resolve
      }),
    )
    renderProbe(client, { kind: 'detect' })
    expect(text('loaded')).toBe('false')
    await act(async () => settle(resolveList))
    expect(text('loaded')).toBe('true')
  })

  test('useOperationsLoaded pasa a true también si la lista inicial falla', async () => {
    const client = new FakeClient()
    vi.spyOn(console, 'error').mockImplementation(() => {})
    let rejectList: (e: unknown) => void = () => {}
    vi.spyOn(client, 'listOperations').mockReturnValue(
      new Promise((_resolve, reject) => {
        rejectList = reject
      }),
    )
    renderProbe(client, { kind: 'detect' })
    expect(text('loaded')).toBe('false')
    await act(async () => rejectList(new Error('sin core')))
    expect(text('loaded')).toBe('true')
  })

  test('las operaciones en curso al montar salen de listOperations', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo({ permissionGrantedAt: '2026-01-01T00:00:00Z' })
    const id = await client.startDetection(repo.id)
    renderProbe(client, { kind: 'detect', repoId: repo.id })
    expect(await screen.findByText(`${id}:running`)).toBeTruthy()
  })

  test('al desmontar se cancela la suscripción', () => {
    const client = new FakeClient()
    const unsubscribe = vi.fn()
    const subscribe = client.subscribe.bind(client)
    vi.spyOn(client, 'subscribe').mockImplementation((listener) => {
      const stop = subscribe(listener)
      return () => {
        unsubscribe()
        stop()
      }
    })
    const { unmount } = renderProbe(client, { kind: 'detect' })
    expect(client.subscribe).toHaveBeenCalledTimes(1)
    unmount()
    expect(unsubscribe).toHaveBeenCalledTimes(1)
  })

  test('los hooks fuera del provider fallan con un mensaje claro', () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    expect(() => render(<Probe match={{ kind: 'detect' }} />)).toThrow(/OperationsProvider/)
  })

  describe('textDelta', () => {
    function TextProbe({ operationId }: { operationId: string | undefined }) {
      return <p data-testid="text">{useTextStream(operationId)}</p>
    }

    function renderText(client: FakeClient, operationId: string | undefined) {
      return render(
        <ApiProvider client={client}>
          <OperationsProvider>
            <TextProbe operationId={operationId} />
          </OperationsProvider>
        </ApiProvider>,
      )
    }

    function emitText(client: FakeClient, operationId: string, delta: string) {
      act(() => client.emit({ type: 'textDelta', operationId, delta }))
    }

    test('se acumula por operación y se limpia al terminar', () => {
      const client = new FakeClient()
      const op = makeOperation({ kind: 'hint', exerciseId: 'e1' })
      const other = makeOperation({ kind: 'review', exerciseId: 'e1' })
      renderText(client, op.id)
      emitOperation(client, op)
      emitOperation(client, other)
      emitText(client, op.id, 'Mira ')
      emitText(client, other.id, 'otra cosa')
      emitText(client, op.id, 'la función')
      expect(text('text')).toBe('Mira la función')

      emitOperation(client, { ...op, status: 'done' })
      expect(text('text')).toBe('')
      emitText(client, op.id, 'tarde')
      expect(text('text')).toBe('')
    })

    test.each(['failed', 'cancelled'] as const)('una operación %s no deja el texto parcial', (status) => {
      const client = new FakeClient()
      const op = makeOperation({ kind: 'review', exerciseId: 'e1' })
      renderText(client, op.id)
      emitOperation(client, op)
      emitText(client, op.id, 'parcial')
      emitOperation(client, { ...op, status })
      expect(text('text')).toBe('')
    })

    test('un fragmento que llega antes que la operación se acumula', () => {
      const client = new FakeClient()
      const op = makeOperation({ kind: 'hint', exerciseId: 'e1' })
      renderText(client, op.id)
      emitText(client, op.id, 'antes ')
      emitOperation(client, op)
      emitText(client, op.id, 'después')
      expect(text('text')).toBe('antes después')
    })

    test('sin operación devuelve texto vacío', () => {
      renderText(new FakeClient(), undefined)
      expect(text('text')).toBe('')
    })
  })

  test('useOperation filtra por exerciseId', () => {
    const client = new FakeClient()
    renderProbe(client, { kind: 'check', exerciseId: 'e1' })
    const otherExercise = makeOperation({ kind: 'check', exerciseId: 'e2' })
    const otherKind = makeOperation({ kind: 'run', exerciseId: 'e1' })
    const check = makeOperation({ kind: 'check', exerciseId: 'e1' })
    emitOperation(client, check)
    emitOperation(client, otherExercise)
    emitOperation(client, otherKind)
    expect(text('operation')).toBe(`${check.id}:running`)
  })

  describe('useOperationDone', () => {
    function DoneProbe({ onDone }: { onDone: (op: Operation) => void }) {
      useOperationDone(useOperation({ kind: 'detect', repoId: 'r1' }), onDone)
      return null
    }

    function renderDone(client: FakeClient, onDone: (op: Operation) => void) {
      return render(
        <ApiProvider client={client}>
          <OperationsProvider>
            <DoneProbe onDone={onDone} />
          </OperationsProvider>
        </ApiProvider>,
      )
    }

    test('avisa una sola vez cuando la operación pasa de running a done', () => {
      const client = new FakeClient()
      const onDone = vi.fn()
      renderDone(client, onDone)
      const op = makeOperation({ repoId: 'r1' })
      emitOperation(client, op)
      emitOperation(client, { ...op, progress: null })
      expect(onDone).not.toHaveBeenCalled()
      emitOperation(client, { ...op, status: 'done' })
      emitOperation(client, { ...op, status: 'done' })
      expect(onDone).toHaveBeenCalledTimes(1)
      expect(onDone.mock.calls[0][0]).toMatchObject({ id: op.id, status: 'done' })
    })

    test('no avisa de una operación que ya había terminado al montar', async () => {
      const client = new FakeClient()
      const op = makeOperation({ repoId: 'r1', status: 'done' })
      client.emit({ type: 'operation', ...op })
      const onDone = vi.fn()
      renderDone(client, onDone)
      await act(() => client.listOperations().then(() => {}))
      expect(onDone).not.toHaveBeenCalled()
    })

    test('no avisa si la operación falla o se cancela', () => {
      const client = new FakeClient()
      const onDone = vi.fn()
      renderDone(client, onDone)
      const failed = makeOperation({ repoId: 'r1' })
      emitOperation(client, failed)
      emitOperation(client, { ...failed, status: 'failed' })
      const cancelled = makeOperation({ repoId: 'r1' })
      emitOperation(client, cancelled)
      emitOperation(client, { ...cancelled, status: 'cancelled' })
      expect(onDone).not.toHaveBeenCalled()
    })
  })
})

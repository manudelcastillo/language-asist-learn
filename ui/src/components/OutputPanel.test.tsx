import { act, cleanup, screen, within } from '@testing-library/react'
import { useCallback, useState } from 'react'
import { MemoryRouter } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, type ExerciseSeed } from '../api/fakeClient'
import type { Attempt, ExerciseDetail } from '../api/types'
import { useExerciseAction } from '../pages/useExerciseAction'
import { renderWithApp } from '../test/renderWithApp'
import { userShim as user } from '../test/userShim'
import OutputPanel from './OutputPanel'
import { DockerStatusProvider } from './dockerStatus'

function attempt(fields: Partial<Attempt> = {}): Attempt {
  return {
    id: crypto.randomUUID(),
    kind: 'check',
    passed: true,
    exitCode: 0,
    timedOut: false,
    durationMs: 1200,
    output: '',
    createdAt: '2026-11-27T10:15:00Z',
    ...fields,
  }
}

function Harness({
  client,
  initial,
  save,
  onRequestReview,
}: {
  client: FakeClient
  initial: ExerciseDetail
  save: () => Promise<string[]>
  onRequestReview: () => void
}) {
  const [exercise, setExercise] = useState(initial)
  const reload = useCallback(async () => {
    const fresh = await client.getExercise(initial.id)
    setExercise(fresh)
    return fresh
  }, [client, initial.id])
  const rebuild = useExerciseAction({
    exerciseId: initial.id,
    kind: 'prepare',
    onFinished: () => void reload(),
  })
  // El aviso de Docker enlaza con Ajustes: necesita un router.
  return (
    <MemoryRouter>
      <DockerStatusProvider>
        <OutputPanel
          exercise={exercise}
          save={save}
          onReload={reload}
          rebuild={rebuild}
          onRequestReview={onRequestReview}
          reviewBusy={false}
        />
      </DockerStatusProvider>
    </MemoryRouter>
  )
}

async function setup(seed: ExerciseSeed = {}, unsaved: string[] = []) {
  const client = new FakeClient()
  const exercise = client.seedExercise(seed)
  const save = vi.fn(async () => unsaved)
  const onRequestReview = vi.fn()
  const startCheck = vi.spyOn(client, 'startCheck')
  const startRun = vi.spyOn(client, 'startRun')
  await renderWithApp(
    <Harness client={client} initial={exercise} save={save} onRequestReview={onRequestReview} />,
    client,
  )
  await screen.findByRole('region', { name: 'Salida' })
  // Docker comprobado y operaciones cargadas.
  await act(async () => {})
  return { client, exercise, save, onRequestReview, startCheck, startRun }
}

const button = (name: string | RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement

async function runningId(client: FakeClient, exerciseId: string) {
  const ops = await client.listOperations()
  return ops.find((op) => op.exerciseId === exerciseId && op.status === 'running')!.id
}

describe('OutputPanel', () => {
  test('"Comprobar" guarda antes y llama a startCheck una sola vez', async () => {
    const { exercise, save, startCheck } = await setup()
    await act(async () => {
      user.click(button('Comprobar'))
      user.click(button('Comprobar'))
    })
    expect(save).toHaveBeenCalledTimes(1)
    expect(startCheck).toHaveBeenCalledTimes(1)
    expect(save.mock.invocationCallOrder[0]).toBeLessThan(startCheck.mock.invocationCallOrder[0])
    expect(startCheck).toHaveBeenCalledWith(exercise.id)
    expect(screen.getByRole('status').textContent).toContain('Comprobando…')
  })

  test('con archivos sin guardar no lanza y los nombra', async () => {
    const { startCheck, startRun } = await setup({}, ['src/main.py'])
    await act(async () => user.click(button('Comprobar')))
    expect(startCheck).not.toHaveBeenCalled()
    expect(screen.getByRole('alert').textContent).toContain('src/main.py')
    await act(async () => user.click(button('Ejecutar')))
    expect(startRun).not.toHaveBeenCalled()
  })

  test('al terminar muestra el veredicto, la duración y la salida', async () => {
    const { client, exercise } = await setup()
    await act(async () => user.click(button('Comprobar')))
    const id = await runningId(client, exercise.id)
    await act(async () =>
      client.completeOperation(id, { attempt: { passed: true, durationMs: 4100, output: 'ok: 3 tests' } }),
    )
    expect(await screen.findByText('Los tests pasan')).toBeTruthy()
    expect(screen.getByText(/4,1 s/)).toBeTruthy()
    expect(screen.getByLabelText('Salida de la ejecución').textContent).toBe('ok: 3 tests')
  })

  test('cada veredicto: no pasa, tiempo agotado y "Ejecutar" con su código', async () => {
    const cases: [Partial<Attempt>, RegExp][] = [
      [{ kind: 'check', passed: false, exitCode: 1 }, /Los tests no pasan/],
      [{ kind: 'check', passed: false, exitCode: null, timedOut: true }, /Tiempo agotado/],
      [{ kind: 'run', passed: null, exitCode: 3 }, /Ejecución terminada \(código 3\)/],
    ]
    for (const [fields, text] of cases) {
      await setup({ attempts: [attempt(fields)] })
      expect(screen.getByText(text)).toBeTruthy()
      cleanup()
    }
  })

  test('la salida larga va en monoespaciado con su propio desplazamiento', async () => {
    const output = Array.from({ length: 500 }, (_, i) => `  línea ${i}`).join('\n')
    await setup({ attempts: [attempt({ output })] })
    const block = screen.getByLabelText('Salida de la ejecución')
    expect(block.tagName).toBe('PRE')
    expect(block.hasAttribute('data-scroll-root')).toBe(true)
    expect(block.textContent).toBe(output)
  })

  test('el historial está plegado y al elegir un intento muestra su salida', async () => {
    await setup({
      attempts: [
        attempt({ output: 'la última' }),
        attempt({ kind: 'run', passed: null, output: 'una ejecución' }),
        attempt({ passed: false, exitCode: 1, output: 'la primera' }),
      ],
    })
    expect(screen.getByLabelText('Salida de la ejecución').textContent).toBe('la última')
    const toggle = button('Intentos anteriores (2)')
    expect(toggle.getAttribute('aria-expanded')).toBe('false')
    expect(screen.queryByRole('list', { name: 'Intentos anteriores (2)' })).toBeNull()
    act(() => user.click(toggle))
    const list = screen.getByRole('list', { name: 'Intentos anteriores (2)' })
    const items = within(list).getAllByRole('button')
    expect(items).toHaveLength(2)
    expect(items[1].textContent).toContain('Los tests no pasan')
    act(() => user.click(items[1]))
    expect(screen.getByLabelText('Salida de la ejecución').textContent).toBe('la primera')
  })

  test('sin canRun no hay "Ejecutar"; en reviewOnly tampoco "Comprobar"', async () => {
    await setup({ canRun: false })
    expect(screen.queryByRole('button', { name: 'Ejecutar' })).toBeNull()
    expect(button('Comprobar')).toBeTruthy()
    cleanup()
    await setup({ kind: 'reviewOnly' })
    expect(screen.queryByRole('button', { name: 'Ejecutar' })).toBeNull()
    expect(screen.queryByRole('button', { name: 'Comprobar' })).toBeNull()
    expect(button('Pedir revisión')).toBeTruthy()
  })

  test('"Pedir revisión" avisa a la página', async () => {
    const { onRequestReview } = await setup()
    act(() => user.click(button('Pedir revisión')))
    expect(onRequestReview).toHaveBeenCalledTimes(1)
  })

  test('sin entorno ofrece reconstruirlo, muestra la etapa y al terminar vuelve a los botones', async () => {
    const { client, exercise } = await setup({ envReady: false })
    const rebuild = vi.spyOn(client, 'startRebuild')
    expect(screen.getByText(/El entorno del ejercicio no está listo/)).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Comprobar' })).toBeNull()
    await act(async () => user.click(button('Reconstruir entorno')))
    expect(rebuild).toHaveBeenCalledTimes(1)
    const id = await runningId(client, exercise.id)
    act(() => client.updateOperation(id, { stage: 'installing' }))
    expect(screen.getByRole('status').textContent).toContain('Instalando dependencias…')
    await act(async () => client.completeOperation(id))
    expect(await screen.findByRole('button', { name: 'Comprobar' })).toBeTruthy()
  })

  test('mientras corre todo está deshabilitado y Cancelar cancela', async () => {
    const { client } = await setup()
    const cancel = vi.spyOn(client, 'cancelOperation')
    await act(async () => user.click(button('Ejecutar')))
    expect(button('Ejecutar').disabled).toBe(true)
    expect(button('Comprobar').disabled).toBe(true)
    await act(async () => user.click(button('Cancelar')))
    expect(cancel).toHaveBeenCalledTimes(1)
    expect(button('Ejecutar').disabled).toBe(false)
  })

  test('una ejecución en curso al entrar se muestra con Cancelar', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise()
    await client.startCheck(exercise.id)
    await renderWithApp(
      <Harness client={client} initial={exercise} save={async () => []} onRequestReview={() => {}} />,
      client,
    )
    expect(await screen.findByRole('button', { name: 'Cancelar' })).toBeTruthy()
    expect(button('Comprobar').disabled).toBe(true)
  })

  test('si la operación falla muestra el error', async () => {
    const { client, exercise } = await setup()
    await act(async () => user.click(button('Comprobar')))
    const id = await runningId(client, exercise.id)
    act(() => client.failOperation(id, { kind: 'docker', message: 'el contenedor no arrancó' }))
    expect(screen.getByRole('alert').textContent).toContain('el contenedor no arrancó')
  })

  test('si no se puede lanzar muestra el error', async () => {
    const { client } = await setup()
    client.failWith('startRun', new AppError('invalidInput', 'el entorno no está listo'))
    await act(async () => user.click(button('Ejecutar')))
    expect(screen.getByRole('alert').textContent).toContain('el entorno no está listo')
    expect(button('Ejecutar').disabled).toBe(false)
  })

  test('con Docker no listo los botones están deshabilitados con el motivo', async () => {
    const client = new FakeClient()
    client.setDocker({ state: 'notRunning', commands: [] })
    const exercise = client.seedExercise()
    await renderWithApp(
      <Harness client={client} initial={exercise} save={async () => []} onRequestReview={() => {}} />,
      client,
    )
    expect(await screen.findByText('Docker no está en marcha.')).toBeTruthy()
    expect(button('Comprobar').disabled).toBe(true)
    expect(button('Ejecutar').disabled).toBe(true)
  })

  test('se puede plegar a una sola barra', async () => {
    await setup({ attempts: [attempt({ output: 'hola' })] })
    const toggle = button('Salida')
    expect(toggle.getAttribute('aria-expanded')).toBe('true')
    act(() => user.click(toggle))
    expect(screen.queryByLabelText('Salida de la ejecución')).toBeNull()
  })
})

import { act, fireEvent, screen, waitFor, within } from '@testing-library/react'
import { createMemoryRouter, RouterProvider } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { FakeClient } from '../api/fakeClient'
import type { Attempt } from '../api/types'
import { renderWithApp } from '../test/renderWithApp'
import ExercisePage from '../pages/ExercisePage'

// Los tests nunca cargan Monaco: el editor es el `<textarea>` de reserva.
vi.mock('./monaco', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./monaco')>()),
  loadMonaco: vi.fn(() => Promise.reject(new Error('sin Monaco'))),
}))

const STARTED = '2026-12-01T10:00:00.000Z'

function check(passed: boolean, createdAt: string): Attempt {
  return {
    id: crypto.randomUUID(),
    kind: 'check',
    passed,
    exitCode: passed ? 0 : 1,
    timedOut: false,
    durationMs: 1000,
    output: '',
    createdAt,
  }
}

async function renderExercise(client: FakeClient, path: string) {
  const router = createMemoryRouter(
    [
      { path: '/repaso', element: <p>repaso de hoy</p> },
      { path: '/learnings/:learningId/practice', element: <p>práctica</p> },
      { path: '/exercises/:exerciseId', element: <ExercisePage /> },
    ],
    { initialEntries: [path] },
  )
  await renderWithApp(<RouterProvider router={router} />, client)
  await screen.findByRole('heading', { level: 1 })
  return router
}

const banner = () => screen.findByRole('region', { name: 'Repasando «Sumar»' })
const grade = (name: RegExp) =>
  within(screen.getByRole('region', { name: 'Repasando «Sumar»' })).getByRole('button', {
    name,
  }) as HTMLButtonElement

function setup(seed: { kind?: 'tested' | 'reviewOnly'; attempts?: Attempt[] } = {}) {
  const client = new FakeClient()
  const exercise = client.seedExercise({ title: 'Sumar', ...seed })
  const concept = client.seedConcept({ exerciseId: exercise.id, reviewStartedAt: STARTED })
  return { client, exercise, concept, path: `/exercises/${exercise.id}?repaso=${concept.id}` }
}

describe('PracticeReviewBanner en la página del ejercicio', () => {
  test('sin ?repaso= no hay aviso', async () => {
    const { client, exercise } = setup()
    await renderExercise(client, `/exercises/${exercise.id}`)
    expect(screen.queryByRole('region', { name: /Repasando/ })).toBeNull()
  })

  test('con tests: Bien y Fácil deshabilitados hasta un "Comprobar" superado tras empezar', async () => {
    // Un "Comprobar" superado de antes del repaso no cuenta.
    const { client, path } = setup({ attempts: [check(true, '2026-12-01T09:00:00.000Z')] })
    await renderExercise(client, path)
    await banner()
    expect(grade(/Otra vez/).disabled).toBe(false)
    expect(grade(/Bien/).disabled).toBe(true)
    expect(grade(/Fácil/).disabled).toBe(true)
  })

  test('con tests: un "Comprobar" superado tras empezar habilita Bien y Fácil', async () => {
    const { client, path } = setup({
      attempts: [check(true, '2026-12-01T11:00:00.000Z'), check(false, '2026-12-01T10:30:00.000Z')],
    })
    await renderExercise(client, path)
    await banner()
    expect(grade(/Bien/).disabled).toBe(false)
    expect(grade(/Fácil/).disabled).toBe(false)
    expect(grade(/Bien/).className).toContain('button--primary')
  })

  test('con tests: al comprobar con éxito se habilitan Bien y Fácil', async () => {
    const { client, exercise, path } = setup()
    // Empieza el repaso ahora, como "Rehacer ejercicio".
    const concept = (await client.listConcepts())[0]
    await client.beginPracticeReview(concept.id)
    await renderExercise(client, path)
    await banner()
    expect(grade(/Bien/).disabled).toBe(true)
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Comprobar' })))
    const op = (await client.listOperations()).find(
      (o) => o.exerciseId === exercise.id && o.kind === 'check' && o.status === 'running',
    )!
    await act(async () => client.completeOperation(op.id, { attempt: { passed: true } }))
    await waitFor(() => expect(grade(/Bien/).disabled).toBe(false))
  })

  test('solo de revisión: los tres activos desde el principio', async () => {
    const { client, path } = setup({ kind: 'reviewOnly' })
    await renderExercise(client, path)
    await banner()
    for (const name of [/Otra vez/, /Bien/, /Fácil/]) expect(grade(name).disabled).toBe(false)
  })

  test('calificar llama una vez, avisa y vuelve a /repaso', async () => {
    const { client, concept, path } = setup()
    const spy = vi.spyOn(client, 'gradeConcept')
    const router = await renderExercise(client, path)
    await banner()
    await act(async () => {
      fireEvent.click(grade(/Otra vez/))
      fireEvent.click(grade(/Otra vez/))
    })
    expect(await screen.findByText('repaso de hoy')).toBeTruthy()
    expect(spy).toHaveBeenCalledTimes(1)
    expect(spy).toHaveBeenCalledWith(concept.id, 'again')
    expect(router.state.location.pathname).toBe('/repaso')
  })

  test('sin hora de inicio, un "Comprobar" superado no habilita Bien ni Fácil', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise({ title: 'Sumar', attempts: [check(true, '2026-12-01T11:00:00.000Z')] })
    const concept = client.seedConcept({ exerciseId: exercise.id })
    await renderExercise(client, `/exercises/${exercise.id}?repaso=${concept.id}`)
    await banner()
    expect(grade(/Otra vez/).disabled).toBe(false)
    expect(grade(/Bien/).disabled).toBe(true)
    expect(grade(/Fácil/).disabled).toBe(true)
  })

  test('ya calificado (no toca hoy ni hay repaso empezado): sin aviso', async () => {
    const { client, concept, path } = setup()
    await client.gradeConcept(concept.id, 'good')
    await renderExercise(client, path)
    await act(async () => {})
    expect(screen.queryByRole('region', { name: /Repasando/ })).toBeNull()
  })

  test('un concepto que ya no está activo o es de otro ejercicio no muestra el aviso', async () => {
    const { client, path } = setup()
    const other = client.seedExercise({ title: 'Otro' })
    const foreign = client.seedConcept({ exerciseId: other.id })
    await renderExercise(client, path.replace(/repaso=.*/, `repaso=${foreign.id}`))
    // Deja que llegue la lista de conceptos.
    await act(async () => {})
    expect(screen.queryByRole('region', { name: /Repasando/ })).toBeNull()
  })
})

import { act, fireEvent, screen, waitFor, within } from '@testing-library/react'
import { createMemoryRouter, RouterProvider, useLocation } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient } from '../api/fakeClient'
import { renderWithApp } from '../test/renderWithApp'
import ReviewPage from './ReviewPage'

/** Muestra la ruta a la que se ha navegado (para comprobar la URL del ejercicio). */
function Where() {
  const { pathname, search } = useLocation()
  return <p>en {pathname + search}</p>
}

async function renderReview(client: FakeClient) {
  const router = createMemoryRouter(
    [
      { path: '/repaso', element: <ReviewPage /> },
      { path: '/repaso/conceptos', element: <p>mis conceptos</p> },
      { path: '/exercises/:exerciseId', element: <Where /> },
    ],
    { initialEntries: ['/repaso'] },
  )
  await renderWithApp(<RouterProvider router={router} />, client)
  await screen.findByRole('heading', { level: 1, name: 'Repaso de hoy' })
  return router
}

const button = (name: string | RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement
const click = (el: HTMLElement) => act(async () => fireEvent.click(el))

/** Tres teóricos con tarjetas, en orden de nombre (mismo plan y fecha). */
function threeTheory(client: FakeClient) {
  const learning = client.seedLearning({ technology: 'Rust' })
  const cards = [
    { question: 'Pregunta A', answer: 'Respuesta A' },
    { question: 'Pregunta B', answer: 'Respuesta B' },
  ]
  return [
    client.seedConcept({ learningId: learning.id, name: 'Alfa', cards, level: 0 }),
    // Un repaso ya hecho: toca la segunda tarjeta. En la caja 2, Bien sube a la 3 (7 días).
    client.seedConcept({ learningId: learning.id, name: 'Beta', cards, level: 2, reviewCount: 1 }),
    client.seedConcept({ learningId: learning.id, name: 'Gamma', cards, level: 4 }),
  ]
}

describe('ReviewPage', () => {
  test('sin pendientes: "Nada que repasar hoy" y enlace a Mis conceptos', async () => {
    const client = new FakeClient()
    await renderReview(client)
    expect(await screen.findByText('Nada que repasar hoy')).toBeTruthy()
    const link = screen.getByRole('link', { name: 'Mis conceptos' })
    expect(link.getAttribute('href')).toBe('/repaso/conceptos')
  })

  test('teórico: pregunta, respuesta, calificar y avanzar hasta el final', async () => {
    const client = new FakeClient()
    const [alfa, beta] = threeTheory(client)
    const grade = vi.spyOn(client, 'gradeConcept')
    const due = vi.spyOn(client, 'dueConcepts')
    await renderReview(client)

    expect(await screen.findByText('1 de 3')).toBeTruthy()
    expect(screen.getByRole('progressbar', { name: 'Repaso de hoy' }).getAttribute('aria-valuenow')).toBe('0')
    expect(screen.getByRole('heading', { name: 'Alfa' })).toBeTruthy()
    expect(screen.getByText('Pregunta A')).toBeTruthy()
    expect(screen.queryByText('Respuesta A')).toBeNull()
    expect(screen.queryByRole('button', { name: /Otra vez/ })).toBeNull()

    await click(button('Mostrar respuesta'))
    expect(screen.getByText('Respuesta A')).toBeTruthy()
    // Caja 0: Otra vez y Bien, mañana; Fácil (caja 2), en 3 días.
    expect(button(/Otra vez/).textContent).toContain('mañana')
    expect(button(/Bien/).textContent).toContain('mañana')
    expect(button(/Fácil/).textContent).toContain('en 3 días')

    // Doble clic: una sola llamada.
    await act(async () => {
      fireEvent.click(button(/Bien/))
      fireEvent.click(button(/Bien/))
    })
    await screen.findByText('2 de 3')
    expect(grade).toHaveBeenCalledTimes(1)
    expect(grade).toHaveBeenCalledWith(alfa.id, 'good')
    expect(screen.getByRole('progressbar', { name: 'Repaso de hoy' }).getAttribute('aria-valuenow')).toBe('1')

    // Beta lleva un repaso: su segunda tarjeta. Caja 2: Bien en 7 días, Fácil en 35.
    expect(screen.getByRole('heading', { name: 'Beta' })).toBeTruthy()
    expect(screen.getByText('Pregunta B')).toBeTruthy()
    await click(button('Mostrar respuesta'))
    expect(button(/Bien/).textContent).toContain('en 7 días')
    expect(button(/Fácil/).textContent).toContain('en 16 días')
    await click(button(/Otra vez/))
    expect(grade).toHaveBeenLastCalledWith(beta.id, 'again')
    await screen.findByText('3 de 3')

    await click(button('Mostrar respuesta'))
    // Caja 4: Fácil se queda en la 5 (35 días).
    expect(button(/Fácil/).textContent).toContain('en 35 días')
    await click(button(/Fácil/))

    expect(await screen.findByText('Repaso hecho por hoy')).toBeTruthy()
    // Alfa (Bien desde la caja 0) y Beta (Otra vez) vuelven mañana.
    expect(screen.getByText('2 vuelven mañana')).toBeTruthy()
    // La lista se pide una vez al entrar.
    expect(due).toHaveBeenCalledTimes(1)
  })

  test('calificar avisa del cambio de los repasos', async () => {
    const client = new FakeClient()
    client.seedConcept({ cards: [{ question: 'P', answer: 'R' }] })
    const changed = vi.fn()
    window.addEventListener('lal:review-changed', changed)
    await renderReview(client)
    await click(await screen.findByRole('button', { name: 'Mostrar respuesta' }))
    await click(button(/Bien/))
    await screen.findByText('Repaso hecho por hoy')
    expect(screen.getByText('1 vuelve mañana')).toBeTruthy()
    expect(changed).toHaveBeenCalledTimes(1)
    window.removeEventListener('lal:review-changed', changed)
  })

  test('tras "Otra vez" el concepto no reaparece en la misma sesión', async () => {
    const client = new FakeClient()
    const learning = client.seedLearning()
    const cards = [{ question: 'P', answer: 'R' }]
    client.seedConcept({ learningId: learning.id, name: 'Primero', cards })
    client.seedConcept({ learningId: learning.id, name: 'Segundo', cards })
    await renderReview(client)
    await screen.findByRole('heading', { name: 'Primero' })
    await click(button('Mostrar respuesta'))
    await click(button(/Otra vez/))
    await screen.findByRole('heading', { name: 'Segundo' })
    await click(button('Mostrar respuesta'))
    await click(button(/Otra vez/))
    expect(await screen.findByText('Repaso hecho por hoy')).toBeTruthy()
    expect(screen.queryByRole('heading', { name: 'Primero' })).toBeNull()
  })

  test('un fallo al calificar se muestra y deja volver a intentarlo', async () => {
    const client = new FakeClient()
    client.seedConcept({ cards: [{ question: 'P', answer: 'R' }] })
    client.failWith('gradeConcept', new AppError('db', 'disco lleno'))
    await renderReview(client)
    await click(await screen.findByRole('button', { name: 'Mostrar respuesta' }))
    await click(button(/Bien/))
    expect(await screen.findByText('disco lleno')).toBeTruthy()
    expect(button(/Bien/).disabled).toBe(false)
    client.clearFailure('gradeConcept')
    await click(button(/Bien/))
    expect(await screen.findByText('Repaso hecho por hoy')).toBeTruthy()
  })

  test('teórico sin tarjetas: "Generar tarjetas" muestra el progreso y luego la pregunta', async () => {
    const client = new FakeClient()
    const concept = client.seedConcept({ name: 'Sin tarjetas' })
    const start = vi.spyOn(client, 'startConceptCards')
    await renderReview(client)
    expect(await screen.findByText('Este concepto aún no tiene tarjetas.')).toBeTruthy()
    await waitFor(() => expect(button('Generar tarjetas').disabled).toBe(false))
    await act(async () => {
      fireEvent.click(button('Generar tarjetas'))
      fireEvent.click(button('Generar tarjetas'))
    })
    expect(start).toHaveBeenCalledTimes(1)
    expect(start).toHaveBeenCalledWith(concept.id)
    expect(await screen.findByRole('progressbar', { name: 'Escribiendo las tarjetas…' })).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Generar tarjetas' })).toBeNull()

    const id = await start.mock.results[0].value
    await act(async () =>
      client.completeOperation(id, { cards: [{ question: '¿Qué es?', answer: 'Esto.' }] }),
    )
    expect(await screen.findByText('¿Qué es?')).toBeTruthy()
    await click(button('Mostrar respuesta'))
    expect(screen.getByText('Esto.')).toBeTruthy()
  })

  test('con las tarjetas ya generándose al entrar, muestra el progreso y no ofrece generarlas', async () => {
    const client = new FakeClient()
    const concept = client.seedConcept({ name: 'En curso' })
    await client.startConceptCards(concept.id)
    await renderReview(client)
    expect(await screen.findByRole('progressbar', { name: 'Escribiendo las tarjetas…' })).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Generar tarjetas' })).toBeNull()
  })

  test('tarjetas terminadas mientras se repasa otro: al llegar, la pregunta y no "Generar tarjetas"', async () => {
    const client = new FakeClient()
    const learning = client.seedLearning()
    client.seedConcept({ learningId: learning.id, name: 'Primero', cards: [{ question: 'P1', answer: 'R1' }] })
    const second = client.seedConcept({ learningId: learning.id, name: 'Segundo' })
    const opId = await client.startConceptCards(second.id)
    const start = vi.spyOn(client, 'startConceptCards')
    await renderReview(client)
    await screen.findByRole('heading', { name: 'Primero' })
    await act(async () =>
      client.completeOperation(opId, { cards: [{ question: 'Pregunta nueva', answer: 'R' }] }),
    )
    await click(button('Mostrar respuesta'))
    await click(button(/Bien/))
    expect(await screen.findByText('Pregunta nueva')).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Generar tarjetas' })).toBeNull()
    expect(start).not.toHaveBeenCalled()
  })

  test('tarjetas terminadas antes de entrar: se releen antes de ofrecer "Generar tarjetas"', async () => {
    const client = new FakeClient()
    const concept = client.seedConcept({ name: 'Recién hecho' })
    const opId = await client.startConceptCards(concept.id)
    // La lista de la sesión es de antes de que acabe la operación.
    const due = await client.dueConcepts()
    vi.spyOn(client, 'dueConcepts').mockResolvedValue(due)
    client.completeOperation(opId, { cards: [{ question: 'Ya escrita', answer: 'R' }] })
    await renderReview(client)
    expect(await screen.findByText('Ya escrita')).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Generar tarjetas' })).toBeNull()
  })

  test('"Saltar" pasa al siguiente sin calificar', async () => {
    const client = new FakeClient()
    const learning = client.seedLearning()
    client.seedConcept({ learningId: learning.id, name: 'Primero' })
    client.seedConcept({ learningId: learning.id, name: 'Segundo', cards: [{ question: 'P2', answer: 'R2' }] })
    const grade = vi.spyOn(client, 'gradeConcept')
    await renderReview(client)
    await click(await screen.findByRole('button', { name: 'Saltar' }))
    expect(await screen.findByText('2 de 2')).toBeTruthy()
    expect(screen.getByText('P2')).toBeTruthy()
    expect(grade).not.toHaveBeenCalled()
  })

  test('teórico sin tarjetas: si no se pueden releer, el error y "Saltar" igualmente', async () => {
    const client = new FakeClient()
    const learning = client.seedLearning()
    client.seedConcept({ learningId: learning.id, name: 'Primero' })
    client.seedConcept({ learningId: learning.id, name: 'Segundo', cards: [{ question: 'P2', answer: 'R2' }] })
    client.failWith('listConcepts', new AppError('db', 'disco roto'))
    await renderReview(client)
    expect((await screen.findByRole('alert')).textContent).toContain('disco roto')
    expect(screen.queryByRole('button', { name: 'Generar tarjetas' })).toBeNull()
    await click(button('Saltar'))
    expect(await screen.findByText('P2')).toBeTruthy()
  })

  test('práctico llamado como su ejercicio: el título no se repite', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise({ title: 'Sumar', goal: 'Escribir una función que sume.' })
    client.seedConcept({ exerciseId: exercise.id })
    await renderReview(client)
    await screen.findByText('Escribir una función que sume.')
    expect(screen.getAllByText('Sumar')).toHaveLength(1)
  })

  test('práctico renombrado: también el título del ejercicio', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise({ title: 'Sumar', goal: 'Escribir una función que sume.' })
    client.seedConcept({ exerciseId: exercise.id, name: 'Sumas con desbordamiento' })
    await renderReview(client)
    await screen.findByText('Escribir una función que sume.')
    expect(screen.getByText('Sumar')).toBeTruthy()
  })

  test('práctico: "Rehacer ejercicio" confirma, restablece y abre el ejercicio en modo repaso', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise({ title: 'Sumar', goal: 'Escribir una función que sume.' })
    const concept = client.seedConcept({ exerciseId: exercise.id })
    const begin = vi.spyOn(client, 'beginPracticeReview')
    const router = await renderReview(client)

    expect(await screen.findByText('Escribir una función que sume.')).toBeTruthy()
    await waitFor(() => expect(button('Rehacer ejercicio').disabled).toBe(false))
    await click(button('Rehacer ejercicio'))
    const group = screen.getByRole('group', { name: 'Rehacer ejercicio' })
    expect(
      within(group).getByText('Se guarda lo que tienes en una copia y vuelves a los archivos de partida.'),
    ).toBeTruthy()
    expect(begin).not.toHaveBeenCalled()
    await click(within(group).getByRole('button', { name: 'Confirmar' }))

    expect(begin).toHaveBeenCalledTimes(1)
    expect(begin).toHaveBeenCalledWith(concept.id)
    expect(await screen.findByText(`en /exercises/${exercise.id}?repaso=${concept.id}`)).toBeTruthy()
    expect(router.state.location.pathname).toBe(`/exercises/${exercise.id}`)
  })

  test('práctico: "Saltar" pasa al siguiente sin calificar ni rehacer', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise({ title: 'Sumar' })
    client.seedConcept({ exerciseId: exercise.id, name: 'Sumar' })
    client.seedConcept({ name: 'Tercero', cards: [{ question: 'P2', answer: 'R2' }] })
    const grade = vi.spyOn(client, 'gradeConcept')
    const begin = vi.spyOn(client, 'beginPracticeReview')
    await renderReview(client)
    await waitFor(() => expect(button('Rehacer ejercicio').disabled).toBe(false))
    await click(button('Saltar'))
    expect(await screen.findByText('2 de 2')).toBeTruthy()
    expect(screen.getByText('P2')).toBeTruthy()
    expect(grade).not.toHaveBeenCalled()
    expect(begin).not.toHaveBeenCalled()
  })

  test('práctico con el ejercicio sin preparar: el motivo y los tres botones', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise({ status: 'outlined' })
    const concept = client.seedConcept({ exerciseId: exercise.id })
    const grade = vi.spyOn(client, 'gradeConcept')
    await renderReview(client)
    expect(
      await screen.findByText(
        'No se puede rehacer ahora: el ejercicio no está listo (Por preparar). Califícate igualmente.',
      ),
    ).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Rehacer ejercicio' })).toBeNull()
    for (const name of [/Otra vez/, /Bien/, /Fácil/]) expect(button(name).disabled).toBe(false)
    await click(button(/Fácil/))
    expect(grade).toHaveBeenCalledWith(concept.id, 'easy')
    expect(await screen.findByText('Repaso hecho por hoy')).toBeTruthy()
  })

  test('práctico sin Docker: el motivo y los tres botones', async () => {
    const client = new FakeClient({ docker: { state: 'notRunning', commands: [] } })
    const exercise = client.seedExercise()
    client.seedConcept({ exerciseId: exercise.id })
    await renderReview(client)
    expect(
      await screen.findByText(
        'No se puede rehacer ahora: Docker no está en marcha. Califícate igualmente.',
      ),
    ).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Rehacer ejercicio' })).toBeNull()
    expect(button(/Bien/).disabled).toBe(false)
  })

  test('práctico sin Docker: "Volver a comprobar" y, ya listo, "Rehacer ejercicio"', async () => {
    const client = new FakeClient({ docker: { state: 'notRunning', commands: [] } })
    const exercise = client.seedExercise()
    client.seedConcept({ exerciseId: exercise.id })
    await renderReview(client)
    const recheck = await screen.findByRole('button', { name: 'Volver a comprobar' })
    client.setDocker({ state: 'ready', version: '29.1', commands: [] })
    await click(recheck)
    await waitFor(() => expect(button('Rehacer ejercicio').disabled).toBe(false))
    expect(screen.queryByText(/No se puede rehacer ahora/)).toBeNull()
  })

  test('práctico sin ejercicio: el motivo y los tres botones, sin "Generar tarjetas"', async () => {
    const client = new FakeClient()
    const concept = client.seedConcept({ kind: 'practice', exerciseId: null })
    const grade = vi.spyOn(client, 'gradeConcept')
    await renderReview(client)
    expect(
      await screen.findByText(
        'No se puede rehacer ahora: el ejercicio ya no existe. Califícate igualmente.',
      ),
    ).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Generar tarjetas' })).toBeNull()
    expect(screen.queryByRole('button', { name: 'Rehacer ejercicio' })).toBeNull()
    await click(button(/Otra vez/))
    expect(grade).toHaveBeenCalledWith(concept.id, 'again')
    expect(await screen.findByText('Repaso hecho por hoy')).toBeTruthy()
  })

  test('práctico: si restablecer falla, el motivo y los tres botones', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise()
    client.seedConcept({ exerciseId: exercise.id })
    client.failWith('beginPracticeReview', new AppError('io', 'sin permiso'))
    const router = await renderReview(client)
    await waitFor(() => expect(button('Rehacer ejercicio').disabled).toBe(false))
    await click(button('Rehacer ejercicio'))
    await click(screen.getByRole('button', { name: 'Confirmar' }))
    expect(
      await screen.findByText(
        'No se puede rehacer ahora: Error al leer o escribir ficheros. Califícate igualmente.',
      ),
    ).toBeTruthy()
    expect(button(/Otra vez/).disabled).toBe(false)
    expect(router.state.location.pathname).toBe('/repaso')
  })
})

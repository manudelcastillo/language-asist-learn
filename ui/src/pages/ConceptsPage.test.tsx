import { act, fireEvent, screen, waitFor, within } from '@testing-library/react'
import { createMemoryRouter, RouterProvider } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { FakeClient } from '../api/fakeClient'
import { localDate } from '../components/reviewDates'
import { renderWithApp } from '../test/renderWithApp'
import ConceptsPage from './ConceptsPage'

async function renderConcepts(client: FakeClient) {
  const router = createMemoryRouter(
    [
      { path: '/repaso', element: <p>repaso</p> },
      { path: '/repaso/conceptos', element: <ConceptsPage /> },
    ],
    { initialEntries: ['/repaso/conceptos'] },
  )
  await renderWithApp(<RouterProvider router={router} />, client)
  await screen.findByRole('heading', { level: 1, name: 'Mis conceptos' })
}

const click = (el: HTMLElement) => act(async () => fireEvent.click(el))
const button = (name: string | RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement
const type = (el: HTMLElement, value: string) => act(async () => fireEvent.change(el, { target: { value } }))

/** Un práctico sugerido, de un ejercicio con título. */
function suggestion(client: FakeClient, reason: 'failedChecks' | 'hint' = 'failedChecks') {
  const exercise = client.seedExercise({ title: 'Ejercicio de bucles' })
  return client.seedConcept({
    exerciseId: exercise.id,
    learningId: exercise.learningId,
    name: 'Bucles',
    status: 'suggested',
    source: 'auto',
    reason,
  })
}

describe('ConceptsPage', () => {
  test('un práctico llamado como su ejercicio muestra la sección, no repite el nombre', async () => {
    const client = new FakeClient()
    const learning = client.seedLearning({ sections: [{ title: 'Bucles y rangos' }] })
    const exercise = client.seedExercise({ learningId: learning.id, title: 'Contar hasta diez' })
    client.seedConcept({ exerciseId: exercise.id, status: 'suggested', source: 'auto', reason: 'hint' })
    client.seedConcept({ exerciseId: client.seedExercise({ learningId: learning.id, title: 'Otro' }).id, name: 'Renombrado' })
    await renderConcepts(client)
    expect(await screen.findByText('Bucles y rangos · Pediste una pista')).toBeTruthy()
    expect(screen.getAllByText(/Contar hasta diez/)).toHaveLength(1)
    expect(screen.getByText(/^Otro · vuelve hoy$/)).toBeTruthy()
  })

  test('sugerencias arriba con su motivo; Añadir y Descartar llaman, refrescan y notifican', async () => {
    const client = new FakeClient()
    const first = suggestion(client)
    const second = suggestion(client, 'hint')
    const accept = vi.spyOn(client, 'acceptConcept')
    const dismiss = vi.spyOn(client, 'dismissConcept')
    const changed = vi.fn()
    window.addEventListener('lal:review-changed', changed)
    await renderConcepts(client)
    const heading = await screen.findByRole('heading', { name: 'Sugerencias' })
    expect(heading).toBeTruthy()
    expect(screen.getByText(/Has fallado varias comprobaciones/)).toBeTruthy()
    expect(screen.getByText(/Pediste una pista/)).toBeTruthy()

    const rows = screen.getAllByRole('listitem')
    await click(within(rows[0]).getByRole('button', { name: /^Añadir/ }))
    expect(accept).toHaveBeenCalledWith(first.id)
    await waitFor(() => expect(screen.getAllByRole('listitem').length).toBe(2))
    expect(changed).toHaveBeenCalledTimes(1)
    // Ya activo: sale de las sugerencias y aparece agrupado con su plan.
    expect(screen.getAllByRole('button', { name: /^Añadir/ }).length).toBe(1)

    await click(button('Descartar «Bucles»'))
    expect(dismiss).toHaveBeenCalledWith(second.id)
    expect(await screen.findByText('1 descartado')).toBeTruthy()
    expect(screen.queryByRole('heading', { name: 'Sugerencias' })).toBeNull()
    expect(changed).toHaveBeenCalledTimes(2)
    window.removeEventListener('lal:review-changed', changed)
  })

  test('activos agrupados por plan, con tipo, cuándo vuelve y caja', async () => {
    const client = new FakeClient()
    const rust = client.seedLearning({ technology: 'Rust' })
    const go = client.seedLearning({ technology: 'Go' })
    client.seedConcept({ learningId: rust.id, name: 'Propiedad', level: 3, dueOn: localDate(0) })
    client.seedConcept({ learningId: rust.id, name: 'Lifetimes', level: 1, dueOn: localDate(1) })
    client.seedConcept({ learningId: go.id, name: 'Canales', level: 5, dueOn: localDate(5) })
    await renderConcepts(client)
    const rustGroup = (await screen.findByRole('heading', { name: 'Rust' })).closest('section')!
    expect(within(rustGroup).getByText(/vuelve hoy/)).toBeTruthy()
    expect(within(rustGroup).getByText(/vuelve mañana/)).toBeTruthy()
    expect(within(rustGroup).getAllByText('Teórico').length).toBe(2)
    const bar = within(rustGroup).getByRole('progressbar', { name: 'Caja 3 de 5' })
    expect(bar.getAttribute('aria-valuenow')).toBe('3')
    expect(bar.getAttribute('aria-valuemax')).toBe('5')
    const goGroup = screen.getByRole('heading', { name: 'Go' }).closest('section')!
    expect(within(goGroup).getByText(/vuelve en 5 días/)).toBeTruthy()
    expect(within(goGroup).queryByText('Propiedad')).toBeNull()
  })

  test('un práctico lleva la píldora "Práctico" y el título de su ejercicio', async () => {
    const client = new FakeClient()
    const exercise = client.seedExercise({ title: 'Ejercicio de bucles' })
    client.seedConcept({ exerciseId: exercise.id, learningId: exercise.learningId, name: 'Bucles' })
    await renderConcepts(client)
    expect(await screen.findByText('Práctico')).toBeTruthy()
    expect(screen.getByText(/Ejercicio de bucles/)).toBeTruthy()
  })

  test('Editar: cambia nombre, nota y tarjetas (añadir, quitar, hasta 3) y guarda', async () => {
    const client = new FakeClient()
    const concept = client.seedConcept({
      name: 'Viejo',
      cards: [
        { question: 'P1', answer: 'R1' },
        { question: 'P2', answer: 'R2' },
      ],
    })
    const update = vi.spyOn(client, 'updateConcept')
    const setCards = vi.spyOn(client, 'setConceptCards')
    await renderConcepts(client)
    await click(await screen.findByRole('button', { name: 'Acciones de Viejo' }))
    await click(screen.getByRole('button', { name: 'Editar' }))

    await type(screen.getByLabelText('Nombre'), 'Nuevo')
    await type(screen.getByLabelText('Nota (opcional)'), 'Mi nota')
    await click(button('Quitar tarjeta 1'))
    expect((screen.getByLabelText('Pregunta 1') as HTMLTextAreaElement).value).toBe('P2')
    await click(button('Añadir tarjeta'))
    await click(button('Añadir tarjeta'))
    expect(screen.queryByRole('button', { name: 'Añadir tarjeta' })).toBeNull()
    // Tarjeta a medias: no se puede guardar.
    await type(screen.getByLabelText('Pregunta 2'), 'P3')
    expect(button('Guardar').disabled).toBe(true)
    await type(screen.getByLabelText('Respuesta 2'), 'R3')
    await click(button('Quitar tarjeta 3'))
    await click(button('Guardar'))

    await waitFor(() => expect(update).toHaveBeenCalledWith(concept.id, 'Nuevo', 'Mi nota'))
    expect(setCards).toHaveBeenCalledWith(concept.id, [
      { question: 'P2', answer: 'R2' },
      { question: 'P3', answer: 'R3' },
    ])
    expect(await screen.findByText('Nuevo')).toBeTruthy()
    expect(screen.queryByLabelText('Nombre')).toBeNull()
  })

  test('guardar solo el nombre no toca las tarjetas (no cancela su generación)', async () => {
    const client = new FakeClient()
    client.seedConcept({ name: 'Uno', cards: [{ question: 'P', answer: 'R' }] })
    const setCards = vi.spyOn(client, 'setConceptCards')
    await renderConcepts(client)
    await click(await screen.findByRole('button', { name: 'Acciones de Uno' }))
    await click(screen.getByRole('button', { name: 'Editar' }))
    await type(screen.getByLabelText('Nombre'), 'Dos')
    await click(button('Guardar'))
    expect(await screen.findByText('Dos')).toBeTruthy()
    expect(setCards).not.toHaveBeenCalled()
  })

  test('el editor avisa si las tarjetas se están generando', async () => {
    const client = new FakeClient()
    const concept = client.seedConcept({ name: 'En curso' })
    await client.startConceptCards(concept.id)
    await renderConcepts(client)
    await click(await screen.findByRole('button', { name: 'Acciones de En curso' }))
    await click(screen.getByRole('button', { name: 'Editar' }))
    expect(screen.getByRole('note').textContent).toMatch(/se cancela la generación/)
  })

  test('teórico sin tarjetas: "Generar tarjetas" solo con clic y una sola vez', async () => {
    const client = new FakeClient()
    const concept = client.seedConcept({ name: 'Vacío' })
    const start = vi.spyOn(client, 'startConceptCards')
    await renderConcepts(client)
    await screen.findByText('Vacío')
    expect(start).not.toHaveBeenCalled()
    await waitFor(() => expect(button('Generar tarjetas de «Vacío»').disabled).toBe(false))
    await act(async () => {
      fireEvent.click(button('Generar tarjetas de «Vacío»'))
      fireEvent.click(button('Generar tarjetas de «Vacío»'))
    })
    expect(start).toHaveBeenCalledTimes(1)
    expect(start).toHaveBeenCalledWith(concept.id)
    expect(await screen.findByRole('progressbar', { name: 'Escribiendo las tarjetas…' })).toBeTruthy()
    expect(screen.queryByRole('button', { name: /^Generar tarjetas/ })).toBeNull()
  })

  test('Reiniciar y Borrar piden confirmación y actúan', async () => {
    const client = new FakeClient()
    const concept = client.seedConcept({
      name: 'Medio',
      level: 4,
      dueOn: localDate(16),
      cards: [{ question: 'P', answer: 'R' }],
    })
    const restart = vi.spyOn(client, 'restartConcept')
    const remove = vi.spyOn(client, 'deleteConcept')
    await renderConcepts(client)
    await click(await screen.findByRole('button', { name: 'Acciones de Medio' }))
    await click(screen.getByRole('button', { name: 'Reiniciar' }))
    expect(restart).not.toHaveBeenCalled()
    await click(screen.getByRole('button', { name: 'Confirmar' }))
    expect(restart).toHaveBeenCalledWith(concept.id)
    expect(await screen.findByText(/vuelve hoy/)).toBeTruthy()
    expect(screen.getByRole('progressbar', { name: 'Caja 0 de 5' })).toBeTruthy()

    await click(screen.getByRole('button', { name: 'Acciones de Medio' }))
    await click(screen.getByRole('button', { name: 'Borrar' }))
    expect(remove).not.toHaveBeenCalled()
    await click(screen.getByRole('button', { name: 'Confirmar' }))
    expect(remove).toHaveBeenCalledWith(concept.id)
    await waitFor(() => expect(screen.queryByText('Medio')).toBeNull())
  })

  test('descartados: contador con "Ver" y "Añadir" los recupera', async () => {
    const client = new FakeClient()
    const dismissed = suggestion(client)
    await client.dismissConcept(dismissed.id)
    const accept = vi.spyOn(client, 'acceptConcept')
    await renderConcepts(client)
    expect(await screen.findByText('1 descartado')).toBeTruthy()
    expect(screen.queryByText('Bucles')).toBeNull()
    await click(button('Ver'))
    expect(screen.getByText('Bucles')).toBeTruthy()
    await click(button('Añadir «Bucles»'))
    expect(accept).toHaveBeenCalledWith(dismissed.id)
    await waitFor(() => expect(screen.queryByText('1 descartado')).toBeNull())
    expect(screen.getByText('Bucles')).toBeTruthy()
  })

  test('sin conceptos: mensaje vacío', async () => {
    await renderConcepts(new FakeClient())
    expect(await screen.findByText(/Aún no tienes conceptos/)).toBeTruthy()
  })

  test('Guardar queda deshabilitado con una tarjeta a medias', async () => {
    const client = new FakeClient()
    client.seedConcept({ name: 'Uno', cards: [{ question: 'P', answer: 'R' }] })
    await renderConcepts(client)
    await click(await screen.findByRole('button', { name: 'Acciones de Uno' }))
    await click(screen.getByRole('button', { name: 'Editar' }))
    expect(button('Guardar').disabled).toBe(false)
    await type(screen.getByLabelText('Respuesta 1'), '')
    expect(button('Guardar').disabled).toBe(true)
  })

  test('un error de la acción se muestra sin sustituir la lista', async () => {
    const client = new FakeClient()
    const concept = client.seedConcept({ name: 'Uno', cards: [{ question: 'P', answer: 'R' }] })
    vi.spyOn(client, 'restartConcept').mockRejectedValueOnce(new Error('fallo de prueba'))
    await renderConcepts(client)
    await click(await screen.findByRole('button', { name: 'Acciones de Uno' }))
    await click(screen.getByRole('button', { name: 'Reiniciar' }))
    await click(screen.getByRole('button', { name: 'Confirmar' }))
    expect(await screen.findByRole('alert')).toBeTruthy()
    expect(screen.getByText(concept.name)).toBeTruthy()
  })

  test('si la generación termina mientras se edita, al volver no ofrece generar de nuevo', async () => {
    const client = new FakeClient()
    const concept = client.seedConcept({ name: 'Vacío' })
    const id = await client.startConceptCards(concept.id)
    const start = vi.spyOn(client, 'startConceptCards')
    await renderConcepts(client)
    await click(await screen.findByRole('button', { name: 'Acciones de Vacío' }))
    await click(screen.getByRole('button', { name: 'Editar' }))
    await act(async () =>
      client.completeOperation(id, { cards: [{ question: 'Ya escrita', answer: 'R' }] }),
    )
    await click(button('Cancelar'))
    await waitFor(() => expect(screen.queryByRole('button', { name: /^Generar tarjetas/ })).toBeNull())
    expect(screen.queryByText('Sin tarjetas todavía.')).toBeNull()
    expect(start).not.toHaveBeenCalled()
    await click(screen.getByRole('button', { name: 'Acciones de Vacío' }))
    await click(screen.getByRole('button', { name: 'Editar' }))
    expect((screen.getByLabelText('Pregunta 1') as HTMLTextAreaElement).value).toBe('Ya escrita')
  })
})

import { act, screen, within } from '@testing-library/react'
import { StrictMode } from 'react'
import { MemoryRouter, Route, Routes, useLocation } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, type LearningSeed } from '../api/fakeClient'
import type { LearningDetail, Operation } from '../api/types'
import { renderWithApp } from '../test/renderWithApp'
import { userShim as user } from '../test/userShim'
import LearningPage from './LearningPage'
import LessonView from './learning/LessonView'

const GRANTED = '2026-11-20T10:30:00Z'

/** Secciones con contenido: la página no genera nada al entrar. */
const WRITTEN: LearningSeed['sections'] = [
  { title: 'Ownership', content: '# Ownership\n\nTexto de ownership.' },
  { title: 'Préstamos', content: '# Préstamos\n\nTexto de préstamos.' },
  { title: 'Traits', content: '# Traits\n\nTexto de traits.' },
]

function LocationProbe() {
  const { search } = useLocation()
  return <p data-testid="search">{search}</p>
}

async function renderPage(client: FakeClient, path: string) {
  await renderWithApp(
    // Como en la app: StrictMode repite los efectos al montar.
    <StrictMode>
      <MemoryRouter initialEntries={[path]}>
        <Routes>
          <Route path="/" element={<p>página de inicio</p>} />
          <Route
            path="/learnings/:learningId"
            element={
              <>
                <LearningPage />
                <LocationProbe />
              </>
            }
          >
            <Route index element={<LessonView />} />
          </Route>
        </Routes>
      </MemoryRouter>
    </StrictMode>,
    client,
  )
  // Espera a que termine la carga inicial: el índice del plan o el aviso de plan no encontrado.
  await screen.findByRole('navigation', { name: 'Secciones' }).catch(() =>
    screen.findByRole('heading', { level: 1, name: 'Plan no encontrado' }),
  )
}

function setup(seed: LearningSeed = {}) {
  const client = new FakeClient()
  const startSection = vi.spyOn(client, 'startSection')
  const learning = client.seedLearning({ technology: 'Rust', sections: WRITTEN, ...seed })
  return { client, learning, startSection }
}

const nav = () => screen.getByRole('navigation', { name: 'Secciones' })
const current = () => within(nav()).getByRole('button', { current: true })
const button = (name: string | RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement
const content = () => screen.getByRole('article')

/** Pulsa `label` y confirma en su grupo de confirmación. */
function confirm(label: string) {
  user.click(button(label))
  const group = screen.getByRole('group', { name: label })
  user.click(within(group).getByRole('button', { name: 'Confirmar' }))
}

/** Emite un fragmento de la sección `sectionId`. */
function emitDelta(client: FakeClient, operationId: string, sectionId: string, delta: string) {
  act(() => client.emit({ type: 'sectionDelta', operationId, sectionId, delta }))
}

/**
 * La operación de sección más reciente que ha creado `startSection`. La
 * generación arranca en un efecto: con la suite cargada puede llegar algo
 * después del primer render, así que se espera a que haya una llamada.
 */
async function lastSectionOp(spy: { mock: { results: { value: unknown }[] } }) {
  await vi.waitFor(() => expect(spy.mock.results.length).toBeGreaterThan(0))
  return (await spy.mock.results.at(-1)!.value) as string
}

/** Abre el menú "⋯" de una fila del índice (si no lo está ya) y devuelve la fila. */
function openMenu(row: HTMLElement) {
  const trigger = within(row).getByRole('button', { name: /^Opciones de la sección/ })
  if (trigger.getAttribute('aria-expanded') !== 'true') user.click(trigger)
  return row
}

describe('LearningPage', () => {
  test('muestra el plan y, sin ?s, elige la primera sección no hecha', async () => {
    const { client, learning } = setup({
      sections: WRITTEN.map((s, i) => ({ ...s, done: i === 0 })),
    })
    await renderPage(client, `/learnings/${learning.id}`)
    // La tecnología es el título de la tarjeta del índice.
    expect(within(nav()).getByRole('heading', { level: 2, name: 'Rust' })).toBeTruthy()
    expect(current().textContent).toContain('Préstamos')
    expect(within(content()).getByRole('heading', { name: 'Préstamos', level: 1 })).toBeTruthy()
    expect(within(content()).getByText('Texto de préstamos.')).toBeTruthy()
    // El "# Préstamos" del contenido queda un nivel por debajo del título de la sección.
    expect(within(content()).getByRole('heading', { name: 'Préstamos', level: 2 })).toBeTruthy()
    expect(screen.getByText('1/3 hechas')).toBeTruthy()
  })

  test('la sección por defecto no se escribe en la URL y marcarla como hecha no salta a otra', async () => {
    const { client, learning } = setup()
    await renderPage(client, `/learnings/${learning.id}`)
    expect(current().textContent).toContain('Ownership')
    // Un efecto que fijara la elección por defecto en la URL podría pisar un
    // clic hecho justo después de cargar.
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)))
    expect(screen.getByTestId('search').textContent).toBe('')
    user.click(button('Marcar como hecha'))
    expect(await screen.findByText('1/3 hechas')).toBeTruthy()
    expect(current().textContent).toContain('Ownership')
  })

  test('quitar la sección elegida por defecto elige la vecina', async () => {
    const { client, learning } = setup()
    await renderPage(client, `/learnings/${learning.id}`)
    const row = within(nav()).getAllByRole('listitem')[0]
    user.click(within(openMenu(row)).getByRole('button', { name: 'Quitar' }))
    user.click(within(row).getByRole('button', { name: 'Confirmar' }))
    await vi.waitFor(() => expect(current().textContent).toContain('Préstamos'))
    expect(within(nav()).getAllByRole('listitem')).toHaveLength(2)
  })

  test('con ?s elige esa sección', async () => {
    const { client, learning } = setup()
    await renderPage(client, `/learnings/${learning.id}?s=${learning.sections[2].id}`)
    expect(current().textContent).toContain('Traits')
  })

  test('un ?s que no es de ninguna sección elige la primera no hecha', async () => {
    const { client, learning } = setup()
    await renderPage(client, `/learnings/${learning.id}?s=otra`)
    expect(current().textContent).toContain('Ownership')
  })

  test('elegir una sección la pone en la URL', async () => {
    const { client, learning } = setup()
    await renderPage(client, `/learnings/${learning.id}`)
    user.click(within(nav()).getByRole('button', { name: /Traits/ }))
    expect(current().textContent).toContain('Traits')
    expect(screen.getByTestId('search').textContent).toBe(`?s=${learning.sections[2].id}`)
    expect(within(content()).getByText('Texto de traits.')).toBeTruthy()
  })

  test('un plan que no existe muestra el aviso y un enlace a Inicio', async () => {
    const client = new FakeClient()
    await renderPage(client, '/learnings/00000000-0000-4000-8000-000000000000')
    expect(screen.getByRole('heading', { level: 1, name: 'Plan no encontrado' })).toBeTruthy()
    user.click(screen.getByRole('link', { name: 'Volver a Inicio' }))
    expect(await screen.findByText('página de inicio')).toBeTruthy()
  })

  test('si la carga falla muestra el error', async () => {
    const { client, learning } = setup()
    client.failWith('getLearning', new AppError('db', 'base de datos bloqueada'))
    await renderWithApp(
      <MemoryRouter initialEntries={[`/learnings/${learning.id}`]}>
        <Routes>
          <Route path="/learnings/:learningId" element={<LearningPage />}>
            <Route index element={<LessonView />} />
          </Route>
        </Routes>
      </MemoryRouter>,
      client,
    )
    expect((await screen.findByRole('alert')).textContent).toContain('base de datos bloqueada')
  })

  test('con contenido no genera nada', async () => {
    const { client, learning, startSection } = setup()
    await renderPage(client, `/learnings/${learning.id}`)
    expect(startSection).not.toHaveBeenCalled()
  })

  test('una sección sin contenido se genera una sola vez y muestra el texto según llega', async () => {
    const { client, learning, startSection } = setup({ sections: [{ title: 'Vacía' }, { title: 'Otra' }] })
    const section = learning.sections[0]
    await renderPage(client, `/learnings/${learning.id}`)
    await vi.waitFor(() => expect(startSection).toHaveBeenCalledTimes(1))
    expect(startSection).toHaveBeenCalledWith(section.id)
    const opId = await lastSectionOp(startSection)
    // El aviso del contenido y el botón de marcar, que queda deshabilitado mientras genera.
    expect(await within(content()).findByText('Generando…', { selector: 'p' })).toBeTruthy()
    expect(button('Generando…').disabled).toBe(true)
    expect(screen.queryByRole('button', { name: 'Marcar como hecha' })).toBeNull()
    expect(within(content()).getByRole('progressbar', { name: 'Generando la sección…' })).toBeTruthy()

    emitDelta(client, opId, section.id, '## Primeros ')
    emitDelta(client, opId, section.id, 'pasos')
    // El texto en streaming se pinta como mucho cada 80 ms: el último llega enseguida.
    expect(await within(content()).findByRole('heading', { name: 'Primeros pasos' })).toBeTruthy()
    expect(within(content()).queryByText('Generando…', { selector: 'p' })).toBeNull()
    expect(button('Generando…').disabled).toBe(true)
    expect(startSection).toHaveBeenCalledTimes(1)

    const getLearning = vi.spyOn(client, 'getLearning')
    act(() => client.completeOperation(opId, { content: '## Guardado\n\nTexto final.' }))
    expect(await within(content()).findByText('Texto final.')).toBeTruthy()
    expect(getLearning).toHaveBeenCalledTimes(1)
    expect(within(content()).queryByRole('progressbar')).toBeNull()
    expect(startSection).toHaveBeenCalledTimes(1)
    // Con el contenido ya guardado se puede marcar.
    expect(button('Marcar como hecha').disabled).toBe(false)
  })

  test('si la generación falla muestra el error, no reintenta sola y "Reintentar" vuelve a generar', async () => {
    const { client, learning, startSection } = setup({ sections: [{ title: 'Vacía' }] })
    await renderPage(client, `/learnings/${learning.id}`)
    const opId = await lastSectionOp(startSection)
    emitDelta(client, opId, learning.sections[0].id, 'parcial')
    act(() => client.failOperation(opId, { kind: 'ai.network', message: 'sin red' }))
    expect(within(content()).getByRole('alert').textContent).toContain('No se puede conectar')
    expect(within(content()).queryByText('parcial')).toBeNull()
    expect(startSection).toHaveBeenCalledTimes(1)

    user.click(button('Reintentar'))
    expect(startSection).toHaveBeenCalledTimes(2)
    expect(await within(content()).findByRole('progressbar')).toBeTruthy()
    expect(within(content()).queryByRole('alert')).toBeNull()
  })

  test('cancelar la generación deja un aviso y "Generar" sin reintentar sola', async () => {
    const { client, learning, startSection } = setup({ sections: [{ title: 'Vacía' }] })
    await renderPage(client, `/learnings/${learning.id}`)
    await lastSectionOp(startSection)
    user.click(await within(content()).findByRole('button', { name: 'Cancelar' }))
    expect(await within(content()).findByText('Generación cancelada')).toBeTruthy()
    expect(startSection).toHaveBeenCalledTimes(1)
    user.click(button('Generar'))
    expect(startSection).toHaveBeenCalledTimes(2)
  })

  test('si startSection falla muestra el error y "Reintentar"', async () => {
    const { client, learning, startSection } = setup({ sections: [{ title: 'Vacía' }] })
    client.failWith('startSection', new AppError('missingApiKey', 'falta la key'))
    await renderPage(client, `/learnings/${learning.id}`)
    expect((await within(content()).findByRole('alert')).textContent).toContain('Falta la API key')
    client.clearFailure('startSection')
    user.click(button('Reintentar'))
    expect(startSection).toHaveBeenCalledTimes(2)
  })

  test('con una generación ya en curso al entrar no lanza otra', async () => {
    const { client, learning, startSection } = setup({ sections: [{ title: 'Vacía' }] })
    await client.startSection(learning.sections[0].id)
    await renderPage(client, `/learnings/${learning.id}`)
    expect(await within(content()).findByRole('progressbar')).toBeTruthy()
    expect(startSection).toHaveBeenCalledTimes(1)
  })

  test('"Regenerar" confirmado genera de nuevo y el contenido anterior sigue visible hasta done', async () => {
    const { client, learning, startSection } = setup()
    const section = learning.sections[0]
    await renderPage(client, `/learnings/${learning.id}`)
    confirm('Regenerar')
    expect(startSection).toHaveBeenCalledWith(section.id)
    const opId = await lastSectionOp(startSection)
    expect(await within(content()).findByText('Regenerando…')).toBeTruthy()
    expect(within(content()).getByText('Texto de ownership.')).toBeTruthy()

    act(() => client.completeOperation(opId, { content: 'Texto nuevo.' }))
    expect(await within(content()).findByText('Texto nuevo.')).toBeTruthy()
    expect(within(content()).queryByText('Texto de ownership.')).toBeNull()
  })

  test('si regenerar falla se conserva el contenido anterior y se ve el error', async () => {
    const { client, learning, startSection } = setup()
    await renderPage(client, `/learnings/${learning.id}`)
    confirm('Regenerar')
    const opId = await lastSectionOp(startSection)
    act(() => client.failOperation(opId, { kind: 'ai.timeout', message: '' }))
    expect(within(content()).getByRole('alert')).toBeTruthy()
    expect(within(content()).getByText('Texto de ownership.')).toBeTruthy()
    expect(startSection).toHaveBeenCalledTimes(1)
  })

  test('"Marcar como hecha" guarda, actualiza el contador y ofrece la siguiente sección', async () => {
    const { client, learning } = setup()
    const setDone = vi.spyOn(client, 'setSectionDone')
    await renderPage(client, `/learnings/${learning.id}`)
    user.click(button('Marcar como hecha'))
    expect(setDone).toHaveBeenCalledWith(learning.sections[0].id, true)
    expect(await screen.findByText('1/3 hechas')).toBeTruthy()
    expect(button('Marcar como pendiente')).toBeTruthy()
    expect(current().textContent).toContain('Ownership')

    user.click(button('Siguiente sección'))
    expect(current().textContent).toContain('Préstamos')
  })

  test('en la última sección no se ofrece "Siguiente sección"', async () => {
    const { client, learning } = setup()
    await renderPage(client, `/learnings/${learning.id}?s=${learning.sections[2].id}`)
    expect(screen.queryByRole('button', { name: 'Siguiente sección' })).toBeNull()
  })

  test('quitar la sección elegida elige la siguiente', async () => {
    const { client, learning } = setup()
    await renderPage(client, `/learnings/${learning.id}?s=${learning.sections[1].id}`)
    const row = within(nav()).getAllByRole('listitem')[1]
    user.click(within(openMenu(row)).getByRole('button', { name: 'Quitar' }))
    user.click(within(row).getByRole('button', { name: 'Confirmar' }))
    await vi.waitFor(() => expect(current().textContent).toContain('Traits'))
    expect(within(nav()).getAllByRole('listitem')).toHaveLength(2)
  })

  test('"Regenerar plan" confirmado pide un plan nuevo y lo muestra', async () => {
    const { client, learning } = setup()
    const regenerate = vi.spyOn(client, 'regeneratePlan')
    await renderPage(client, `/learnings/${learning.id}`)
    confirm('Regenerar plan')
    expect(regenerate).toHaveBeenCalledWith(learning.id)
    expect(await within(nav()).findByText('Rust: parte 1')).toBeTruthy()
    expect(within(nav()).getAllByRole('listitem')).toHaveLength(5)
  })

  test('si "Regenerar plan" falla muestra el error', async () => {
    const { client, learning } = setup()
    client.failWith('regeneratePlan', new AppError('invalidInput', 'entrada no válida: el plan tiene una operación en curso'))
    await renderPage(client, `/learnings/${learning.id}`)
    confirm('Regenerar plan')
    expect((await screen.findByRole('alert')).textContent).toContain('operación en curso')
  })

  test('"Volver a explorar" no aparece en un plan sin repo', async () => {
    const { client, learning } = setup()
    await renderPage(client, `/learnings/${learning.id}`)
    expect(screen.queryByRole('button', { name: 'Volver a explorar' })).toBeNull()
  })

  test('"Volver a explorar" está deshabilitado y explicado sin permiso', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo({ name: 'mi-repo' })
    const learning = client.seedLearning({ repoId: repo.id, sections: WRITTEN })
    await renderPage(client, `/learnings/${learning.id}`)
    await vi.waitFor(() => expect(screen.getByText(/hace falta permiso de lectura/)).toBeTruthy())
    expect(button('Volver a explorar').disabled).toBe(true)
  })

  test('un plan de repo sin notas avisa de que no se exploró, con "Volver a explorar" si hay permiso', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo({ name: 'mi-repo', permissionGrantedAt: GRANTED })
    const learning = client.seedLearning({ repoId: repo.id, sections: WRITTEN })
    await renderPage(client, `/learnings/${learning.id}`)
    const note = await screen.findByText(/se creó sin explorar el repo/)
    expect(note.textContent).toContain('no admite herramientas')
    const actions = screen.getByRole('region', { name: 'Acciones del plan' })
    await vi.waitFor(() =>
      expect(within(actions).getByRole('button', { name: 'Volver a explorar' })).toHaveProperty('disabled', false),
    )
  })

  test('el aviso de plan sin explorar no sale con notas del repo ni sin repo', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo({ name: 'mi-repo', permissionGrantedAt: GRANTED })
    const explored = client.seedLearning({ repoId: repo.id, hasRepoNotes: true, sections: WRITTEN })
    await renderPage(client, `/learnings/${explored.id}`)
    await vi.waitFor(() => expect(button('Volver a explorar').disabled).toBe(false))
    expect(screen.queryByText(/se creó sin explorar el repo/)).toBeNull()
  })

  test('el aviso de plan sin explorar no sale en un plan sin repo', async () => {
    const { client, learning } = setup()
    await renderPage(client, `/learnings/${learning.id}`)
    expect(screen.queryByText(/se creó sin explorar el repo/)).toBeNull()
  })

  test('volver a explorar muestra el progreso, bloquea la generación y al terminar recarga', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo({ name: 'mi-repo', permissionGrantedAt: GRANTED })
    const learning = client.seedLearning({ repoId: repo.id, sections: WRITTEN })
    const reexplore = vi.spyOn(client, 'reexploreLearning')
    const startSection = vi.spyOn(client, 'startSection')
    await renderPage(client, `/learnings/${learning.id}`)
    await vi.waitFor(() => expect(button('Volver a explorar').disabled).toBe(false))
    confirm('Volver a explorar')
    expect(reexplore).toHaveBeenCalledWith(learning.id)
    const opId = (await reexplore.mock.results[0].value) as string

    expect(await screen.findByRole('progressbar', { name: 'Explorando el repositorio…' })).toBeTruthy()
    expect(button('Regenerar').disabled).toBe(true)
    expect(button('Regenerar plan').disabled).toBe(true)
    expect(within(openMenu(within(nav()).getAllByRole('listitem')[0])).getByRole('button', { name: 'Quitar' })).toHaveProperty('disabled', true)

    act(() => client.completeOperation(opId))
    expect(await within(nav()).findByText('Rust: parte 1')).toBeTruthy()
    // La sección elegida del plan nuevo no tiene contenido: ahora sí se genera.
    await vi.waitFor(() => expect(startSection).toHaveBeenCalledTimes(1))
  })

  test('"Borrar plan" confirmado borra y vuelve a Inicio', async () => {
    const { client, learning } = setup()
    const remove = vi.spyOn(client, 'deleteLearning')
    await renderPage(client, `/learnings/${learning.id}`)
    confirm('Borrar plan')
    expect(remove).toHaveBeenCalledWith(learning.id)
    expect(await screen.findByText('página de inicio')).toBeTruthy()
  })

  test('el pie muestra los tokens del plan y, tras generar, los de la sección', async () => {
    const { client, learning, startSection } = setup({
      sections: [{ title: 'Vacía' }],
      usage: { inputTokens: 10000, cachedInputTokens: 2000, outputTokens: 345 },
    })
    await renderPage(client, `/learnings/${learning.id}`)
    expect(screen.getByText('12.345 tokens')).toBeTruthy()
    const opId = await lastSectionOp(startSection)
    act(() =>
      client.completeOperation(opId, {
        usage: { inputTokens: 20000, cachedInputTokens: 0, outputTokens: 1000 },
      }),
    )
    expect(await screen.findByText('33.345 tokens')).toBeTruthy()
    expect(screen.getByText('esta sección: 21.000')).toBeTruthy()
  })

  test('un intento fallido de una visita anterior no se repite solo al volver: queda "Reintentar"', async () => {
    // Las operaciones terminadas siguen unos minutos en el almacén. Por coste,
    // una generación fallida o cancelada no se relanza sola al volver a la
    // página: el usuario decide con "Reintentar".
    const client = new FakeClient()
    const learning = client.seedLearning({ sections: [{ title: 'Vacía' }] })
    const opId = await client.startSection(learning.sections[0].id)
    client.failOperation(opId, { kind: 'ai.network', message: 'sin red' })
    const startSection = vi.spyOn(client, 'startSection')
    await renderPage(client, `/learnings/${learning.id}`)
    expect((await within(content()).findByRole('alert')).textContent).toContain('No se puede conectar')
    expect(button('Reintentar')).toBeTruthy()
    expect(startSection).not.toHaveBeenCalled()
  })

  test('dos clics seguidos en "Reintentar" lanzan una sola generación', async () => {
    const { client, learning, startSection } = setup({ sections: [{ title: 'Vacía' }] })
    await renderPage(client, `/learnings/${learning.id}`)
    const opId = await lastSectionOp(startSection)
    act(() => client.failOperation(opId, { kind: 'ai.network', message: 'sin red' }))
    // El core aún no ha avisado de la operación nueva.
    startSection.mockImplementation(() => new Promise<string>(() => {}))
    const retry = button('Reintentar')
    user.click(retry)
    user.click(retry)
    expect(startSection).toHaveBeenCalledTimes(2)
    expect(retry.disabled).toBe(true)
  })

  test('con la lista de operaciones aún sin cargar no genera; si trae una en curso, la muestra', async () => {
    const client = new FakeClient()
    const learning = client.seedLearning({ sections: [{ title: 'Vacía' }] })
    await client.startSection(learning.sections[0].id)
    const listed = await client.listOperations()
    let resolveList: (ops: Operation[]) => void = () => {}
    vi.spyOn(client, 'listOperations').mockReturnValue(
      new Promise((resolve) => {
        resolveList = resolve
      }),
    )
    const startSection = vi.spyOn(client, 'startSection')
    await renderPage(client, `/learnings/${learning.id}`)
    expect(startSection).not.toHaveBeenCalled()
    await act(async () => resolveList(listed))
    expect(await within(content()).findByRole('progressbar')).toBeTruthy()
    expect(startSection).not.toHaveBeenCalled()
  })

  test('una generación terminada antes de entrar, cargada tarde, no recarga ni cuenta como de esta visita', async () => {
    const client = new FakeClient()
    const learning = client.seedLearning({ sections: [{ title: 'Escrita' }] })
    const opId = await client.startSection(learning.sections[0].id)
    client.completeOperation(opId, {
      content: 'Ya escrita.',
      usage: { inputTokens: 20000, cachedInputTokens: 0, outputTokens: 1000 },
    })
    const listed = await client.listOperations()
    let resolveList: (ops: Operation[]) => void = () => {}
    vi.spyOn(client, 'listOperations').mockReturnValue(
      new Promise((resolve) => {
        resolveList = resolve
      }),
    )
    const getLearning = vi.spyOn(client, 'getLearning')
    await renderPage(client, `/learnings/${learning.id}`)
    await act(async () => resolveList(listed))
    expect(within(content()).getByText('Ya escrita.')).toBeTruthy()
    expect(getLearning).toHaveBeenCalledTimes(1)
    expect(screen.queryByText(/esta sección/)).toBeNull()
  })

  test('al terminar la exploración no genera la sección vieja mientras recarga el plan', async () => {
    const client = new FakeClient()
    const repo = client.seedRepo({ name: 'mi-repo', permissionGrantedAt: GRANTED })
    const learning = client.seedLearning({ repoId: repo.id, sections: [{ title: 'Vacía' }] })
    const opId = await client.reexploreLearning(learning.id)
    const startSection = vi.spyOn(client, 'startSection')
    await renderPage(client, `/learnings/${learning.id}`)
    expect(await screen.findByRole('progressbar', { name: 'Explorando el repositorio…' })).toBeTruthy()
    expect(startSection).not.toHaveBeenCalled()

    // La recarga tras la exploración tarda: en ese hueco aún se ve el plan viejo.
    const realGetLearning = client.getLearning.bind(client)
    let resolveReload: () => void = () => {}
    vi.spyOn(client, 'getLearning').mockImplementation(
      (id) =>
        new Promise<LearningDetail>((resolve, reject) => {
          resolveReload = () => void realGetLearning(id).then(resolve, reject)
        }),
    )
    act(() => client.completeOperation(opId))
    await act(async () => {})
    expect(startSection).not.toHaveBeenCalled()

    await act(async () => resolveReload())
    expect(await within(nav()).findByText('Rust: parte 1')).toBeTruthy()
    await vi.waitFor(() => expect(startSection).toHaveBeenCalledTimes(1))
    expect(startSection).not.toHaveBeenCalledWith(learning.sections[0].id)
  })

  describe('práctica', () => {
    test('bajo la sección con contenido se ofrece "Practicar"', async () => {
      const { client, learning } = setup()
      await renderPage(client, `/learnings/${learning.id}`)
      expect(button('Practicar')).toBeTruthy()
    })

    test('los ejercicios sin sección salen en su bloque y se pueden borrar (la carpeta se conserva)', async () => {
      const { client, learning } = setup()
      client.seedExercise({ learningId: learning.id, sectionId: null, title: 'Huérfano' })
      const deleteExercise = vi.spyOn(client, 'deleteExercise')
      await renderPage(client, `/learnings/${learning.id}`)
      const block = screen.getByRole('region', { name: 'Ejercicios de secciones anteriores' })
      expect(within(block).getByRole('link', { name: 'Huérfano' })).toBeTruthy()
      expect(within(block).getByText('Listo')).toBeTruthy()

      user.click(within(block).getByRole('button', { name: 'Borrar' }))
      const group = within(block).getByRole('group', { name: 'Borrar' })
      expect(group.textContent).toContain('La carpeta de archivos se conserva en')
      user.click(within(group).getByRole('button', { name: 'Confirmar' }))

      await vi.waitFor(() => expect(deleteExercise).toHaveBeenCalledTimes(1))
      await vi.waitFor(() =>
        expect(screen.queryByRole('region', { name: 'Ejercicios de secciones anteriores' })).toBeNull(),
      )
    })

    test('sin ejercicios huérfanos el bloque no aparece', async () => {
      const { client, learning } = setup()
      client.seedExercise({ learningId: learning.id })
      await renderPage(client, `/learnings/${learning.id}`)
      expect(screen.queryByRole('region', { name: 'Ejercicios de secciones anteriores' })).toBeNull()
    })

    test('"Regenerar plan" y "Volver a explorar" dicen cuántos ejercicios quedarán sin sección', async () => {
      const { client, learning } = setup()
      client.seedExercise({ learningId: learning.id })
      client.seedExercise({ learningId: learning.id })
      client.seedExercise({ learningId: learning.id, sectionId: null })
      await renderPage(client, `/learnings/${learning.id}`)
      user.click(button('Regenerar plan'))
      const group = screen.getByRole('group', { name: 'Regenerar plan' })
      expect(group.textContent).toContain('2 ejercicios se quedarán sin sección')
    })

    test('sin ejercicios con sección la confirmación no menciona ejercicios', async () => {
      const { client, learning } = setup()
      await renderPage(client, `/learnings/${learning.id}`)
      user.click(button('Regenerar plan'))
      expect(screen.getByRole('group', { name: 'Regenerar plan' }).textContent).not.toContain('sin sección')
    })

    test('"Volver a explorar" también dice cuántos ejercicios quedarán sin sección', async () => {
      const client = new FakeClient()
      const repo = client.seedRepo({ name: 'mi-repo', permissionGrantedAt: GRANTED })
      const learning = client.seedLearning({ repoId: repo.id, sections: WRITTEN })
      client.seedExercise({ learningId: learning.id })
      await renderPage(client, `/learnings/${learning.id}`)
      await vi.waitFor(() => expect(button('Volver a explorar').disabled).toBe(false))
      user.click(button('Volver a explorar'))
      expect(screen.getByRole('group', { name: 'Volver a explorar' }).textContent).toContain(
        '1 ejercicio se quedará sin sección',
      )
    })

    test('mientras un ejercicio trabaja, también "Volver a explorar" está deshabilitado', async () => {
      const client = new FakeClient()
      const repo = client.seedRepo({ name: 'mi-repo', permissionGrantedAt: GRANTED })
      const learning = client.seedLearning({ repoId: repo.id, sections: WRITTEN })
      const exercise = client.seedExercise({ learningId: learning.id, status: 'outlined' })
      await renderPage(client, `/learnings/${learning.id}`)
      await vi.waitFor(() => expect(button('Volver a explorar').disabled).toBe(false))
      await act(async () => {
        await client.startExercise(exercise.id)
      })
      expect(button('Volver a explorar').disabled).toBe(true)
      expect(button('Regenerar plan').disabled).toBe(true)
    })

    test('cambiar de sección y volver mientras se proponen ejercicios no permite una segunda petición', async () => {
      const { client, learning } = setup()
      let release: () => void = () => {}
      const propose = vi.spyOn(client, 'proposeExercises').mockImplementation(
        () => new Promise((resolve) => (release = () => resolve([]))),
      )
      await renderPage(client, `/learnings/${learning.id}`)
      user.click(button('Practicar'))
      expect(button(/Preparando ejercicios/).disabled).toBe(true)

      user.click(within(nav()).getByRole('button', { name: /Préstamos/ }))
      expect(button('Practicar').disabled).toBe(false)
      user.click(within(nav()).getByRole('button', { name: /Ownership/ }))
      expect(button(/Preparando ejercicios/).disabled).toBe(true)
      expect(propose).toHaveBeenCalledTimes(1)

      await act(async () => release())
      await vi.waitFor(() => expect(button('Practicar').disabled).toBe(false))
    })

    test('al volver con una propuesta en curso (empezada en otra visita) "Practicar" sigue ocupado y se recarga al terminar', async () => {
      const { client, learning } = setup()
      const section = learning.sections[0].id
      client.proposingSections.add(section)
      const propose = vi.spyOn(client, 'proposeExercises')
      await renderPage(client, `/learnings/${learning.id}`)
      expect(button(/Preparando ejercicios/).disabled).toBe(true)

      // Termina la petición de la otra visita: el core suelta la sección y guarda los esquemas.
      client.proposingSections.delete(section)
      client.seedExercise({ learningId: learning.id, sectionId: section, title: 'Llegó después' })
      expect(await screen.findByRole('link', { name: 'Llegó después' }, { timeout: 5000 })).toBeTruthy()
      expect(button('Otros ejercicios').disabled).toBe(false)
      expect(propose).not.toHaveBeenCalled()
    })

    test('mientras un ejercicio se prepara, regenerar el plan está deshabilitado y se explica', async () => {
      const { client, learning } = setup()
      const exercise = client.seedExercise({ learningId: learning.id, status: 'outlined' })
      await renderPage(client, `/learnings/${learning.id}`)
      expect(button('Regenerar plan').disabled).toBe(false)
      await act(async () => {
        await client.startExercise(exercise.id)
      })
      expect(button('Regenerar plan').disabled).toBe(true)
      expect(screen.getByText(/Hay un ejercicio en marcha/)).toBeTruthy()
    })
  })
})

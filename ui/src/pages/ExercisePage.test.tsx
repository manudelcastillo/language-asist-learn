import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react'
import { StrictMode } from 'react'
import { createMemoryRouter, RouterProvider } from 'react-router'
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, makeProfileInput, type ExerciseSeed } from '../api/fakeClient'
import { renderWithApp } from '../test/renderWithApp'
import { userShim as user } from '../test/userShim'
import Layout from '../components/Layout'
import ExercisePage from './ExercisePage'
import { AUTOSAVE_DELAY_MS } from './useExerciseFiles'

// Los tests nunca cargan Monaco: el editor es el `<textarea>` de reserva.
vi.mock('../components/monaco', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../components/monaco')>()),
  loadMonaco: vi.fn(() => Promise.reject(new Error('sin Monaco'))),
}))

function setup(seed: ExerciseSeed = {}) {
  const client = new FakeClient()
  const learning = client.seedLearning({ technology: 'Python' })
  const exercise = client.seedExercise({
    learningId: learning.id,
    title: 'Sumar',
    goal: 'Escribir una función que sume.',
    difficulty: 'easy',
    files: { 'src/main.py': 'def suma(a, b):\n    pass\n', 'src/util.py': 'X = 1\n' },
    ...seed,
  })
  const startExercise = vi.spyOn(client, 'startExercise')
  const write = vi.spyOn(client, 'writeExerciseFile')
  return { client, learning, exercise, startExercise, write }
}

async function renderPage(client: FakeClient, exerciseId: string) {
  // Router de datos, como en la app: la página bloquea la salida con cambios sin guardar.
  // Dentro del marco, como en la app: las migas de la cabecera llevan de vuelta.
  if (!(await client.getProfile())) await client.saveProfile(makeProfileInput())
  const router = createMemoryRouter(
    [
      {
        element: <Layout />,
        children: [
          { path: '/', element: <p>página de inicio</p> },
          { path: '/learnings/:learningId', element: <p>página del plan</p> },
          { path: '/learnings/:learningId/practice', element: <p>práctica de la sección</p> },
          { path: '/exercises/:exerciseId', element: <ExercisePage /> },
        ],
      },
    ],
    { initialEntries: [`/exercises/${exerciseId}`] },
  )
  await renderWithApp(
    <StrictMode>
      <RouterProvider router={router} />
    </StrictMode>,
    client,
  )
  await screen.findByRole('heading', { level: 1 })
  return router
}

/** Las migas de la cabecera ("Dónde estás"). */
const crumbs = () => screen.getByRole('navigation', { name: 'Dónde estás' })
const crumb = (name: string | RegExp) => within(crumbs()).getByRole('link', { name })
const button = (name: string | RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement
const editor = (path: string) => screen.getByRole('textbox', { name: path }) as HTMLTextAreaElement
const tabs = () => screen.getByRole('tablist', { name: 'Archivos abiertos' })

/** El id de la operación `prepare` en curso del ejercicio. */
async function preparationId(client: FakeClient, exerciseId: string) {
  // El clic arranca la preparación de forma asíncrona: espera a que exista.
  return waitFor(async () => {
    const ops = await client.listOperations()
    return ops.find((op) => op.exerciseId === exerciseId && op.status === 'running')!.id
  })
}

async function flushAll() {
  await act(async () => {
    for (let i = 0; i < 10; i++) await vi.advanceTimersByTimeAsync(0)
  })
}

describe('ExercisePage: cabecera', () => {
  test('título con su número, dificultad, estado y migas hasta la práctica de su sección', async () => {
    const { client, learning, exercise } = setup()
    await renderPage(client, exercise.id)
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Ejercicio 1 · Sumar')
    expect(screen.getByText('Fácil')).toBeTruthy()
    expect(screen.getByText('Listo')).toBeTruthy()
    const section = learning.sections.find((s) => s.id === exercise.sectionId)!
    expect((await within(crumbs()).findByRole('link', { name: learning.technology })).getAttribute('href')).toBe(
      `/learnings/${learning.id}`,
    )
    expect(crumb(section.title).getAttribute('href')).toBe(`/learnings/${learning.id}?s=${section.id}`)
    expect(crumb('Práctica').getAttribute('href')).toBe(`/learnings/${learning.id}/practice?s=${section.id}`)
    expect(within(crumbs()).getByText('Ejercicio 1').getAttribute('aria-current')).toBe('page')
  })

  test('un ejercicio sin sección lleva por las migas a su plan, donde se lista', async () => {
    const { client, learning, exercise } = setup({ sectionId: null })
    await renderPage(client, exercise.id)
    expect((await within(crumbs()).findByRole('link', { name: learning.technology })).getAttribute('href')).toBe(
      `/learnings/${learning.id}`,
    )
    expect(within(crumbs()).queryByRole('link', { name: 'Práctica' })).toBeNull()
  })

  test('si el plan ya no existe, las migas solo llevan a Inicio', async () => {
    const { client, learning, exercise } = setup()
    client.failWith('getLearning', new AppError('notFound', 'no encontrado: plan'))
    await renderPage(client, exercise.id)
    await act(async () => {})
    expect(within(crumbs()).queryByRole('link', { name: learning.technology })).toBeNull()
    expect(crumb('LIA').getAttribute('href')).toBe('/')
    expect(within(crumbs()).getByText('Ejercicio 1')).toBeTruthy()
  })

  test('un ejercicio que no existe muestra el aviso', async () => {
    const { client } = setup()
    await renderPage(client, crypto.randomUUID())
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Ejercicio no encontrado')
  })
})

describe('ExercisePage: sin preparar', () => {
  test('muestra el objetivo y "Preparar ejercicio" sin preparar nada al entrar', async () => {
    const { client, exercise, startExercise } = setup({ status: 'outlined' })
    await renderPage(client, exercise.id)
    expect(screen.getByText('Escribir una función que sume.')).toBeTruthy()
    const prepare = (await screen.findByRole('button', { name: 'Preparar ejercicio' })) as HTMLButtonElement
    // Se habilita cuando llegan el estado de Docker y las operaciones.
    await vi.waitFor(() => expect(prepare.disabled).toBe(false))
    expect(startExercise).not.toHaveBeenCalled()
  })

  test('el botón prepara una sola vez y muestra cada etapa traducida', async () => {
    const { client, exercise, startExercise } = setup({ status: 'outlined' })
    await renderPage(client, exercise.id)
    const prepare = await screen.findByRole('button', { name: 'Preparar ejercicio' })
    await act(async () => {
      user.click(prepare)
      user.click(prepare)
    })
    expect(startExercise).toHaveBeenCalledTimes(1)
    const id = await preparationId(client, exercise.id)
    const stages = [
      [{ stage: 'generating' }, 'Generando el ejercicio…'],
      [{ stage: 'pullingImage', percent: 42 }, 'Descargando la imagen… 42 %'],
      [{ stage: 'installing' }, 'Instalando dependencias…'],
      [{ stage: 'verifying' }, 'Verificando que funciona…'],
      [{ stage: 'repairing' }, 'Corrigiendo el ejercicio…'],
    ] as const
    for (const [change, text] of stages) {
      act(() => client.updateOperation(id, { percent: null, ...change }))
      expect(screen.getByRole('status').textContent).toContain(text)
    }
    expect(screen.queryByRole('button', { name: 'Preparar ejercicio' })).toBeNull()
  })

  test('al terminar se recarga y aparece el ejercicio con su árbol', async () => {
    const { client, exercise } = setup({ status: 'outlined' })
    await renderPage(client, exercise.id)
    await act(async () => user.click(await screen.findByRole('button', { name: 'Preparar ejercicio' })))
    const id = await preparationId(client, exercise.id)
    await act(async () => client.completeOperation(id, { prepare: { files: { 'app.py': 'x = 1\n' } } }))
    expect(await screen.findByRole('navigation', { name: 'Archivos' })).toBeTruthy()
    expect(await screen.findByRole('textbox', { name: 'app.py' })).toBeTruthy()
  })

  test('al terminar no vuelve a ofrecer "Preparar ejercicio"; si la recarga falla, "Recargar"', async () => {
    const { client, exercise } = setup({ status: 'outlined' })
    await renderPage(client, exercise.id)
    await act(async () => user.click(await screen.findByRole('button', { name: 'Preparar ejercicio' })))
    const id = await preparationId(client, exercise.id)
    client.failWith('getExercise', new AppError('io', 'disco no disponible'))
    await act(async () => client.completeOperation(id))
    expect(screen.queryByRole('button', { name: 'Preparar ejercicio' })).toBeNull()
    expect(screen.queryByRole('button', { name: 'Reintentar' })).toBeNull()
    expect(screen.getByRole('alert').textContent).toContain('disco no disponible')
    client.clearFailure('getExercise')
    await act(async () => user.click(button('Recargar')))
    expect(await screen.findByRole('navigation', { name: 'Archivos' })).toBeTruthy()
  })

  test('si falla muestra el error y "Reintentar" vuelve a preparar', async () => {
    const { client, exercise, startExercise } = setup({ status: 'outlined' })
    await renderPage(client, exercise.id)
    await act(async () => user.click(await screen.findByRole('button', { name: 'Preparar ejercicio' })))
    const id = await preparationId(client, exercise.id)
    act(() => client.failOperation(id, { kind: 'ai.truncated', message: 'cortada' }))
    expect(screen.getByRole('alert').textContent).toContain('se ha cortado')
    await act(async () => user.click(button('Reintentar')))
    expect(startExercise).toHaveBeenCalledTimes(2)
  })

  test('un ejercicio que no se pudo verificar muestra su nota y "Reintentar"', async () => {
    const { client, exercise } = setup({ status: 'failed', note: 'los tests no fallan sin la solución' })
    await renderPage(client, exercise.id)
    expect(screen.getByText(/los tests no fallan sin la solución/)).toBeTruthy()
    expect(await screen.findByRole('button', { name: 'Reintentar' })).toBeTruthy()
  })

  test('una preparación en curso al entrar se muestra y se puede cancelar', async () => {
    const { client, exercise, startExercise } = setup({ status: 'outlined' })
    await client.startExercise(exercise.id)
    startExercise.mockClear()
    const cancel = vi.spyOn(client, 'cancelOperation')
    await renderPage(client, exercise.id)
    await screen.findByRole('button', { name: 'Cancelar' })
    expect(screen.getByText('Preparando…')).toBeTruthy()
    await act(async () => user.click(button('Cancelar')))
    expect(cancel).toHaveBeenCalledTimes(1)
    expect(await screen.findByText(/Preparación cancelada/)).toBeTruthy()
    expect(button('Preparar ejercicio').disabled).toBe(false)
    expect(startExercise).not.toHaveBeenCalled()
  })

  test('un error al cancelar se muestra en línea', async () => {
    const { client, exercise } = setup({ status: 'outlined' })
    await client.startExercise(exercise.id)
    client.failWith('cancelOperation', new AppError('internal', 'no se pudo'))
    await renderPage(client, exercise.id)
    await act(async () => user.click(await screen.findByRole('button', { name: 'Cancelar' })))
    expect(screen.getByRole('alert').textContent).toContain('no se pudo')
  })

  test('con Docker no listo el botón está deshabilitado con la explicación', async () => {
    const { client, exercise } = setup({ status: 'outlined' })
    client.setDocker({ state: 'notRunning', commands: [] })
    await renderPage(client, exercise.id)
    expect(await screen.findByText('Docker no está en marcha.')).toBeTruthy()
    expect(button('Preparar ejercicio').disabled).toBe(true)
  })
})

describe('ExercisePage: preparado', () => {
  afterEach(() => {
    vi.useRealTimers()
  })

  async function ready() {
    const ctx = setup()
    await renderPage(ctx.client, ctx.exercise.id)
    await screen.findByRole('textbox', { name: 'src/main.py' })
    return ctx
  }

  test('muestra el enunciado, el árbol y el primer archivo abierto', async () => {
    const { exercise } = await ready()
    const statement = screen.getByRole('tabpanel', { name: 'Enunciado' })
    expect(within(statement).getByRole('heading', { name: 'Sumar' })).toBeTruthy()
    expect(within(tabs()).getByRole('tab', { name: /main\.py/ }).getAttribute('aria-selected')).toBe('true')
    expect(editor('src/main.py').value).toContain('def suma')
    expect(exercise.statement).toContain('Sumar')
  })

  test('abrir un archivo del árbol lo muestra en otra pestaña', async () => {
    await ready()
    const nav = screen.getByRole('navigation', { name: 'Archivos' })
    await act(async () => user.click(within(nav).getByRole('button', { name: 'util.py' })))
    expect(editor('src/util.py').value).toBe('X = 1\n')
    expect(within(tabs()).getAllByRole('tab')).toHaveLength(2)
  })

  test('editar marca la pestaña sin guardar y guarda una vez 800 ms después', async () => {
    const { write } = await ready()
    vi.useFakeTimers()
    fireEvent.change(editor('src/main.py'), { target: { value: 'nuevo' } })
    expect(within(tabs()).getByRole('tab', { name: /main\.py/ }).textContent).toContain('sin guardar')
    await act(async () => {
      await vi.advanceTimersByTimeAsync(AUTOSAVE_DELAY_MS - 1)
    })
    expect(write).not.toHaveBeenCalled()
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1)
    })
    await flushAll()
    expect(write).toHaveBeenCalledTimes(1)
    expect(within(tabs()).getByRole('tab', { name: /main\.py/ }).textContent).not.toContain('sin guardar')
  })

  test('Ctrl+S guarda ya', async () => {
    const { write } = await ready()
    vi.useFakeTimers()
    fireEvent.change(editor('src/main.py'), { target: { value: 'nuevo' } })
    fireEvent.keyDown(editor('src/main.py'), { key: 's', ctrlKey: true })
    await flushAll()
    expect(write).toHaveBeenCalledTimes(1)
  })

  test('cambiar de pestaña guarda lo pendiente', async () => {
    const { write, exercise } = await ready()
    const nav = screen.getByRole('navigation', { name: 'Archivos' })
    await act(async () => user.click(within(nav).getByRole('button', { name: 'util.py' })))
    vi.useFakeTimers()
    fireEvent.change(editor('src/util.py'), { target: { value: 'Y = 2\n' } })
    act(() => user.click(within(tabs()).getByRole('tab', { name: /main\.py/ })))
    await flushAll()
    expect(write).toHaveBeenCalledWith(exercise.id, 'src/util.py', 'Y = 2\n')
  })

  test('cerrar una pestaña (también con el botón central) guarda y la quita', async () => {
    const { write } = await ready()
    fireEvent.change(editor('src/main.py'), { target: { value: 'cerrado' } })
    await act(async () => user.click(button('Cerrar main.py')))
    expect(write).toHaveBeenCalledTimes(1)
    expect(within(tabs()).queryAllByRole('tab')).toHaveLength(0)
    const nav = screen.getByRole('navigation', { name: 'Archivos' })
    await act(async () => user.click(within(nav).getByRole('button', { name: 'util.py' })))
    const tab = within(tabs()).getByRole('tab', { name: /util\.py/ })
    await act(async () => {
      fireEvent(tab, new MouseEvent('auxclick', { bubbles: true, button: 1 }))
    })
    expect(within(tabs()).queryAllByRole('tab')).toHaveLength(0)
  })

  test('al recuperar el foco, un archivo cambiado en disco sin cambios locales se recarga', async () => {
    const { client, exercise } = await ready()
    client.touchFile(exercise.id, 'src/main.py', 'cambiado fuera\n')
    await act(async () => {
      window.dispatchEvent(new Event('focus'))
    })
    expect((await screen.findByRole('textbox', { name: 'src/main.py' })) as HTMLTextAreaElement).toBeTruthy()
    expect(editor('src/main.py').value).toBe('cambiado fuera\n')
    expect(screen.queryByRole('button', { name: 'Conservar los míos' })).toBeNull()
  })

  test('con cambios locales pregunta y "Conservar los míos" no pierde nada', async () => {
    const { client, exercise } = await ready()
    fireEvent.change(editor('src/main.py'), { target: { value: 'lo mío' } })
    client.touchFile(exercise.id, 'src/main.py', 'de fuera')
    await act(async () => {
      window.dispatchEvent(new Event('focus'))
    })
    await screen.findByRole('button', { name: 'Conservar los míos' })
    expect(screen.getByText(/ha cambiado en disco/)).toBeTruthy()
    expect(editor('src/main.py').value).toBe('lo mío')
    await act(async () => user.click(button('Conservar los míos')))
    expect(editor('src/main.py').value).toBe('lo mío')
    expect(screen.queryByRole('button', { name: 'Conservar los míos' })).toBeNull()
    fireEvent.keyDown(editor('src/main.py'), { key: 's', ctrlKey: true })
    await act(async () => {})
    expect((await client.readExerciseFile(exercise.id, 'src/main.py')).text).toBe('lo mío')
  })

  test('"Cargar los del disco" pone el contenido del disco', async () => {
    const { client, exercise } = await ready()
    fireEvent.change(editor('src/main.py'), { target: { value: 'lo mío' } })
    client.touchFile(exercise.id, 'src/main.py', 'de fuera')
    await act(async () => {
      window.dispatchEvent(new Event('focus'))
    })
    await act(async () => user.click(await screen.findByRole('button', { name: 'Cargar los del disco' })))
    expect(editor('src/main.py').value).toBe('de fuera')
  })

  test('un archivo binario dice que no se puede editar aquí', async () => {
    const { client } = await ready()
    client.failWith('readExerciseFile', new AppError('invalidInput', 'el archivo no es de texto'))
    const nav = screen.getByRole('navigation', { name: 'Archivos' })
    await act(async () => user.click(within(nav).getByRole('button', { name: 'util.py' })))
    expect(screen.getByText(/no se puede editar aquí/)).toBeTruthy()
    expect(screen.queryByRole('textbox', { name: 'src/util.py' })).toBeNull()
  })

  test('salir con cambios pendientes los guarda antes de irse', async () => {
    const { client, exercise } = await ready()
    fireEvent.change(editor('src/main.py'), { target: { value: 'antes de salir' } })
    await act(async () => user.click(crumb('Práctica')))
    expect(await screen.findByText('práctica de la sección')).toBeTruthy()
    expect((await client.readExerciseFile(exercise.id, 'src/main.py')).text).toBe('antes de salir')
  })

  test('salir con cambios que no se pueden guardar pregunta: "Quedarme" o "Salir sin guardar"', async () => {
    const { client } = await ready()
    client.failWith('writeExerciseFile', new AppError('io', 'disco lleno'))
    fireEvent.change(editor('src/main.py'), { target: { value: 'no se guarda' } })
    const back = () => crumb('Práctica')
    await act(async () => user.click(back()))
    const dialog = await screen.findByRole('alertdialog', { name: 'Cambios sin guardar' })
    expect(dialog.textContent).toContain('src/main.py')
    await act(async () => user.click(within(dialog).getByRole('button', { name: 'Quedarme' })))
    expect(screen.queryByRole('alertdialog')).toBeNull()
    expect(editor('src/main.py').value).toBe('no se guarda')
    await act(async () => user.click(back()))
    const again = await screen.findByRole('alertdialog', { name: 'Cambios sin guardar' })
    await act(async () => user.click(within(again).getByRole('button', { name: 'Salir sin guardar' })))
    expect(await screen.findByText('práctica de la sección')).toBeTruthy()
  })

  test('crear un archivo desde el árbol lo abre', async () => {
    await ready()
    await act(async () => user.click(button('Nuevo archivo')))
    const input = screen.getByRole('textbox', { name: 'Nombre del archivo nuevo' })
    user.type(input, 'notas.md')
    await act(async () => {
      fireEvent.keyDown(input, { key: 'Enter' })
    })
    expect((await screen.findByRole('textbox', { name: 'notas.md' })) as HTMLTextAreaElement).toBeTruthy()
  })
})

describe('ExercisePage: practicar', () => {
  beforeEach(() => {
    localStorage.clear()
  })

  async function ready(seed: ExerciseSeed = {}) {
    const ctx = setup(seed)
    const router = await renderPage(ctx.client, ctx.exercise.id)
    await screen.findByRole('textbox', { name: 'src/main.py' })
    // Docker comprobado y operaciones cargadas.
    await act(async () => {})
    return { ...ctx, router }
  }

  async function runningOf(client: FakeClient, kind: string) {
    const ops = await client.listOperations()
    return ops.find((op) => op.kind === kind && op.status === 'running')!.id
  }

  const panelTab = (name: string) => screen.getByRole('tab', { name })

  test('"Comprobar" guarda lo escrito antes de lanzar', async () => {
    const { client, exercise, write } = await ready()
    const startCheck = vi.spyOn(client, 'startCheck')
    fireEvent.change(editor('src/main.py'), { target: { value: 'def suma(a, b):\n    return a + b\n' } })
    await act(async () => user.click(button('Comprobar')))
    expect(write).toHaveBeenCalledWith(exercise.id, 'src/main.py', 'def suma(a, b):\n    return a + b\n')
    expect(write.mock.invocationCallOrder[0]).toBeLessThan(startCheck.mock.invocationCallOrder[0])
  })

  test('comprobar con éxito: enhorabuena, "Superado" y "Pedir revisión" destacado', async () => {
    const { client } = await ready()
    expect(button('Pedir revisión').className).not.toContain('button--primary')
    await act(async () => user.click(button('Comprobar')))
    const id = await runningOf(client, 'check')
    await act(async () => client.completeOperation(id, { attempt: { passed: true, output: 'ok' } }))
    expect(await screen.findByText('¡Enhorabuena! Los tests pasan.')).toBeTruthy()
    expect(screen.getByText('Superado')).toBeTruthy()
    expect(button('Pedir revisión').className).toContain('button--primary')
  })

  test('la revisión se pide con aviso, se ve en streaming, se guarda y sigue al volver', async () => {
    const { client } = await ready()
    const startReview = vi.spyOn(client, 'startReview')
    await act(async () => user.click(button('Pedir revisión')))
    expect(panelTab('Revisión').getAttribute('aria-selected')).toBe('true')
    const dialog = screen.getByRole('alertdialog', { name: 'Antes de enviar a la IA' })
    expect(startReview).not.toHaveBeenCalled()
    await act(async () => user.click(within(dialog).getByRole('button', { name: 'Entendido, enviar' })))
    expect(startReview).toHaveBeenCalledTimes(1)
    const id = await runningOf(client, 'review')
    act(() => client.emit({ type: 'textDelta', operationId: id, delta: 'Va **bien**' }))
    expect(await screen.findByText('bien')).toBeTruthy()
    await act(async () => client.completeOperation(id, { content: 'Buen trabajo con `suma`.' }))
    const panel = screen.getByRole('tabpanel', { name: 'Revisión' })
    expect(await within(panel).findByText('suma')).toBeTruthy()
    expect(within(panel).getByText(/Revisión del/)).toBeTruthy()
    act(() => user.click(panelTab('Enunciado')))
    act(() => user.click(panelTab('Revisión')))
    expect(within(screen.getByRole('tabpanel', { name: 'Revisión' })).getByText('suma')).toBeTruthy()
    // Ya avisado: la siguiente no pregunta.
    await act(async () => user.click(within(screen.getByRole('tabpanel', { name: 'Revisión' })).getByRole('button', { name: 'Pedir revisión' })))
    expect(screen.queryByRole('alertdialog')).toBeNull()
    expect(startReview).toHaveBeenCalledTimes(2)
  })

  test('una revisión anterior sigue a la vista si la nueva falla', async () => {
    const { client } = await ready({
      review: { id: 'r1', content: 'La revisión de antes', createdAt: '2026-11-20T09:00:00Z' },
    })
    localStorage.setItem('lal.aiNoticeAccepted', '1')
    act(() => user.click(panelTab('Revisión')))
    const panel = screen.getByRole('tabpanel', { name: 'Revisión' })
    await act(async () => user.click(within(panel).getByRole('button', { name: 'Pedir revisión' })))
    expect(within(panel).getByText('La revisión de antes')).toBeTruthy()
    await act(async () => client.failOperation(await runningOf(client, 'review'), { kind: 'ai.network', message: 'sin red' }))
    expect(within(panel).getByRole('alert').textContent).toContain('sin red')
    expect(within(panel).getByText('La revisión de antes')).toBeTruthy()
  })

  test('"Marcar como superado" solo en reviewOnly con revisión', async () => {
    const review = { id: 'r1', content: 'Bien hecho', createdAt: '2026-11-20T09:00:00Z' }
    await ready({ review })
    act(() => user.click(panelTab('Revisión')))
    expect(screen.queryByRole('button', { name: 'Marcar como superado' })).toBeNull()
    cleanup()
    await ready({ kind: 'reviewOnly' })
    act(() => user.click(panelTab('Revisión')))
    expect(screen.queryByRole('button', { name: 'Marcar como superado' })).toBeNull()
    cleanup()
    await ready({ kind: 'reviewOnly', review })
    act(() => user.click(panelTab('Revisión')))
    await act(async () => user.click(button('Marcar como superado')))
    expect(await screen.findByText('Superado')).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Marcar como superado' })).toBeNull()
  })

  test('las pestañas conservan lo escrito en el chat', async () => {
    await ready()
    act(() => user.click(panelTab('Pistas')))
    user.type(screen.getByRole('textbox', { name: 'Mensaje para el tutor' }), 'a medias')
    act(() => user.click(panelTab('Enunciado')))
    act(() => user.click(panelTab('Pistas')))
    expect((screen.getByRole('textbox', { name: 'Mensaje para el tutor' }) as HTMLTextAreaElement).value).toBe('a medias')
  })

  async function menuItem(name: string) {
    await act(async () => user.click(button('Más')))
    return button(name)
  }

  async function confirmMenu(name: string) {
    await act(async () => user.click(await menuItem(name)))
    const group = screen.getByRole('group', { name })
    await act(async () => user.click(within(group).getByRole('button', { name: 'Confirmar' })))
  }

  test('"Ver solución" tras confirmar copia la solución y aparece _solucion/ en el árbol', async () => {
    const { client } = await ready()
    const reveal = vi.spyOn(client, 'revealSolution')
    await confirmMenu('Ver solución')
    expect(reveal).toHaveBeenCalledTimes(1)
    const nav = screen.getByRole('navigation', { name: 'Archivos' })
    expect(await within(nav).findByRole('button', { name: '_solucion' })).toBeTruthy()
    expect(await screen.findByText(/_solucion\//)).toBeTruthy()
  })

  test('"Restablecer archivos" guarda, restablece, nombra la copia y recarga el árbol y las pestañas', async () => {
    const { client, exercise } = await ready()
    const reset = vi.spyOn(client, 'resetExercise')
    fireEvent.change(editor('src/main.py'), { target: { value: 'lo mío' } })
    await confirmMenu('Restablecer archivos')
    expect(reset).toHaveBeenCalledTimes(1)
    expect(await screen.findByText(/Tu versión anterior está en _copia-/)).toBeTruthy()
    const nav = screen.getByRole('navigation', { name: 'Archivos' })
    expect(await within(nav).findByRole('button', { name: /^_copia-/ })).toBeTruthy()
    expect((await screen.findByRole('textbox', { name: 'src/main.py' })) as HTMLTextAreaElement).toBeTruthy()
    expect(editor('src/main.py').value).toBe('def suma(a, b):\n    pass\n')
    const backup = (await client.exerciseTree(exercise.id)).find((n) => n.path.endsWith('/src/main.py'))!
    expect((await client.readExerciseFile(exercise.id, backup.path)).text).toBe('lo mío')
  })

  test('si la carpeta ya no está, lo dice con su ruta y "Restablecer archivos" la vuelve a crear', async () => {
    const { client, exercise } = setup()
    client.removeWorkspace(exercise.id)
    await renderPage(client, exercise.id)
    const notice = await screen.findByRole('alert', { name: 'Carpeta del ejercicio no encontrada' })
    expect(notice.textContent).toContain(exercise.workspacePath!)
    const reset = vi.spyOn(client, 'resetExercise')
    await act(async () => user.click(within(notice).getByRole('button', { name: 'Restablecer archivos' })))
    expect(reset).toHaveBeenCalledWith(exercise.id)
    expect(await screen.findByText(/no había nada que copiar/)).toBeTruthy()
    expect(screen.queryByRole('alert', { name: 'Carpeta del ejercicio no encontrada' })).toBeNull()
    const nav = screen.getByRole('navigation', { name: 'Archivos' })
    expect(await within(nav).findByRole('button', { name: 'main.py' })).toBeTruthy()
  })

  test('"Restablecer archivos" está deshabilitado mientras se comprueba', async () => {
    await ready()
    await act(async () => user.click(button('Comprobar')))
    expect((await menuItem('Restablecer archivos')).disabled).toBe(true)
    expect(button('Reconstruir entorno').disabled).toBe(true)
  })

  test('mientras se restablece, el editor es de solo lectura y el menú está deshabilitado', async () => {
    const { client } = await ready()
    let finish: () => void = () => {}
    const realReset = client.resetExercise.bind(client)
    vi.spyOn(client, 'resetExercise').mockImplementation(
      (id) => new Promise((resolve, reject) => (finish = () => void realReset(id).then(resolve, reject))),
    )
    await confirmMenu('Restablecer archivos')
    expect(editor('src/main.py').readOnly).toBe(true)
    expect(button('Más').disabled).toBe(true)
    await act(async () => finish())
    await vi.waitFor(() => expect(button('Más').disabled).toBe(false))
    expect(((await screen.findByRole('textbox', { name: 'src/main.py' })) as HTMLTextAreaElement).readOnly).toBe(false)
  })

  test('"Restablecer archivos" está deshabilitado mientras arranca una comprobación', async () => {
    const { client } = await ready()
    let respond: () => void = () => {}
    const realCheck = client.startCheck.bind(client)
    vi.spyOn(client, 'startCheck').mockImplementation(
      (id) => new Promise((resolve, reject) => (respond = () => void realCheck(id).then(resolve, reject))),
    )
    await act(async () => user.click(button('Comprobar')))
    expect((await menuItem('Restablecer archivos')).disabled).toBe(true)
    await act(async () => respond())
  })

  test('la confirmación de borrar no nombra una carpeta que no tiene', async () => {
    const { client, exercise } = setup({ workspacePath: null })
    await renderPage(client, exercise.id)
    await act(async () => {})
    await act(async () => user.click(await menuItem('Borrar ejercicio')))
    const group = screen.getByRole('group', { name: 'Borrar ejercicio' })
    expect(group.textContent).toContain('Se borra el ejercicio de la app.')
    expect(group.textContent).not.toContain('se conserva en')
  })

  test('"Reconstruir entorno" y "Abrir carpeta" llaman a su método', async () => {
    const { client, exercise } = await ready()
    const rebuild = vi.spyOn(client, 'startRebuild')
    const open = vi.spyOn(client, 'openExerciseFolder')
    await act(async () => user.click(await menuItem('Abrir carpeta')))
    expect(open).toHaveBeenCalledWith(exercise.id)
    await act(async () => user.click(await menuItem('Reconstruir entorno')))
    expect(rebuild).toHaveBeenCalledWith(exercise.id)
    expect(screen.getByRole('status').textContent).toContain('Preparando el ejercicio…')
  })

  test('un error al abrir la carpeta se muestra', async () => {
    const { client } = await ready()
    client.failWith('openExerciseFolder', new AppError('io', 'sin gestor de archivos'))
    await act(async () => user.click(await menuItem('Abrir carpeta')))
    expect(screen.getByRole('alert').textContent).toContain('sin gestor de archivos')
  })

  test('"Borrar ejercicio" dice que la carpeta se conserva y vuelve a la práctica', async () => {
    const { client, exercise } = await ready()
    const remove = vi.spyOn(client, 'deleteExercise')
    await act(async () => user.click(await menuItem('Borrar ejercicio')))
    const group = screen.getByRole('group', { name: 'Borrar ejercicio' })
    expect(group.textContent).toContain(exercise.workspacePath!)
    fireEvent.change(editor('src/main.py'), { target: { value: 'sin guardar' } })
    await act(async () => user.click(within(group).getByRole('button', { name: 'Confirmar' })))
    expect(remove).toHaveBeenCalledWith(exercise.id)
    expect(await screen.findByText('práctica de la sección')).toBeTruthy()
    expect(screen.queryByRole('alertdialog')).toBeNull()
  })
})

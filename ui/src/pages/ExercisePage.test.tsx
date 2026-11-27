import { act, fireEvent, screen, within } from '@testing-library/react'
import { StrictMode } from 'react'
import { createMemoryRouter, RouterProvider } from 'react-router'
import { afterEach, describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, type ExerciseSeed } from '../api/fakeClient'
import { renderWithApp } from '../test/renderWithApp'
import { userShim as user } from '../test/userShim'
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
  const router = createMemoryRouter(
    [
      { path: '/', element: <p>página de inicio</p> },
      { path: '/learnings/:learningId', element: <p>página del plan</p> },
      { path: '/exercises/:exerciseId', element: <ExercisePage /> },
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

const button = (name: string | RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement
const editor = (path: string) => screen.getByRole('textbox', { name: path }) as HTMLTextAreaElement
const tabs = () => screen.getByRole('tablist', { name: 'Archivos abiertos' })

/** El id de la operación `prepare` en curso del ejercicio. */
async function preparationId(client: FakeClient, exerciseId: string) {
  const ops = await client.listOperations()
  return ops.find((op) => op.exerciseId === exerciseId && op.status === 'running')!.id
}

async function flushAll() {
  await act(async () => {
    for (let i = 0; i < 10; i++) await vi.advanceTimersByTimeAsync(0)
  })
}

describe('ExercisePage: cabecera', () => {
  test('título con su número, dificultad, estado y vuelta al plan en su sección', async () => {
    const { client, exercise } = setup()
    await renderPage(client, exercise.id)
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Ejercicio 1 · Sumar')
    expect(screen.getByText('Fácil')).toBeTruthy()
    expect(screen.getByText('Listo')).toBeTruthy()
    const back = screen.getByRole('link', { name: /Volver al plan/ })
    expect(back.getAttribute('href')).toBe(`/learnings/${exercise.learningId}?s=${exercise.sectionId}`)
  })

  test('si el plan ya no existe, la vuelta lleva a Inicio', async () => {
    const { client, exercise } = setup()
    client.failWith('getLearning', new AppError('notFound', 'no encontrado: plan'))
    await renderPage(client, exercise.id)
    const back = await screen.findByRole('link', { name: /Volver a Inicio/ })
    expect(back.getAttribute('href')).toBe('/')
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
    expect(((await screen.findByRole('button', { name: 'Preparar ejercicio' })) as HTMLButtonElement).disabled).toBe(false)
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
    await act(async () => user.click(screen.getByRole('link', { name: /Volver al plan/ })))
    expect(await screen.findByText('página del plan')).toBeTruthy()
    expect((await client.readExerciseFile(exercise.id, 'src/main.py')).text).toBe('antes de salir')
  })

  test('salir con cambios que no se pueden guardar pregunta: "Quedarme" o "Salir sin guardar"', async () => {
    const { client } = await ready()
    client.failWith('writeExerciseFile', new AppError('io', 'disco lleno'))
    fireEvent.change(editor('src/main.py'), { target: { value: 'no se guarda' } })
    const back = () => screen.getByRole('link', { name: /Volver al plan/ })
    await act(async () => user.click(back()))
    const dialog = await screen.findByRole('alertdialog', { name: 'Cambios sin guardar' })
    expect(dialog.textContent).toContain('src/main.py')
    await act(async () => user.click(within(dialog).getByRole('button', { name: 'Quedarme' })))
    expect(screen.queryByRole('alertdialog')).toBeNull()
    expect(editor('src/main.py').value).toBe('no se guarda')
    await act(async () => user.click(back()))
    const again = await screen.findByRole('alertdialog', { name: 'Cambios sin guardar' })
    await act(async () => user.click(within(again).getByRole('button', { name: 'Salir sin guardar' })))
    expect(await screen.findByText('página del plan')).toBeTruthy()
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

import { act, screen, within } from '@testing-library/react'
import { StrictMode } from 'react'
import { MemoryRouter, Route, Routes, useLocation } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../../api/client'
import { FakeClient, makeProfileInput, type LearningSeed } from '../../api/fakeClient'
import type { Exercise, LearningDetail } from '../../api/types'
import { renderWithApp } from '../../test/renderWithApp'
import { userShim as user } from '../../test/userShim'
import Layout from '../../components/Layout'
import LearningPage from '../LearningPage'
import LessonView from './LessonView'
import PracticeView from './PracticeView'

/** Secciones con contenido: la página no genera nada al entrar. */
const WRITTEN: LearningSeed['sections'] = [
  { title: 'Ownership', codeExercises: true, content: '# Ownership\n\nTexto de ownership.' },
  { title: 'Préstamos', codeExercises: true, content: '# Préstamos\n\nTexto de préstamos.' },
  { title: 'Traits', codeExercises: true, content: '# Traits\n\nTexto de traits.' },
]

function LocationProbe() {
  const { pathname, search } = useLocation()
  return <p data-testid="location">{pathname + search}</p>
}

/** Como en la app: la página del plan con sus dos vistas, dentro del marco (con las migas). */
async function renderPage(client: FakeClient, path: string) {
  if (!(await client.getProfile())) await client.saveProfile(makeProfileInput())
  await renderWithApp(
    <StrictMode>
      <MemoryRouter initialEntries={[path]}>
        <Routes>
          <Route element={<Layout />}>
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
              <Route path="practice" element={<PracticeView />} />
            </Route>
          </Route>
        </Routes>
      </MemoryRouter>
    </StrictMode>,
    client,
  )
  // Espera a la vista cargada: la práctica o, tras redirigir, la lección.
  await screen.findByRole('heading', { level: 1 })
}

function setup(seed: LearningSeed = {}) {
  const client = new FakeClient()
  const learning = client.seedLearning({ technology: 'Rust', sections: WRITTEN, ...seed })
  const section = learning.sections[0]
  const practicePath = (sectionId = section.id) => `/learnings/${learning.id}/practice?s=${sectionId}`
  const seedExercise = (status: Exercise['status'], extra: Partial<Exercise> = {}) =>
    client.seedExercise({ learningId: learning.id, sectionId: section.id, status, ...extra })
  return { client, learning, section, practicePath, seedExercise }
}

const nav = () => screen.getByRole('navigation', { name: 'Secciones' })
/** El tramo de las migas que lleva a la lección de la sección. */
const crumb = (name: string) =>
  within(screen.getByRole('navigation', { name: 'Dónde estás' })).getByRole('link', { name })
const button = (name: string | RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement
const location = () => screen.getByTestId('location').textContent
const progressPanel = () => screen.getByRole('complementary', { name: 'Tu progreso' })
/** La tarjeta del ejercicio recomendado (la que lleva la píldora). */
const recommendedCard = () => screen.getByText('Recomendado').closest('article') as HTMLElement

/** Una promesa que el test resuelve a mano. */
function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((res) => (resolve = res))
  return { promise, resolve }
}

describe('PracticeView', () => {
  test('título con la sección, subtítulo y migas de vuelta a la lección', async () => {
    const { client, learning, section, practicePath } = setup()
    await renderPage(client, practicePath())
    expect(screen.getByRole('heading', { level: 1, name: 'Práctica · Ownership' })).toBeTruthy()
    // El título de la sección no se repite como otro h1.
    expect(screen.getAllByRole('heading', { level: 1 })).toHaveLength(1)
    expect(screen.getByText('Elige un ejercicio. Empieza por el recomendado.')).toBeTruthy()
    const crumbs = screen.getByRole('navigation', { name: 'Dónde estás' })
    expect((await within(crumbs).findByRole('link', { name: 'Ownership' })).getAttribute('href')).toBe(
      `/learnings/${learning.id}?s=${section.id}`,
    )
    // Como en la captura, la práctica va sin el índice de secciones.
    expect(screen.queryByRole('navigation', { name: 'Secciones' })).toBeNull()
  })

  describe('ejercicios', () => {
    test('el recomendado es el primero sin superar, va en su tarjeta y enlaza a su página', async () => {
      const { client, practicePath, seedExercise } = setup()
      const passed = seedExercise('passed', { title: 'Uno' })
      const next = seedExercise('ready', { title: 'Dos', goal: 'Meta dos', difficulty: 'easy' })
      const later = seedExercise('outlined', { title: 'Tres', difficulty: 'hard' })
      await renderPage(client, practicePath())

      const card = recommendedCard()
      expect(within(card).getByRole('link', { name: 'Dos' }).getAttribute('href')).toBe(`/exercises/${next.id}`)
      expect(within(card).getByText('Meta dos')).toBeTruthy()
      expect(within(card).getByText('Fácil')).toBeTruthy()
      expect(within(card).getByText('Listo')).toBeTruthy()

      const others = screen.getByRole('list', { name: 'Otros ejercicios' })
      const items = within(others).getAllByRole('listitem')
      expect(items).toHaveLength(2)
      expect(within(items[0]).getByRole('link', { name: 'Uno' }).getAttribute('href')).toBe(`/exercises/${passed.id}`)
      expect(within(items[0]).getByText('Superado')).toBeTruthy()
      expect(within(items[1]).getByRole('link', { name: 'Tres' }).getAttribute('href')).toBe(`/exercises/${later.id}`)
      expect(within(items[1]).getByText('Difícil')).toBeTruthy()
      expect(within(items[1]).getByText('Por preparar')).toBeTruthy()
    })

    test('con todos superados no hay recomendado y todos van en la rejilla', async () => {
      const { client, practicePath, seedExercise } = setup()
      seedExercise('passed', { title: 'Uno' })
      seedExercise('passed', { title: 'Dos' })
      await renderPage(client, practicePath())
      expect(screen.queryByText('Recomendado')).toBeNull()
      const list = screen.getByRole('list', { name: 'Ejercicios de la sección' })
      expect(within(list).getAllByRole('listitem')).toHaveLength(2)
    })

    test('cada tarjeta muestra dificultad y estado, y la nota de un ejercicio fallido', async () => {
      const { client, practicePath, seedExercise } = setup()
      seedExercise('ready', { title: 'Uno' })
      seedExercise('ready', { title: 'Dos', difficulty: 'medium' })
      seedExercise('ready', { title: 'Tres', kind: 'reviewOnly' })
      seedExercise('failed', { title: 'Cuatro', note: 'El entorno no arranca' })
      await renderPage(client, practicePath())
      const items = within(screen.getByRole('list', { name: 'Otros ejercicios' })).getAllByRole('listitem')
      expect(within(items[0]).getByText('Media')).toBeTruthy()
      expect(within(items[0]).getByText('Listo')).toBeTruthy()
      expect(within(items[1]).getByText('Solo revisión')).toBeTruthy()
      expect(within(items[2]).getByText('No se pudo preparar')).toBeTruthy()
      expect(within(items[2]).getByText('El entorno no arranca')).toBeTruthy()
    })

    test('con una operación prepare en curso el ejercicio aparece como "Preparando…"', async () => {
      const { client, practicePath, seedExercise } = setup()
      const exercise = seedExercise('outlined')
      await renderPage(client, practicePath())
      expect(screen.queryByText('Preparando…')).toBeNull()
      await act(async () => {
        await client.startExercise(exercise.id)
      })
      expect(await screen.findByText('Preparando…')).toBeTruthy()
    })
  })

  describe('proponer ejercicios', () => {
    test('sin ejercicios explica la práctica; "Practicar" los propone una vez, se ocupa y al terminar se ven', async () => {
      const { client, learning, section, practicePath } = setup()
      const pending = deferred<void>()
      const real = client.proposeExercises.bind(client)
      const propose = vi.spyOn(client, 'proposeExercises').mockImplementation(async (sectionId) => {
        await pending.promise
        return real(sectionId)
      })
      const getLearning = vi.spyOn(client, 'getLearning')
      await renderPage(client, practicePath())
      expect(screen.getByText('Practica lo que has leído con ejercicios.')).toBeTruthy()

      user.click(button('Practicar'))
      const busy = button(/Preparando ejercicios…/)
      expect(busy.disabled).toBe(true)
      expect(busy.getAttribute('aria-busy')).toBe('true')
      expect(propose).toHaveBeenCalledTimes(1)
      expect(propose).toHaveBeenCalledWith(section.id)

      const reads = getLearning.mock.calls.length
      await act(async () => pending.resolve())
      expect(await screen.findByText('Ejercicios propuestos')).toBeTruthy()
      expect(getLearning.mock.calls.length).toBeGreaterThan(reads)
      expect(within(recommendedCard()).getByRole('link', { name: 'Ownership: ejercicio 1' })).toBeTruthy()
      expect(within(screen.getByRole('list', { name: 'Otros ejercicios' })).getAllByRole('listitem')).toHaveLength(2)
      expect(screen.queryByRole('button', { name: 'Practicar' })).toBeNull()
      expect((await client.getLearning(learning.id)).exercises).toHaveLength(3)
    })

    test('"Pedir más ejercicios" del panel añade tres más', async () => {
      const { client, practicePath, seedExercise } = setup()
      seedExercise('outlined')
      await renderPage(client, practicePath())
      const more = within(progressPanel()).getByRole('button', { name: 'Pedir más ejercicios' })
      expect(more.className).toContain('button--quiet')
      user.click(more)
      await vi.waitFor(() =>
        expect(within(screen.getByRole('list', { name: 'Otros ejercicios' })).getAllByRole('listitem')).toHaveLength(3),
      )
      expect(recommendedCard()).toBeTruthy()
    })

    test('si proponer falla muestra el error y deja volver a intentarlo', async () => {
      const { client, practicePath } = setup()
      client.failWith('proposeExercises', new AppError('ai.network', 'sin red'))
      await renderPage(client, practicePath())
      user.click(button('Practicar'))
      expect(await screen.findByRole('alert')).toBeTruthy()
      expect(button('Practicar').disabled).toBe(false)
    })

    test('si la propuesta falla cuando ya se salió de la vista, el error sale en un aviso', async () => {
      const { client, practicePath } = setup()
      let fail: (e: unknown) => void = () => {}
      vi.spyOn(client, 'proposeExercises').mockImplementation(
        () => new Promise((_, reject) => (fail = reject)),
      )
      await renderPage(client, practicePath())
      user.click(button('Practicar'))
      user.click(crumb('Ownership'))
      expect(screen.queryByRole('heading', { level: 1, name: /^Práctica/ })).toBeNull()

      await act(async () => fail(new AppError('ai.network', 'sin red')))
      expect(await screen.findByText(/sin red/)).toBeTruthy()
    })

    test('sin Docker avisa junto a "Practicar" de que preparar lo necesitará, sin impedir proponer', async () => {
      const { client, practicePath } = setup()
      client.setDocker({ state: 'notRunning', commands: ['sudo systemctl enable --now docker'] })
      await renderPage(client, practicePath())
      const note = await screen.findByText(/prepararlos necesitará Docker/)
      expect(note.textContent).toContain('Docker no está en marcha.')
      expect(within(note).getByRole('link', { name: 'Ver cómo arreglarlo' }).getAttribute('href')).toBe(
        '/settings#settings-exercises',
      )
      expect(button('Practicar').disabled).toBe(false)
      user.click(button('Practicar'))
      expect(await screen.findByRole('list', { name: 'Otros ejercicios' })).toBeTruthy()
    })

    test('con Docker listo no hay aviso de Docker', async () => {
      const { client, practicePath } = setup()
      await renderPage(client, practicePath())
      await act(async () => {})
      expect(screen.queryByText(/Docker/)).toBeNull()
    })

    test('con el plan bloqueado, proponer está deshabilitado', async () => {
      const { client, practicePath } = setup()
      const regenerated = deferred<LearningDetail>()
      vi.spyOn(client, 'regeneratePlan').mockReturnValue(regenerated.promise)
      await renderPage(client, practicePath())
      user.click(button('Regenerar plan'))
      user.click(within(screen.getByRole('group', { name: 'Regenerar plan' })).getByRole('button', { name: 'Confirmar' }))
      expect(button('Practicar').disabled).toBe(true)
    })

    test('con el plan bloqueado, "Pedir más ejercicios" también está deshabilitado', async () => {
      const { client, practicePath, seedExercise } = setup()
      seedExercise('ready')
      const regenerated = deferred<LearningDetail>()
      vi.spyOn(client, 'regeneratePlan').mockReturnValue(regenerated.promise)
      await renderPage(client, practicePath())
      user.click(button('Regenerar plan'))
      user.click(within(screen.getByRole('group', { name: 'Regenerar plan' })).getByRole('button', { name: 'Confirmar' }))
      expect((within(progressPanel()).getByRole('button', { name: 'Pedir más ejercicios' }) as HTMLButtonElement).disabled).toBe(true)
    })

    test('ir a la lección y volver con una propuesta en curso no pide otra y el botón sigue ocupado', async () => {
      const { client, practicePath } = setup()
      let release: () => void = () => {}
      const propose = vi
        .spyOn(client, 'proposeExercises')
        .mockImplementation(() => new Promise((resolve) => (release = () => resolve([]))))
      await renderPage(client, practicePath())
      user.click(button('Practicar'))
      expect(button(/Preparando ejercicios/).disabled).toBe(true)

      user.click(crumb('Ownership'))
      expect(screen.queryByRole('heading', { level: 1, name: /^Práctica/ })).toBeNull()
      // En la lección vuelve el índice.
      expect(screen.getByRole('navigation', { name: 'Secciones' })).toBeTruthy()
      user.click(screen.getByRole('link', { name: 'Ir a la práctica' }))
      expect(screen.getByRole('heading', { level: 1, name: 'Práctica · Ownership' })).toBeTruthy()
      expect(button(/Preparando ejercicios/).disabled).toBe(true)
      expect(propose).toHaveBeenCalledTimes(1)

      await act(async () => release())
      await vi.waitFor(() => expect(button('Practicar').disabled).toBe(false))
      expect(propose).toHaveBeenCalledTimes(1)
    })

    test('cambiar de sección y volver mientras se proponen ejercicios no permite una segunda petición', async () => {
      const { client, practicePath } = setup()
      let release: () => void = () => {}
      const propose = vi
        .spyOn(client, 'proposeExercises')
        .mockImplementation(() => new Promise((resolve) => (release = () => resolve([]))))
      await renderPage(client, practicePath())
      user.click(button('Practicar'))
      expect(button(/Preparando ejercicios/).disabled).toBe(true)

      // A la lección de la siguiente, a su práctica (libre) y de vuelta a la primera.
      user.click(within(progressPanel()).getByRole('link', { name: 'Siguiente sección' }))
      user.click(screen.getByRole('link', { name: 'Ir a la práctica' }))
      expect(screen.getByRole('heading', { level: 1, name: 'Práctica · Préstamos' })).toBeTruthy()
      expect(button('Practicar').disabled).toBe(false)
      user.click(crumb('Préstamos'))
      user.click(within(nav()).getByRole('button', { name: /Ownership/ }))
      user.click(screen.getByRole('link', { name: 'Ir a la práctica' }))
      expect(screen.getByRole('heading', { level: 1, name: 'Práctica · Ownership' })).toBeTruthy()
      expect(button(/Preparando ejercicios/).disabled).toBe(true)
      expect(propose).toHaveBeenCalledTimes(1)

      await act(async () => release())
      await vi.waitFor(() => expect(button('Practicar').disabled).toBe(false))
    })

    test('con una propuesta de otra visita en curso el botón sigue ocupado y se recarga al terminar', async () => {
      const { client, learning, section, practicePath } = setup()
      client.proposingSections.add(section.id)
      const propose = vi.spyOn(client, 'proposeExercises')
      await renderPage(client, practicePath())
      expect(button(/Preparando ejercicios/).disabled).toBe(true)

      // Termina la petición de la otra visita: el core suelta la sección y guarda los esquemas.
      client.proposingSections.delete(section.id)
      client.seedExercise({ learningId: learning.id, sectionId: section.id, title: 'Llegó después' })
      expect(await screen.findByRole('link', { name: 'Llegó después' }, { timeout: 5000 })).toBeTruthy()
      expect((within(progressPanel()).getByRole('button', { name: 'Pedir más ejercicios' }) as HTMLButtonElement).disabled).toBe(
        false,
      )
      expect(propose).not.toHaveBeenCalled()
    })
  })

  describe('Tu progreso', () => {
    const NINE: LearningSeed['sections'] = Array.from({ length: 9 }, (_, i) => ({
      title: `Sección ${i + 1}`,
      content: `Texto ${i + 1}.`,
      done: i < 3,
    }))

    test('cuenta las secciones hechas del plan con su barra y lleva a la lección de la siguiente', async () => {
      const { client, learning, practicePath } = setup({ sections: NINE })
      await renderPage(client, practicePath(learning.sections[3].id))
      const panel = progressPanel()
      expect(within(panel).getByText('3 de 9')).toBeTruthy()
      const bar = within(panel).getByRole('progressbar')
      expect(bar.getAttribute('aria-valuenow')).toBe('3')
      expect(bar.getAttribute('aria-valuemax')).toBe('9')
      const next = within(panel).getByRole('link', { name: 'Siguiente sección' })
      expect(next.getAttribute('href')).toBe(`/learnings/${learning.id}?s=${learning.sections[4].id}`)
    })

    test('en la última sección no hay "Siguiente sección"', async () => {
      const { client, learning, practicePath } = setup()
      await renderPage(client, practicePath(learning.sections[2].id))
      expect(within(progressPanel()).queryByRole('link', { name: 'Siguiente sección' })).toBeNull()
    })

    test('"Marcar como hecha" guarda la sección y actualiza la cuenta', async () => {
      const { client, section, practicePath } = setup()
      const setDone = vi.spyOn(client, 'setSectionDone')
      await renderPage(client, practicePath())
      expect(within(progressPanel()).getByText('0 de 3')).toBeTruthy()
      user.click(within(progressPanel()).getByRole('button', { name: 'Marcar como hecha' }))
      expect(setDone).toHaveBeenCalledWith(section.id, true)
      expect(await within(progressPanel()).findByText('1 de 3')).toBeTruthy()
      expect(within(progressPanel()).getByRole('button', { name: 'Marcar como pendiente' })).toBeTruthy()
    })
  })

  describe('redirecciones a la lección', () => {
    test('sin ?s', async () => {
      const { client, learning } = setup()
      await renderPage(client, `/learnings/${learning.id}/practice`)
      await vi.waitFor(() => expect(location()).toBe(`/learnings/${learning.id}`))
      expect(screen.getByRole('article')).toBeTruthy()
    })

    test('con un ?s que no es de ninguna sección', async () => {
      const { client, learning, practicePath } = setup()
      await renderPage(client, practicePath('no-existe'))
      await vi.waitFor(() => expect(location()).toBe(`/learnings/${learning.id}`))
    })

    test('con una sección sin contenido, conservando la sección', async () => {
      const { client, learning, practicePath } = setup({ sections: [...WRITTEN!, { title: 'Vacía' }] })
      const empty = learning.sections[3].id
      await renderPage(client, practicePath(empty))
      await vi.waitFor(() => expect(location()).toBe(`/learnings/${learning.id}?s=${empty}`))
    })

    test('con la generación de la sección en curso, conservando la sección', async () => {
      const { client, learning, section, practicePath } = setup()
      await client.startSection(section.id)
      await renderPage(client, practicePath())
      await vi.waitFor(() => expect(location()).toBe(`/learnings/${learning.id}?s=${section.id}`))
    })
  })

  describe('interruptor de ejercicios de código', () => {
    test('apagado muestra la práctica con preguntas y no consulta Docker', async () => {
      const { client, learning } = setup({
        sections: [{ title: 'A', content: 'x', codeExercises: false }],
      })
      const docker = vi.spyOn(client, 'dockerStatus')
      await renderPage(client, `/learnings/${learning.id}/practice?s=${learning.sections[0].id}`)
      expect(await screen.findByRole('button', { name: 'Empezar ronda' })).toBeTruthy()
      expect(screen.getByRole('switch', { name: 'Ejercicios de código' }).getAttribute('aria-checked')).toBe('false')
      expect(docker).not.toHaveBeenCalled()
    })

    test('encenderlo guarda el interruptor y pasa a los ejercicios sin pedir IA', async () => {
      const { client } = setup()
      const learning = client.seedLearning({ sections: [{ title: 'A', content: 'x', codeExercises: false }] })
      const set = vi.spyOn(client, 'setSectionCodeExercises')
      const proposeExercises = vi.spyOn(client, 'proposeExercises')
      const proposeQuiz = vi.spyOn(client, 'proposeQuiz')
      await renderPage(client, `/learnings/${learning.id}/practice?s=${learning.sections[0].id}`)
      await user.click(await screen.findByRole('switch', { name: 'Ejercicios de código' }))
      expect(set).toHaveBeenCalledWith(learning.sections[0].id, true)
      expect(await screen.findByRole('button', { name: 'Practicar' })).toBeTruthy()
      expect(screen.getByRole('switch', { name: 'Ejercicios de código' }).getAttribute('aria-checked')).toBe('true')
      expect(proposeExercises).not.toHaveBeenCalled()
      expect(proposeQuiz).not.toHaveBeenCalled()
    })
  })
})

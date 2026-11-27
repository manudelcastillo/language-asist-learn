import { act, screen, waitFor, within } from '@testing-library/react'
import { useState } from 'react'
import { MemoryRouter } from 'react-router'
import { describe, expect, test } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient } from '../api/fakeClient'
import type { Exercise, Section } from '../api/types'
import { renderWithApp } from '../test/renderWithApp'
import { userShim as user } from '../test/userShim'
import PracticeBlock from './PracticeBlock'

/** Como la página del plan: al cambiar, vuelve a leer los ejercicios del plan. */
function Host({
  client,
  section,
  initial,
  locked = false,
}: {
  client: FakeClient
  section: Section
  initial: Exercise[]
  locked?: boolean
}) {
  const [exercises, setExercises] = useState(initial)
  const [proposing, setProposing] = useState(false)
  return (
    <MemoryRouter>
      <PracticeBlock
        section={section}
        exercises={exercises}
        locked={locked}
        proposing={proposing}
        onProposingChange={setProposing}
        onChange={() => {
          void client.getLearning(section.learningId).then((d) => setExercises(d.exercises))
        }}
      />
    </MemoryRouter>
  )
}

async function setup({ content = '# Texto', locked = false } = {}) {
  const client = new FakeClient()
  const learning = client.seedLearning({ technology: 'Rust', sections: [{ title: 'Ownership', content }] })
  const section = learning.sections[0]
  const render = (exercises: Exercise[] = []) =>
    renderWithApp(<Host client={client} section={section} initial={exercises} locked={locked} />, client)
  return { client, learning, section, render }
}

describe('PracticeBlock', () => {
  test('sin Docker avisa junto a "Practicar" de que preparar lo necesitará, sin impedir proponer', async () => {
    const { client, render } = await setup()
    client.setDocker({ state: 'notRunning', commands: ['sudo systemctl enable --now docker'] })
    await render()
    const note = await screen.findByText(/prepararlos necesitará Docker/)
    expect(note.textContent).toContain('Docker no está en marcha.')
    expect(within(note).getByRole('link', { name: 'Ver cómo arreglarlo' }).getAttribute('href')).toBe(
      '/settings#settings-exercises',
    )
    const practice = screen.getByRole('button', { name: 'Practicar' }) as HTMLButtonElement
    expect(practice.disabled).toBe(false)
    await act(async () => user.click(practice))
    expect(await screen.findByRole('list', { name: 'Ejercicios de la sección' })).toBeTruthy()
  })

  test('con Docker listo no hay aviso de Docker', async () => {
    const { render } = await setup()
    await render()
    await act(async () => {})
    expect(screen.queryByText(/Docker/)).toBeNull()
  })

  test('sin contenido en la sección no aparece', async () => {
    const { section } = await setup()
    const { container } = await renderWithApp(
      <MemoryRouter>
        <PracticeBlock
          section={{ ...section, content: null }}
          exercises={[]}
          locked={false}
          proposing={false}
          onProposingChange={() => {}}
          onChange={() => {}}
        />
      </MemoryRouter>,
      new FakeClient(),
    )
    expect(container.textContent).toBe('')
  })

  test('"Practicar" propone ejercicios, los muestra y avisa', async () => {
    const { render, client, section } = await setup()
    await render()
    user.click(screen.getByRole('button', { name: 'Practicar' }))
    const busy = screen.getByRole('button', { name: /Preparando ejercicios…/ }) as HTMLButtonElement
    expect(busy.disabled).toBe(true)

    const list = await screen.findByRole('list', { name: 'Ejercicios de la sección' })
    expect(within(list).getAllByRole('listitem')).toHaveLength(3)
    expect(await screen.findByText('Ejercicios propuestos')).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Practicar' })).toBeNull()
    expect((await client.getLearning(section.learningId)).exercises).toHaveLength(3)
  })

  test('si proponer falla muestra el error y deja volver a intentarlo', async () => {
    const { render, client } = await setup()
    client.failWith('proposeExercises', new AppError('ai.network', 'sin red'))
    await render()
    user.click(screen.getByRole('button', { name: 'Practicar' }))
    expect(await screen.findByRole('alert')).toBeTruthy()
    expect((screen.getByRole('button', { name: 'Practicar' }) as HTMLButtonElement).disabled).toBe(false)
  })

  test('"Otros ejercicios" añade tres más', async () => {
    const { render, client, learning, section } = await setup()
    const first = client.seedExercise({ learningId: learning.id, sectionId: section.id, status: 'outlined' })
    await render([first])
    user.click(screen.getByRole('button', { name: 'Otros ejercicios' }))
    await waitFor(() =>
      expect(within(screen.getByRole('list', { name: 'Ejercicios de la sección' })).getAllByRole('listitem')).toHaveLength(4),
    )
  })

  test('cada ejercicio muestra título enlazado, objetivo, dificultad y estado', async () => {
    const { render, client, learning, section } = await setup()
    const seed = (status: Exercise['status'], extra: Partial<Exercise> = {}) =>
      client.seedExercise({ learningId: learning.id, sectionId: section.id, status, ...extra })
    const a = seed('outlined', { title: 'Uno', difficulty: 'easy', goal: 'Meta uno' })
    const b = seed('ready', { title: 'Dos', difficulty: 'hard' })
    const c = seed('passed', { title: 'Tres' })
    const d = seed('ready', { title: 'Cuatro', kind: 'reviewOnly' })
    const e = seed('failed', { title: 'Cinco', note: 'El entorno no arranca' })
    await render([a, b, c, d, e])
    const rows = within(screen.getByRole('list', { name: 'Ejercicios de la sección' })).getAllByRole('listitem')
    expect(within(rows[0]).getByRole('link', { name: 'Uno' }).getAttribute('href')).toBe(`/exercises/${a.id}`)
    expect(within(rows[0]).getByText('Meta uno')).toBeTruthy()
    expect(within(rows[0]).getByText('Fácil')).toBeTruthy()
    expect(within(rows[0]).getByText('Por preparar')).toBeTruthy()
    expect(within(rows[1]).getByText('Difícil')).toBeTruthy()
    expect(within(rows[1]).getByText('Listo')).toBeTruthy()
    expect(within(rows[2]).getByText('Superado')).toBeTruthy()
    expect(within(rows[3]).getByText('Solo revisión')).toBeTruthy()
    expect(within(rows[4]).getByText('No se pudo preparar')).toBeTruthy()
    expect(within(rows[4]).getByText('El entorno no arranca')).toBeTruthy()
  })

  test('con una operación prepare en curso el ejercicio aparece como "Preparando…"', async () => {
    const { render, client, learning, section } = await setup()
    const ex = client.seedExercise({ learningId: learning.id, sectionId: section.id, status: 'outlined' })
    await render([ex])
    expect(screen.queryByText('Preparando…')).toBeNull()
    await act(async () => {
      await client.startExercise(ex.id)
    })
    expect(await screen.findByText('Preparando…')).toBeTruthy()
  })

  test('con el plan bloqueado, proponer está deshabilitado', async () => {
    const { render } = await setup({ locked: true })
    await render()
    expect((screen.getByRole('button', { name: 'Practicar' }) as HTMLButtonElement).disabled).toBe(true)
  })
})

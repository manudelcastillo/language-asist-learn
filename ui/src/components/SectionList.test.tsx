import { fireEvent, screen, within } from '@testing-library/react'
import { describe, expect, test, vi } from 'vitest'
import { FakeClient } from '../api/fakeClient'
import type { Exercise, LearningDetail } from '../api/types'
import { renderWithApp } from '../test/renderWithApp'
import { userShim as user } from '../test/userShim'
import SectionList from './SectionList'

const TITLES = ['Uno', 'Dos', 'Tres', 'Cuatro', 'Cinco', 'Seis', 'Siete', 'Ocho']

async function setup({
  titles = TITLES,
  done = [0, 1],
  selected = 2,
  disabled = false,
  repoName = null,
  exercises = (_client, _detail) => [],
}: {
  titles?: string[]
  done?: number[]
  selected?: number
  disabled?: boolean
  repoName?: string | null
  exercises?: (client: FakeClient, detail: LearningDetail) => Exercise[]
} = {}) {
  const client = new FakeClient()
  const detail = client.seedLearning({
    sections: titles.map((title, i) => ({ title, done: done.includes(i) })),
  })
  const onSelect = vi.fn<(id: string) => void>()
  const onChange = vi.fn<(detail: LearningDetail, removedId?: string) => void>()
  await renderWithApp(
    <SectionList
      sections={detail.sections}
      selectedId={detail.sections[selected].id}
      title="Rust"
      repoName={repoName}
      onSelect={onSelect}
      onChange={onChange}
      disabled={disabled}
      exercises={exercises(client, detail)}
    />,
    client,
  )
  return { client, detail, onSelect, onChange }
}

const items = () =>
  within(screen.getByRole('navigation', { name: 'Secciones' })).getAllByRole('listitem')

/** Abre el menú "⋯" de una fila del índice (si no lo está ya) y devuelve el menú. */
function openMenu(row: HTMLElement) {
  const trigger = within(row).getByRole('button', { name: /^Opciones de la sección/ })
  if (trigger.getAttribute('aria-expanded') !== 'true') user.click(trigger)
  // El menú se pinta en un portal, fuera de la fila; el último abierto va al final.
  return [...document.body.querySelectorAll<HTMLElement>('.row-menu')].at(-1)!
}

describe('SectionList', () => {
  test('numera las secciones, marca las hechas, resalta la elegida y muestra el progreso', async () => {
    await setup()
    const rows = items()
    expect(rows).toHaveLength(8)
    expect(within(rows[0]).getByRole('button', { name: /1 · Uno/ })).toBeTruthy()
    expect(rows[0].className).toContain('section-list__item--done')
    expect(rows[2].className).not.toContain('section-list__item--done')
    expect(within(rows[0]).getByRole('img', { name: 'Hecha' })).toBeTruthy()
    expect(within(rows[1]).getByRole('img', { name: 'Hecha' })).toBeTruthy()
    expect(within(rows[2]).queryByRole('img', { name: 'Hecha' })).toBeNull()
    const current = within(rows[2]).getByRole('button', { name: /Tres/ })
    expect(current.getAttribute('aria-current')).toBe('true')
    expect(within(rows[3]).getByRole('button', { name: /Cuatro/ }).getAttribute('aria-current')).toBeNull()
    expect(screen.getByText('2 de 8 hechas')).toBeTruthy()
  })

  test('la tarjeta lleva la tecnología como título, el repo y una barra con las hechas', async () => {
    await setup({ repoName: 'mi-repo' })
    const card = screen.getByRole('navigation', { name: 'Secciones' })
    expect(within(card).getByRole('heading', { name: 'Rust' })).toBeTruthy()
    expect(within(card).getByText('Repo: mi-repo')).toBeTruthy()
    const bar = within(card).getByRole('progressbar')
    expect(bar.getAttribute('aria-valuenow')).toBe('2')
    expect(bar.getAttribute('aria-valuemax')).toBe('8')
  })

  test('sin repo no se muestra la línea del repo', async () => {
    await setup()
    expect(screen.queryByText(/^Repo:/)).toBeNull()
  })

  test('elegir una sección avisa con su id', async () => {
    const { detail, onSelect } = await setup()
    user.click(within(items()[4]).getByRole('button', { name: /Cinco/ }))
    expect(onSelect).toHaveBeenCalledWith(detail.sections[4].id)
  })

  test('el menú "⋯" está cerrado hasta pulsarlo y se cierra con Escape', async () => {
    await setup()
    const row = items()[2]
    expect(screen.queryByRole('button', { name: 'Subir' })).toBeNull()

    openMenu(row)
    expect(screen.getByRole('button', { name: 'Subir' })).toBeTruthy()
    expect(screen.getByRole('button', { name: 'Quitar' })).toBeTruthy()

    fireEvent.keyDown(document, { key: 'Escape' })
    await vi.waitFor(() => expect(screen.queryByRole('button', { name: 'Subir' })).toBeNull())
  })

  test('"Subir" llama a moveSection y entrega el detalle nuevo', async () => {
    const { client, detail, onChange } = await setup()
    const move = vi.spyOn(client, 'moveSection')
    const row = items()[2]
    user.click(within(openMenu(row)).getByRole('button', { name: 'Subir' }))
    expect(move).toHaveBeenCalledWith(detail.sections[2].id, 'up')
    await vi.waitFor(() => expect(onChange).toHaveBeenCalledTimes(1))
    expect(onChange.mock.calls[0][0].sections[1].title).toBe('Tres')
  })

  test('"Subir" está deshabilitado en la primera y "Bajar" en la última', async () => {
    await setup()
    const rows = items()
    expect((within(openMenu(rows[0])).getByRole('button', { name: 'Subir' }) as HTMLButtonElement).disabled).toBe(true)
    expect((within(openMenu(rows[7])).getByRole('button', { name: 'Bajar' }) as HTMLButtonElement).disabled).toBe(true)
    expect((within(openMenu(rows[3])).getByRole('button', { name: 'Bajar' }) as HTMLButtonElement).disabled).toBe(false)
  })

  test('"Quitar" pide confirmación y entrega el detalle con el id quitado', async () => {
    const { client, detail, onChange } = await setup()
    const remove = vi.spyOn(client, 'removeSection')
    const row = items()[3]
    user.click(within(openMenu(row)).getByRole('button', { name: 'Quitar' }))
    expect(remove).not.toHaveBeenCalled()
    const group = screen.getByRole('group', { name: 'Quitar' })
    expect(group.textContent).toContain('Cuatro')
    user.click(within(group).getByRole('button', { name: 'Confirmar' }))
    expect(remove).toHaveBeenCalledWith(detail.sections[3].id)
    await vi.waitFor(() => expect(onChange).toHaveBeenCalledTimes(1))
    expect(onChange.mock.calls[0][0].sections).toHaveLength(7)
    expect(onChange.mock.calls[0][1]).toBe(detail.sections[3].id)
  })

  test('con una sola sección "Quitar" está deshabilitado', async () => {
    await setup({ titles: ['Única'], done: [], selected: 0 })
    const remove = within(openMenu(items()[0])).getByRole('button', { name: 'Quitar' }) as HTMLButtonElement
    expect(remove.disabled).toBe(true)
  })

  test('deshabilitada no deja reordenar ni quitar, pero sí elegir', async () => {
    const { detail, onSelect } = await setup({ disabled: true })
    const row = items()[3]
    expect((within(openMenu(row)).getByRole('button', { name: 'Subir' }) as HTMLButtonElement).disabled).toBe(true)
    expect((within(openMenu(row)).getByRole('button', { name: 'Quitar' }) as HTMLButtonElement).disabled).toBe(true)
    user.click(within(row).getByRole('button', { name: /Cuatro/ }))
    expect(onSelect).toHaveBeenCalledWith(detail.sections[3].id)
  })

  test('junto a cada sección con ejercicios muestra "superados/total" con su etiqueta', async () => {
    await setup({
      exercises: (client, detail) => {
        const sectionId = detail.sections[0].id
        const seed = (status: Exercise['status']) =>
          client.seedExercise({ learningId: detail.id, sectionId, status })
        return [seed('passed'), seed('passed'), seed('ready')]
      },
    })
    const rows = items()
    const mark = within(rows[0]).getByRole('img', { name: '2 de 3 ejercicios superados' })
    expect(mark.textContent).toBe('2/3')
    expect(within(rows[1]).queryByText(/\d\/\d/)).toBeNull()
  })

  test('quitar una sección con ejercicios avisa de cuántos quedarán sin sección', async () => {
    await setup({
      exercises: (client, detail) => [
        client.seedExercise({ learningId: detail.id, sectionId: detail.sections[1].id }),
      ],
    })
    const row = items()[1]
    user.click(within(openMenu(row)).getByRole('button', { name: 'Quitar' }))
    expect(screen.getByRole('group', { name: 'Quitar' }).textContent).toContain(
      '1 ejercicio se quedará sin sección',
    )
  })
})

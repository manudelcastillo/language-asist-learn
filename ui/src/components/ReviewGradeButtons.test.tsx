import { act, fireEvent, screen } from '@testing-library/react'
import { describe, expect, test, vi } from 'vitest'
import { FakeClient } from '../api/fakeClient'
import type { Concept } from '../api/types'
import { renderWithApp } from '../test/renderWithApp'
import ReviewGradeButtons from './ReviewGradeButtons'

async function setup(level: number, props: { busy?: boolean; passed?: boolean } = {}) {
  const client = new FakeClient()
  const concept = client.seedConcept({ level, cards: [{ question: 'P', answer: 'R' }] })
  const onGraded = vi.fn<(concept: Concept) => void>()
  await renderWithApp(<ReviewGradeButtons concept={concept} onGraded={onGraded} {...props} />, client)
  return { client, concept, onGraded }
}

const button = (name: RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement

describe('ReviewGradeButtons', () => {
  test.each([
    [0, 'mañana', 'mañana', 'en 3 días'],
    [1, 'mañana', 'en 3 días', 'en 7 días'],
    [3, 'mañana', 'en 16 días', 'en 35 días'],
    [5, 'mañana', 'en 35 días', 'en 35 días'],
  ])('en la caja %i: Otra vez %s, Bien %s, Fácil %s', async (level, again, good, easy) => {
    await setup(level)
    expect(screen.getByRole('group', { name: '¿Cómo te ha ido?' })).toBeTruthy()
    expect(button(/Otra vez/).textContent).toBe(`Otra vez${again}`)
    expect(button(/Bien/).textContent).toBe(`Bien${good}`)
    expect(button(/Fácil/).textContent).toBe(`Fácil${easy}`)
  })

  test('califica una vez y devuelve el concepto actualizado', async () => {
    const { concept, onGraded } = await setup(0)
    await act(async () => {
      fireEvent.click(button(/Fácil/))
      fireEvent.click(button(/Fácil/))
    })
    expect(onGraded).toHaveBeenCalledTimes(1)
    expect(onGraded.mock.calls[0][0]).toMatchObject({ id: concept.id, level: 2, reviewCount: 1 })
  })

  test('passed = false deja solo Otra vez', async () => {
    await setup(0, { passed: false })
    expect(button(/Otra vez/).disabled).toBe(false)
    expect(button(/Bien/).disabled).toBe(true)
    expect(button(/Fácil/).disabled).toBe(true)
  })

  test('busy deshabilita los tres', async () => {
    await setup(0, { busy: true })
    for (const name of [/Otra vez/, /Bien/, /Fácil/]) expect(button(name).disabled).toBe(true)
  })
})

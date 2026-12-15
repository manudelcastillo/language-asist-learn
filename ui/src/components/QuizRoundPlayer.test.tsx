import { screen, within } from '@testing-library/react'
import { MemoryRouter } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient } from '../api/fakeClient'
import type { QuizResult, QuizRound } from '../api/types'
import { renderWithApp } from '../test/renderWithApp'
import { userShim as user } from '../test/userShim'
import QuizRoundPlayer from './QuizRoundPlayer'

async function setup() {
  const client = new FakeClient()
  const learning = client.seedLearning({ sections: [{ title: 'Ownership', content: 'x' }] })
  const round = await client.proposeQuiz(learning.sections[0].id)
  const onFinished = vi.fn<(result: QuizResult) => void>()
  const view = (r: QuizRound) => (
    <MemoryRouter>
      <QuizRoundPlayer round={r} onFinished={onFinished} />
    </MemoryRouter>
  )
  await renderWithApp(view(round), client)
  return { client, round, onFinished }
}

/** Elige la opción `i` (0-based) y avanza. */
async function answer(i: number, last = false) {
  const options = within(screen.getByRole('list')).getAllByRole('button')
  await user.click(options[i])
  await user.click(screen.getByRole('button', { name: last ? 'Ver resultado' : 'Siguiente' }))
}

describe('QuizRoundPlayer', () => {
  test('marks_best_and_wrong_and_shows_every_why', async () => {
    await setup()
    // Pregunta 1: 3 opciones, la mejor es la 1; se elige la 2.
    await user.click(screen.getByRole('button', { name: 'Opción 2' }))
    expect(screen.getByRole('button', { name: /Mejor opción/ })).toBeTruthy()
    expect(screen.getByRole('button', { name: /Tu respuesta/ })).toBeTruthy()
    for (const n of [1, 2, 3]) expect(screen.getByText(`Porqué de la opción ${n}`)).toBeTruthy()
    for (const b of within(screen.getByRole('list')).getAllByRole('button')) {
      expect((b as HTMLButtonElement).disabled).toBe(true)
    }
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Siguiente' }))
  })

  test('tras Siguiente el foco pasa a la pregunta nueva', async () => {
    await setup()
    await answer(0)
    expect(document.activeElement).toBe(screen.getByRole('article', { name: 'Ronda 1' }))
  })

  test('finishes_with_answers_in_order', async () => {
    const { client } = await setup()
    const finish = vi.spyOn(client, 'finishQuiz')
    // Mejores: 0,1,2,0,0. Se falla la última.
    await answer(0)
    await answer(1)
    await answer(2)
    await answer(0)
    await answer(1, true)
    expect(finish).toHaveBeenCalledTimes(1)
    expect(finish.mock.calls[0][1]).toEqual([0, 1, 2, 0, 1])
    expect(await screen.findByText('4 de 5')).toBeTruthy()
  })

  test('finish_error_keeps_answers_and_retries', async () => {
    const { client } = await setup()
    const finish = vi.spyOn(client, 'finishQuiz')
    client.failWith('finishQuiz', new AppError('internal', 'sin red'))
    await answer(0)
    await answer(0)
    await answer(0)
    await answer(0)
    await answer(0, true)
    expect(await screen.findByRole('alert')).toBeTruthy()
    client.clearFailure('finishQuiz')
    await user.click(screen.getByRole('button', { name: 'Reintentar' }))
    expect(finish).toHaveBeenCalledTimes(2)
    expect(finish.mock.calls[1][1]).toEqual([0, 0, 0, 0, 0])
    expect(await screen.findByText(/de 5/)).toBeTruthy()
  })

  test('repeat_plays_again_without_ai', async () => {
    const { client } = await setup()
    const propose = vi.spyOn(client, 'proposeQuiz')
    for (let i = 0; i < 4; i++) await answer(0)
    await answer(0, true)
    await user.click(await screen.findByRole('button', { name: 'Repetir esta ronda' }))
    expect(screen.getByText('Pregunta 1 de 5')).toBeTruthy()
    expect(propose).not.toHaveBeenCalled()
  })

  test('tras Ver resultado el foco pasa al resultado y tras repetir, a la pregunta 1', async () => {
    await setup()
    for (let i = 0; i < 4; i++) await answer(0)
    await answer(0, true)
    await screen.findByRole('button', { name: 'Repetir esta ronda' })
    expect(document.activeElement).toBe(screen.getByRole('article', { name: 'Ronda 1' }))
    await user.click(screen.getByRole('button', { name: 'Repetir esta ronda' }))
    expect(document.activeElement).toBe(screen.getByRole('article', { name: 'Ronda 1' }))
    expect(screen.getByText('Pregunta 1 de 5')).toBeTruthy()
  })

  test('al cargar la vista no se roba el foco', async () => {
    await setup()
    expect(document.activeElement).toBe(document.body)
  })

  test('mientras se guarda, el botón de resultado queda ocupado y solo se guarda una vez', async () => {
    const { client } = await setup()
    const finish = vi.spyOn(client, 'finishQuiz')
    for (let i = 0; i < 4; i++) await answer(0)
    await user.click(within(screen.getByRole('list')).getAllByRole('button')[0])
    const button = screen.getByRole('button', { name: 'Ver resultado' }) as HTMLButtonElement
    await user.click(button)
    await user.click(button)
    expect(finish).toHaveBeenCalledTimes(1)
    await screen.findByRole('button', { name: 'Repetir esta ronda' })
  })

  test('las preguntas falladas muestran el código en línea sin backticks', async () => {
    const { client, round } = await setup()
    const q = round.questions[0]
    const withCode = { ...round, questions: [{ ...q, prompt: 'Usa `Vec` aquí' }, ...round.questions.slice(1)] }
    vi.spyOn(client, 'finishQuiz')
    const { QuizResultView } = await import('./QuizRoundPlayer')
    const attempt = { correct: 0, total: 5, answers: [9, 9, 9, 9, 9] } as never
    await renderWithApp(
      <MemoryRouter>
        <QuizResultView round={withCode} result={{ attempt, suggested: [] }} onRepeat={() => {}} proposing={false} />
      </MemoryRouter>,
      client,
    )
    expect(screen.getByText('Vec', { selector: 'code' })).toBeTruthy()
    expect(screen.queryByText(/`Vec`/)).toBeNull()
  })

  test('suggestions_link_to_review', async () => {
    await setup()
    // Todas mal: hay conceptos que sugerir.
    for (const wrong of [1, 0, 0, 1]) await answer(wrong)
    await answer(1, true)
    const link = await screen.findByRole('link', { name: 'Ir a Repasar' })
    expect(link.getAttribute('href')).toBe('/repaso/conceptos')
    expect(screen.getByText(/Te hemos sugerido repasar/)).toBeTruthy()
  })
})

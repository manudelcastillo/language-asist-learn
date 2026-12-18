import { screen } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../../api/client'
import { FakeClient } from '../../api/fakeClient'
import { renderWithApp } from '../../test/renderWithApp'
import { userShim as user } from '../../test/userShim'
import LearningPage from '../LearningPage'
import PracticeView from './PracticeView'

function setup() {
  const client = new FakeClient()
  const learning = client.seedLearning({
    technology: 'Rust',
    sections: [{ title: 'Ownership', content: '# Ownership\n\nTexto.' }],
  })
  return { client, learning, section: learning.sections[0] }
}

async function renderPractice(client: FakeClient, learningId: string, sectionId: string) {
  await renderWithApp(
    <MemoryRouter initialEntries={[`/learnings/${learningId}/practice?s=${sectionId}`]}>
      <Routes>
        <Route path="/learnings/:learningId" element={<LearningPage />}>
          <Route path="practice" element={<PracticeView />} />
        </Route>
      </Routes>
    </MemoryRouter>,
    client,
  )
  await screen.findByRole('heading', { level: 1 })
}

describe('QuizPractice', () => {
  test('abrir la vista no pide ninguna ronda y "Empezar ronda" la pide una sola vez', async () => {
    const { client, learning, section } = setup()
    const propose = vi.spyOn(client, 'proposeQuiz')
    await renderPractice(client, learning.id, section.id)
    const start = await screen.findByRole('button', { name: 'Empezar ronda' })
    expect(propose).not.toHaveBeenCalled()
    await user.click(start)
    await user.click(start)
    expect(propose).toHaveBeenCalledTimes(1)
    expect(await screen.findByText('Pregunta 1 de 5')).toBeTruthy()
  })

  test('con la sección proponiendo, el botón sale ocupado', async () => {
    const { client, learning, section } = setup()
    client.quizProposingSections.add(section.id)
    await renderPractice(client, learning.id, section.id)
    const busy = (await screen.findByRole('button', { name: /Preparando preguntas…/ })) as HTMLButtonElement
    expect(busy.disabled).toBe(true)
    expect(busy.getAttribute('aria-busy')).toBe('true')
  })

  test('una ronda terminada muestra su resultado y la anterior, su fecha', async () => {
    const { client, learning, section } = setup()
    const first = await client.proposeQuiz(section.id)
    await client.finishQuiz(first.id, first.questions.map((q) => q.best))
    await client.proposeQuiz(section.id)
    const second = (await client.quizRounds(section.id))[0]
    await client.finishQuiz(second.id, second.questions.map((q) => (q.best + 1) % q.options.length))
    await renderPractice(client, learning.id, section.id)
    expect(await screen.findByText('0 de 5')).toBeTruthy()
    expect(screen.getByText(/5 de 5/)).toBeTruthy()
    expect(screen.getByRole('button', { name: 'Nueva ronda' })).toBeTruthy()
  })

  test('repetir una ronda anterior la juega sin pedir IA y la puntuación se actualiza al terminar', async () => {
    const { client, learning, section } = setup()
    const first = await client.proposeQuiz(section.id)
    await client.finishQuiz(first.id, first.questions.map((q) => q.best))
    const second = await client.proposeQuiz(section.id)
    await client.finishQuiz(second.id, second.questions.map((q) => q.best))
    const propose = vi.spyOn(client, 'proposeQuiz')
    await renderPractice(client, learning.id, section.id)
    await user.click(await screen.findByRole('button', { name: 'Repetir la ronda 1' }))
    expect(screen.getByText('Pregunta 1 de 5')).toBeTruthy()
    for (const q of first.questions) {
      await user.click(screen.getAllByRole('button', { name: /^Opción/ })[(q.best + 1) % q.options.length])
      await user.click(screen.getByRole('button', { name: q.position === 5 ? 'Ver resultado' : 'Siguiente' }))
    }
    expect(await screen.findByText('0 de 5')).toBeTruthy()
    // La lista refleja la nueva nota sin recargar.
    expect(screen.getByText(/5 de 5/)).toBeTruthy()
    expect(propose).not.toHaveBeenCalled()
  })

  test('el panel pide otra ronda una sola vez y sale ocupado', async () => {
    const { client, learning, section } = setup()
    await client.proposeQuiz(section.id)
    const propose = vi.spyOn(client, 'proposeQuiz')
    await renderPractice(client, learning.id, section.id)
    const another = await screen.findByRole('button', { name: 'Pedir otra ronda' })
    await user.click(another)
    expect(another.getAttribute('aria-busy')).toBe('true')
    expect((another as HTMLButtonElement).disabled).toBe(true)
    expect(another.textContent).toContain('Preparando preguntas…')
    await user.click(another)
    expect(propose).toHaveBeenCalledTimes(1)
    expect(await screen.findByText('Pregunta 1 de 5')).toBeTruthy()
  })

  test('una ronda terminada se abre en su resultado', async () => {
    const { client, learning, section } = setup()
    const round = await client.proposeQuiz(section.id)
    await client.finishQuiz(round.id, round.questions.map((q) => q.best))
    await renderPractice(client, learning.id, section.id)
    expect(await screen.findByText('5 de 5')).toBeTruthy()
    expect(screen.getByRole('button', { name: 'Repetir esta ronda' })).toBeTruthy()
    expect(screen.queryByText('Pregunta 1 de 5')).toBeNull()
  })

  test('si falla pedir otra ronda, el error se queda a la vista', async () => {
    const { client, learning, section } = setup()
    await client.proposeQuiz(section.id)
    client.failWith('proposeQuiz', new AppError('internal', 'sin red'))
    await renderPractice(client, learning.id, section.id)
    await user.click(await screen.findByRole('button', { name: 'Pedir otra ronda' }))
    expect(await screen.findByRole('alert')).toBeTruthy()
    // Deja correr la relectura que dispara soltar la marca de "proponiendo".
    await new Promise((r) => setTimeout(r, 50))
    expect(screen.getByRole('alert')).toBeTruthy()
  })
})

import { act, screen, within } from '@testing-library/react'
import { MemoryRouter } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient } from '../api/fakeClient'
import { renderWithApp } from '../test/renderWithApp'
import ReviewHomeCard from './ReviewHomeCard'
import { notifyReviewChanged } from './reviewEvents'

async function renderCard(client: FakeClient) {
  const rendered = await renderWithApp(
    <MemoryRouter>
      <ReviewHomeCard />
    </MemoryRouter>,
    client,
  )
  // Deja llegar el resumen antes de mirar.
  await act(async () => {})
  return rendered
}

describe('ReviewHomeCard', () => {
  test('sin pendientes ni sugerencias no se muestra', async () => {
    const client = new FakeClient()
    const { container } = await renderCard(client)
    expect(container.textContent).toBe('')
    expect(screen.queryByRole('heading', { name: 'Repaso de hoy' })).toBeNull()
  })

  test('con pendientes: cuántos y "Repasar" principal enlazado a /repaso', async () => {
    const client = new FakeClient()
    client.seedConcept({ name: 'Alfa' })
    client.seedConcept({ name: 'Beta' })
    await renderCard(client)
    const card = screen.getByRole('region', { name: 'Repaso de hoy' })
    expect(within(card).getByText('2 conceptos para repasar')).toBeTruthy()
    const review = within(card).getByRole('link', { name: 'Repasar' })
    expect(review.getAttribute('href')).toBe('/repaso')
    expect(review.className).toContain('button--primary')
    expect(within(card).queryByRole('link', { name: /sugerencia/ })).toBeNull()
  })

  test('un solo pendiente va en singular', async () => {
    const client = new FakeClient()
    client.seedConcept({ name: 'Alfa' })
    await renderCard(client)
    expect(screen.getByText('1 concepto para repasar')).toBeTruthy()
  })

  test('solo con sugerencias: enlace a Mis conceptos y sin "Repasar"', async () => {
    const client = new FakeClient()
    client.seedConcept({ name: 'Alfa', status: 'suggested', source: 'auto' })
    client.seedConcept({ name: 'Beta', status: 'suggested', source: 'auto' })
    await renderCard(client)
    const card = screen.getByRole('region', { name: 'Repaso de hoy' })
    const link = within(card).getByRole('link', { name: '2 sugerencias' })
    expect(link.getAttribute('href')).toBe('/repaso/conceptos')
    expect(within(card).queryByRole('link', { name: 'Repasar' })).toBeNull()
  })

  test('lo que vuelve más tarde no cuenta', async () => {
    const client = new FakeClient()
    client.seedConcept({ name: 'Alfa', dueOn: '2999-01-01' })
    const { container } = await renderCard(client)
    expect(container.textContent).toBe('')
  })

  test('vuelve a pedir el resumen al cambiar los repasos', async () => {
    const client = new FakeClient()
    const summary = vi.spyOn(client, 'reviewSummary')
    await renderCard(client)
    expect(summary).toHaveBeenCalledTimes(1)
    client.seedConcept({ name: 'Alfa' })
    await act(async () => notifyReviewChanged())
    expect(summary).toHaveBeenCalledTimes(2)
    expect(screen.getByText('1 concepto para repasar')).toBeTruthy()
  })

  test('si el resumen falla no muestra nada', async () => {
    const client = new FakeClient()
    client.seedConcept({ name: 'Alfa' })
    client.failWith('reviewSummary', new AppError('internal', 'roto'))
    const { container } = await renderCard(client)
    expect(container.textContent).toBe('')
  })
})

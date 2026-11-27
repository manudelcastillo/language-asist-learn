import { screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, makeSettings, type FakeClientOptions } from '../api/fakeClient'
import { renderWithApp } from '../test/renderWithApp'
import Home from './Home'

async function renderHome(options: FakeClientOptions = {}) {
  const client = new FakeClient(options)
  const rendered = await renderWithApp(
    <MemoryRouter>
      <Home />
    </MemoryRouter>,
    client,
  )
  return { client, ...rendered }
}

describe('Home', () => {
  test('muestra el estado vacío de "Mis aprendizajes" y un enlace a Ajustes', async () => {
    await renderHome({ apiKeys: { anthropic: 'sk-ant' } })
    expect(screen.getByRole('heading', { name: 'Mis aprendizajes' })).toBeTruthy()
    expect(screen.getByText(/hito 2/)).toBeTruthy()
    expect(screen.getByRole('link', { name: 'Abrir ajustes de la app' }).getAttribute('href')).toBe('/settings')
  })

  test('avisa "Configura la IA" si falta la key de Anthropic', async () => {
    await renderHome()
    const notice = await screen.findByRole('note')
    expect(notice.textContent).toContain('Configura la IA')
    expect(screen.getByRole('link', { name: 'Ir a Ajustes' }).getAttribute('href')).toBe(
      '/settings',
    )
  })

  test('no avisa si la key está guardada', async () => {
    await renderHome({ apiKeys: { anthropic: 'sk-ant' } })
    // Deja pasar la comprobación inicial antes de dar por buena la ausencia.
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(screen.queryByRole('note')).toBeNull()
  })

  test('no avisa con Ollama ni consulta la key', async () => {
    const client = new FakeClient({ settings: { ai: { ...makeSettings().ai, provider: 'ollama' } } })
    const hasApiKey = vi.spyOn(client, 'hasApiKey')
    await renderWithApp(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
      client,
    )
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(screen.queryByRole('note')).toBeNull()
    expect(hasApiKey).not.toHaveBeenCalled()
  })

  test('si hasApiKey falla muestra el error en vez del aviso', async () => {
    const client = new FakeClient()
    client.failWith('hasApiKey', new AppError('secretStoreUnavailable', 'sin llavero'))
    await renderWithApp(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
      client,
    )
    const alert = await screen.findByRole('alert')
    expect(alert.textContent).toContain('llavero')
    expect(screen.queryByRole('note')).toBeNull()
  })
})

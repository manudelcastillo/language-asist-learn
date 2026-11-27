import { fireEvent, screen } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, makeSettings, type FakeClientOptions } from '../api/fakeClient'
import { renderWithApp } from '../test/renderWithApp'
import Home from './Home'

/** Acciones de usuario mínimas sobre `fireEvent` (el proyecto no usa user-event). */
const userShim = {
  click: (el: HTMLElement) => fireEvent.click(el),
  type: (el: HTMLElement, text: string) => fireEvent.change(el, { target: { value: text } }),
}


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
    expect(await screen.findByText('Aún no tienes aprendizajes.')).toBeTruthy()
    expect(screen.getByRole('heading', { name: 'Repos' })).toBeTruthy()
    expect(await screen.findByText('Aún no has añadido ningún repo.')).toBeTruthy()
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

  test('lista aprendizajes con repo, progreso y enlace, y repos con su permiso', async () => {
    const client = new FakeClient({ apiKeys: { anthropic: 'sk-ant' } })
    const repo = client.seedRepo({ name: 'mi-repo', permissionGrantedAt: new Date().toISOString() })
    const other = client.seedRepo({ name: 'otro-repo' })
    const learning = client.seedLearning({
      technology: 'Rust',
      repoId: repo.id,
      sections: Array.from({ length: 8 }, (_, i) => ({ title: `S${i}`, done: i < 3 })),
    })
    client.seedLearning({ technology: 'Docker' })
    await renderWithApp(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
      client,
    )
    const link = await screen.findByRole('link', { name: /Rust/ })
    expect(link.getAttribute('href')).toBe(`/learnings/${learning.id}`)
    expect(link.textContent).toContain('mi-repo')
    expect(link.textContent).toContain('3/8')
    expect(screen.getByRole('progressbar', { name: /Rust/ }).getAttribute('aria-valuenow')).toBe('3')
    expect(screen.getByRole('link', { name: /Docker/ }).textContent).toContain('sin repo')
    const repoLink = screen.getByRole('link', { name: /^mi-repo/ })
    expect(repoLink.getAttribute('href')).toBe(`/repos/${repo.id}`)
    expect(repoLink.textContent).toContain('Con permiso')
    expect(screen.getByRole('link', { name: /otro-repo/ }).textContent).toContain('Sin permiso')
    expect(other.id).toBeTruthy()
  })

  test('"Nuevo aprendizaje" lleva a /new', async () => {
    const user = userShim
    await renderWithApp(
      <MemoryRouter>
        <Routes>
          <Route path="/" element={<Home />} />
          <Route path="/new" element={<p>nuevo aprendizaje</p>} />
        </Routes>
      </MemoryRouter>,
      new FakeClient({ apiKeys: { anthropic: 'sk-ant' } }),
    )
    await user.click(screen.getByRole('link', { name: 'Nuevo aprendizaje' }))
    expect(await screen.findByText('nuevo aprendizaje')).toBeTruthy()
  })

  test('si falla la carga de las listas muestra el error', async () => {
    const client = new FakeClient({ apiKeys: { anthropic: 'sk-ant' } })
    client.failWith('listLearnings', new AppError('db', 'disco roto'))
    await renderWithApp(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
      client,
    )
    expect((await screen.findByRole('alert')).textContent).toContain('disco roto')
  })
})

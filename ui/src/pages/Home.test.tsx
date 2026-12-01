import { screen, within } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, makeSettings, type FakeClientOptions } from '../api/fakeClient'
import { renderWithApp } from '../test/renderWithApp'
import { userShim } from '../test/userShim'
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
  test('sin aprendizajes: título "Empecemos", tarjeta vacía con enlace a /new y sin tarjeta de repos', async () => {
    await renderHome({ apiKeys: { anthropic: 'sk-ant' } })
    expect(await screen.findByRole('heading', { level: 1, name: 'Empecemos' })).toBeTruthy()
    expect(screen.getByRole('heading', { name: 'Mis aprendizajes' })).toBeTruthy()
    const empty = (await screen.findByText('Aún no tienes aprendizajes.')).closest('.card') as HTMLElement
    expect(empty).toBeTruthy()
    expect(within(empty).getByRole('link', { name: 'Nuevo aprendizaje' }).getAttribute('href')).toBe('/new')
    expect(screen.queryByRole('heading', { name: 'Repos conectados' })).toBeNull()
  })

  test('con aprendizajes el título es "¿Seguimos?" y no hay enlace a Ajustes en el cuerpo', async () => {
    const client = new FakeClient({ apiKeys: { anthropic: 'sk-ant' } })
    client.seedLearning({ technology: 'Rust' })
    await renderWithApp(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
      client,
    )
    expect(await screen.findByRole('heading', { level: 1, name: '¿Seguimos?' })).toBeTruthy()
    await screen.findByRole('heading', { name: 'Rust' })
    expect(screen.queryByRole('link', { name: 'Abrir ajustes de la app' })).toBeNull()
    expect(document.querySelector('a[href="/settings"]')).toBeNull()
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

  test('tarjeta de aprendizaje en curso: repo, resumen, barra y enlace "Continuar"', async () => {
    const client = new FakeClient({ apiKeys: { anthropic: 'sk-ant' } })
    const repo = client.seedRepo({ name: 'mi-repo' })
    const learning = client.seedLearning({
      technology: 'Rust',
      repoId: repo.id,
      sections: Array.from({ length: 9 }, (_, i) => ({ title: `S${i}`, done: i < 2 })),
    })
    client.seedLearning({ technology: 'Docker' })
    await renderWithApp(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
      client,
    )
    const card = (await screen.findByRole('heading', { name: 'Rust' })).closest('li') as HTMLElement
    expect(within(card).getByText('mi-repo')).toBeTruthy()
    expect(within(card).getByText('2 de 9 secciones · 22%')).toBeTruthy()
    const bar = within(card).getByRole('progressbar', { name: /Rust/ })
    expect(bar.getAttribute('aria-valuenow')).toBe('2')
    expect(bar.getAttribute('aria-valuemax')).toBe('9')
    const cont = within(card).getByRole('link', { name: 'Continuar' })
    expect(cont.getAttribute('href')).toBe(`/learnings/${learning.id}`)
    expect(cont.getAttribute('aria-describedby')).toBe(within(card).getByRole('heading', { name: 'Rust' }).id)
    const docker = screen.getByRole('heading', { name: 'Docker' }).closest('li') as HTMLElement
    expect(docker.textContent).toContain('sin repo')
  })

  test('con todas las secciones hechas el enlace dice "Repasar"', async () => {
    const client = new FakeClient({ apiKeys: { anthropic: 'sk-ant' } })
    const learning = client.seedLearning({
      technology: 'Go',
      sections: Array.from({ length: 9 }, (_, i) => ({ title: `S${i}`, done: true })),
    })
    await renderWithApp(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
      client,
    )
    const card = (await screen.findByRole('heading', { name: 'Go' })).closest('li') as HTMLElement
    expect(within(card).getByText('9 de 9 secciones · 100%')).toBeTruthy()
    expect(within(card).getByRole('link', { name: 'Repasar' }).getAttribute('href')).toBe(`/learnings/${learning.id}`)
    expect(within(card).queryByRole('link', { name: 'Continuar' })).toBeNull()
  })

  test('sin secciones no hay barra y el enlace dice "Abrir"', async () => {
    const client = new FakeClient({ apiKeys: { anthropic: 'sk-ant' } })
    client.seedLearning({ technology: 'Zig', sections: [] })
    await renderWithApp(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
      client,
    )
    const card = (await screen.findByRole('heading', { name: 'Zig' })).closest('li') as HTMLElement
    expect(within(card).queryByRole('progressbar')).toBeNull()
    expect(within(card).getByRole('link', { name: 'Abrir' })).toBeTruthy()
  })

  test('la tarjeta "Repos conectados" lista cada repo con su permiso', async () => {
    const client = new FakeClient({ apiKeys: { anthropic: 'sk-ant' } })
    const repo = client.seedRepo({ name: 'mi-repo', permissionGrantedAt: new Date().toISOString() })
    const other = client.seedRepo({ name: 'otro-repo' })
    await renderWithApp(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
      client,
    )
    const card = (await screen.findByRole('heading', { name: 'Repos conectados' })).closest('.card') as HTMLElement
    const repoLink = within(card).getByRole('link', { name: /^mi-repo/ })
    expect(repoLink.getAttribute('href')).toBe(`/repos/${repo.id}`)
    expect(repoLink.textContent).toContain('Con permiso')
    const otherLink = within(card).getByRole('link', { name: /^otro-repo/ })
    expect(otherLink.getAttribute('href')).toBe(`/repos/${other.id}`)
    expect(otherLink.textContent).toContain('Sin permiso')
  })

  test('"Nuevo aprendizaje" lleva a /new', async () => {
    const user = userShim
    const { container } = await renderWithApp(
      <MemoryRouter>
        <Routes>
          <Route path="/" element={<Home />} />
          <Route path="/new" element={<p>nuevo aprendizaje</p>} />
        </Routes>
      </MemoryRouter>,
      new FakeClient({ apiKeys: { anthropic: 'sk-ant' } }),
    )
    // El botón principal de la cabecera (no el de la tarjeta vacía).
    await user.click(container.querySelector('a.button--large') as HTMLElement)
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

  test('con pendientes, la tarjeta "Repaso de hoy" va encima de "Mis aprendizajes"', async () => {
    const client = new FakeClient({ apiKeys: { anthropic: 'sk-ant' } })
    client.seedConcept({ name: 'Alfa' })
    await renderWithApp(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
      client,
    )
    const card = await screen.findByRole('region', { name: 'Repaso de hoy' })
    const learnings = screen.getByRole('heading', { name: 'Mis aprendizajes' })
    expect(card.compareDocumentPosition(learnings) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
    expect(within(card).getByRole('link', { name: 'Repasar' }).getAttribute('href')).toBe('/repaso')
  })

  test('sin pendientes ni sugerencias no hay tarjeta de repaso', async () => {
    const client = new FakeClient({ apiKeys: { anthropic: 'sk-ant' } })
    client.seedLearning({ technology: 'Rust' })
    await renderWithApp(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
      client,
    )
    await screen.findByRole('heading', { name: 'Rust' })
    expect(screen.queryByRole('region', { name: 'Repaso de hoy' })).toBeNull()
  })
})

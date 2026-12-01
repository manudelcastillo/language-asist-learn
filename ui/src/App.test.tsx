import { render, screen } from '@testing-library/react'
import { describe, expect, test } from 'vitest'
import { ApiProvider } from './api/ApiContext'
import { AppError } from './api/client'
import { FakeClient, makeProfileInput } from './api/fakeClient'
import App from './App'

function renderApp(client: FakeClient) {
  return render(
    <ApiProvider client={client}>
      <App />
    </ApiProvider>,
  )
}

async function clientWithProfile(settings?: ConstructorParameters<typeof FakeClient>[0]) {
  const client = new FakeClient(settings)
  await client.saveProfile(makeProfileInput())
  return client
}

describe('App', () => {
  test('sin perfil renderiza el onboarding', async () => {
    renderApp(new FakeClient())
    expect(await screen.findByRole('heading', { name: 'Cuéntanos sobre ti' })).toBeTruthy()
    expect(window.location.hash).toBe('#/onboarding')
  })

  test('con perfil renderiza Home', async () => {
    renderApp(await clientWithProfile())
    expect(await screen.findByRole('heading', { level: 1, name: 'Empecemos' })).toBeTruthy()
    expect(screen.getByRole('link', { name: 'Ajustes' })).toBeTruthy()
  })

  test('sin perfil, otras rutas también llevan al onboarding', async () => {
    window.location.hash = '#/settings'
    renderApp(new FakeClient())
    expect(await screen.findByRole('heading', { name: 'Cuéntanos sobre ti' })).toBeTruthy()
  })

  test('con perfil, /settings renderiza Ajustes', async () => {
    window.location.hash = '#/settings'
    renderApp(await clientWithProfile())
    expect(await screen.findByRole('heading', { name: 'Ajustes' })).toBeTruthy()
  })

  test('si uiLanguage es en, los textos salen en inglés', async () => {
    renderApp(await clientWithProfile({ settings: { uiLanguage: 'en' } }))
    expect(await screen.findByRole('heading', { level: 1, name: "Let's get started" })).toBeTruthy()
    expect(screen.getByRole('link', { name: 'Settings' })).toBeTruthy()
    expect(document.documentElement.lang).toBe('en')
  })

  test('muestra el estado de carga mientras carga', async () => {
    renderApp(new FakeClient())
    expect(screen.getByText('Cargando…')).toBeTruthy()
    await screen.findByRole('heading', { name: 'Cuéntanos sobre ti' })
  })

  test('si falla la carga muestra el error', async () => {
    const client = new FakeClient()
    client.failWith('getProfile', new AppError('db', 'disco roto'))
    renderApp(client)
    const alert = await screen.findByRole('alert')
    expect(alert.textContent).toContain('Error en la base de datos local')
    expect(alert.textContent).toContain('disco roto')
  })
})

import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { describe, expect, test, vi } from 'vitest'
import { ApiProvider } from '../api/ApiContext'
import { FakeClient, makeProfileInput, type FakeClientOptions } from '../api/fakeClient'
import App from '../App'

const KEY_SAVED = 'Hay una API key guardada. Escribe otra solo si quieres sustituirla.'

/** Monta la app completa en Ajustes, con perfil, y espera a que cargue la sección de IA. */
async function renderSettings(options: FakeClientOptions = {}) {
  const client = new FakeClient({
    apiKeys: { anthropic: 'sk-ant' },
    ...options,
  })
  await client.saveProfile(
    makeProfileInput({
      knownLanguages: [{ name: 'Rust', level: 'advanced' }],
      yearsExperience: 7,
    }),
  )
  window.location.hash = '#/settings'
  render(
    <ApiProvider client={client}>
      <App />
    </ApiProvider>,
  )
  await screen.findByRole('heading', { name: 'Ajustes' })
  await screen.findByText(KEY_SAVED)
  return client
}

describe('Settings', () => {
  test('el perfil se carga con los valores actuales', async () => {
    await renderSettings()
    expect((screen.getByLabelText('Lenguaje 1') as HTMLInputElement).value).toBe('Rust')
    expect((screen.getByLabelText('Nivel del lenguaje 1') as HTMLSelectElement).value).toBe(
      'advanced',
    )
    expect((screen.getByLabelText('Años de experiencia programando') as HTMLInputElement).value).toBe(
      '7',
    )
  })

  test('cambiar el idioma a inglés y guardar llama a saveSettings y traduce la interfaz', async () => {
    const client = await renderSettings()
    const saveSettings = vi.spyOn(client, 'saveSettings')

    fireEvent.change(screen.getByLabelText('Idioma de la interfaz'), { target: { value: 'en' } })
    // Hasta guardar, la interfaz no cambia.
    expect(screen.getByRole('heading', { name: 'Ajustes' })).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: 'Guardar idioma' }))

    expect(await screen.findByRole('heading', { name: 'Settings' })).toBeTruthy()
    expect(saveSettings).toHaveBeenCalledWith(expect.objectContaining({ uiLanguage: 'en' }))
    expect(screen.getByLabelText('Interface language')).toBeTruthy()
  })

  test('el idioma del contenido admite "igual que la interfaz" (null)', async () => {
    const client = await renderSettings({ settings: { contentLanguage: 'es' } })
    const content = screen.getByLabelText('Idioma del contenido') as HTMLSelectElement
    expect(content.value).toBe('es')
    expect(Array.from(content.options).map((o) => o.textContent)).toEqual([
      'Igual que la interfaz',
      'Español',
      'English',
    ])

    fireEvent.change(content, { target: { value: '' } })
    fireEvent.click(screen.getByRole('button', { name: 'Guardar idioma' }))

    await screen.findByText('Idioma guardado')
    expect((await client.getSettings()).contentLanguage).toBeNull()
  })

  test('"Borrar API key" llama a deleteApiKey("anthropic")', async () => {
    const client = await renderSettings()
    const deleteApiKey = vi.spyOn(client, 'deleteApiKey')

    fireEvent.click(screen.getByRole('button', { name: 'Borrar API key' }))

    await waitFor(() => expect(deleteApiKey).toHaveBeenCalledWith('anthropic'))
    await screen.findByText('No hay ninguna API key guardada para este proveedor.')
    expect(await client.hasApiKey('anthropic')).toBe(false)
  })

  test('al cambiar el idioma, la notificación sale ya en el idioma nuevo', async () => {
    await renderSettings()

    fireEvent.change(screen.getByLabelText('Idioma de la interfaz'), { target: { value: 'en' } })
    fireEvent.click(screen.getByRole('button', { name: 'Guardar idioma' }))

    await screen.findByText('Language saved')
    expect(screen.queryByText('Idioma guardado')).toBeNull()
  })

  test('cada sección confirma el guardado con una notificación', async () => {
    await renderSettings()

    fireEvent.click(screen.getByRole('button', { name: 'Guardar idioma' }))
    await screen.findByText('Idioma guardado')

    fireEvent.click(screen.getByRole('button', { name: 'Guardar perfil' }))
    await screen.findByText('Perfil guardado')

    fireEvent.click(screen.getByRole('button', { name: 'Guardar configuración de IA' }))
    await screen.findByText('Configuración de IA guardada')
  })

  test('borrar la API key lo confirma con una notificación', async () => {
    await renderSettings()

    fireEvent.click(screen.getByRole('button', { name: 'Borrar API key' }))

    await screen.findByText('API key borrada')
  })
})

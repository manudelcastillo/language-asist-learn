import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { describe, expect, test, vi } from 'vitest'
import { ApiProvider } from '../api/ApiContext'
import { AppError } from '../api/client'
import { FakeClient } from '../api/fakeClient'
import App from '../App'

/** Monta la app completa (sin perfil arranca en el onboarding) y completa el paso 1. */
async function completeProfileStep(client: FakeClient) {
  render(
    <ApiProvider client={client}>
      <App />
    </ApiProvider>,
  )
  await screen.findByRole('heading', { name: 'Cuéntanos sobre ti' })
  expect(screen.getByText('Paso 1 de 2')).toBeTruthy()
  fireEvent.change(screen.getByLabelText('Lenguaje 1'), { target: { value: 'Python' } })
  fireEvent.click(screen.getByRole('button', { name: 'Guardar perfil' }))
  await screen.findByRole('heading', { name: 'Configura la IA' })
  expect(screen.getByText('Paso 2 de 2')).toBeTruthy()
  // Espera a que el formulario de IA termine de consultar la key.
  await screen.findByText('No hay ninguna API key guardada para este proveedor.')
}

describe('Onboarding', () => {
  test('el paso 1 guarda el perfil y pasa al paso 2', async () => {
    const client = new FakeClient()
    await completeProfileStep(client)
    expect((await client.getProfile())?.knownLanguages).toEqual([
      { name: 'Python', level: 'beginner' },
    ])
  })

  test('"Configurar más tarde" lleva a Home sin guardar ajustes', async () => {
    const client = new FakeClient()
    const saveSettings = vi.spyOn(client, 'saveSettings')
    await completeProfileStep(client)

    fireEvent.click(screen.getByRole('button', { name: 'Configurar más tarde' }))

    expect(await screen.findByRole('heading', { name: 'Inicio' })).toBeTruthy()
    expect(window.location.hash).toBe('#/')
    expect(saveSettings).not.toHaveBeenCalled()
  })

  test('terminar el paso 2 guarda la IA y lleva a Home', async () => {
    const client = new FakeClient()
    await completeProfileStep(client)

    fireEvent.change(screen.getByLabelText('Proveedor'), { target: { value: 'ollama' } })
    fireEvent.click(screen.getByRole('button', { name: 'Guardar configuración de IA' }))

    expect(await screen.findByRole('heading', { name: 'Inicio' })).toBeTruthy()
    expect((await client.getSettings()).ai.provider).toBe('ollama')
  })

  test('"Configurar más tarde" se deshabilita mientras se guarda la IA', async () => {
    const client = new FakeClient()
    await completeProfileStep(client)
    let finishSave: () => void = () => {}
    vi.spyOn(client, 'saveSettings').mockImplementation(
      (settings) =>
        new Promise<void>((resolve) => {
          finishSave = () => {
            void FakeClient.prototype.saveSettings.call(client, settings).then(resolve)
          }
        }),
    )
    const later = screen.getByRole('button', { name: 'Configurar más tarde' })
    expect(later).toHaveProperty('disabled', false)

    fireEvent.change(screen.getByLabelText('Proveedor'), { target: { value: 'ollama' } })
    fireEvent.click(screen.getByRole('button', { name: 'Guardar configuración de IA' }))

    await waitFor(() => expect(later).toHaveProperty('disabled', true))
    finishSave()
    expect(await screen.findByRole('heading', { name: 'Inicio' })).toBeTruthy()
  })

  test('"Configurar más tarde" se vuelve a habilitar si el guardado falla', async () => {
    const client = new FakeClient()
    await completeProfileStep(client)
    client.failWith('saveSettings', new AppError('db', 'disco lleno'))

    fireEvent.change(screen.getByLabelText('Proveedor'), { target: { value: 'ollama' } })
    fireEvent.click(screen.getByRole('button', { name: 'Guardar configuración de IA' }))

    await screen.findByRole('alert')
    expect(screen.getByRole('button', { name: 'Configurar más tarde' })).toHaveProperty(
      'disabled',
      false,
    )
  })
})

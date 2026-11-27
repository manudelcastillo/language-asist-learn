import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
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

  describe('Ejercicios', () => {
    const section = () => screen.getByRole('region', { name: 'Ejercicios' })

    test('la sección existe con el id al que enlaza "Ver cómo arreglarlo"', async () => {
      await renderSettings()
      expect(document.getElementById('settings-exercises')).toBe(section())
    })

    test('con #settings-exercises en la URL se desplaza hasta la sección', async () => {
      const scrollIntoView = vi.fn()
      Element.prototype.scrollIntoView = scrollIntoView
      window.location.hash = '#/settings#settings-exercises'
      const client = new FakeClient()
      await client.saveProfile(makeProfileInput({ knownLanguages: [{ name: 'Rust', level: 'advanced' }] }))
      render(
        <ApiProvider client={client}>
          <App />
        </ApiProvider>,
      )
      await screen.findByRole('heading', { name: 'Ajustes' })
      await waitFor(() => expect(scrollIntoView).toHaveBeenCalled())
      expect(scrollIntoView.mock.contexts[0]).toBe(document.getElementById('settings-exercises'))
    })

    test('muestra la carpeta por defecto y, guardada, la elegida', async () => {
      await renderSettings({ settings: { workspaceDir: '/home/yo/ejercicios' } })
      const input = within(section()).getByLabelText('Carpeta de trabajo') as HTMLInputElement
      expect(input.value).toBe('/home/yo/ejercicios')
      expect(within(section()).getByText('Carpeta actual: /home/yo/ejercicios')).toBeTruthy()
    })

    test('sin carpeta guardada se ve la de por defecto', async () => {
      await renderSettings()
      expect(within(section()).getByText('Carpeta actual: ~/language-asist-learn')).toBeTruthy()
    })

    test('"Elegir carpeta…" rellena el campo y "Guardar" llama a saveSettings con workspaceDir', async () => {
      const client = await renderSettings({ pickedFolder: '/datos/lal' })
      const saveSettings = vi.spyOn(client, 'saveSettings')
      fireEvent.click(within(section()).getByRole('button', { name: 'Elegir carpeta…' }))
      await waitFor(() =>
        expect((within(section()).getByLabelText('Carpeta de trabajo') as HTMLInputElement).value).toBe('/datos/lal'),
      )
      fireEvent.click(within(section()).getByRole('button', { name: 'Guardar' }))
      await screen.findByText('Carpeta de trabajo guardada')
      expect(saveSettings).toHaveBeenCalledWith(expect.objectContaining({ workspaceDir: '/datos/lal', uiLanguage: 'es' }))
      expect(within(section()).getByText('Carpeta actual: /datos/lal')).toBeTruthy()
    })

    test('un campo en blanco se guarda como null', async () => {
      const client = await renderSettings({ settings: { workspaceDir: '/x' } })
      const saveSettings = vi.spyOn(client, 'saveSettings')
      fireEvent.change(within(section()).getByLabelText('Carpeta de trabajo'), { target: { value: '   ' } })
      fireEvent.click(within(section()).getByRole('button', { name: 'Guardar' }))
      await waitFor(() => expect(saveSettings).toHaveBeenCalledWith(expect.objectContaining({ workspaceDir: null })))
    })

    test('una ruta inválida muestra el error', async () => {
      const client = await renderSettings()
      client.failWith('saveSettings', new AppError('invalidInput', 'entrada no válida: la ruta no existe'))
      fireEvent.change(within(section()).getByLabelText('Carpeta de trabajo'), { target: { value: '/no' } })
      fireEvent.click(within(section()).getByRole('button', { name: 'Guardar' }))
      expect((await within(section()).findByRole('alert')).textContent).toContain('la ruta no existe')
    })

    test('muestra Docker listo con su versión', async () => {
      await renderSettings({ docker: { state: 'ready', version: '29.1.0', commands: [] } })
      expect(await within(section()).findByText('Docker listo (versión 29.1.0)')).toBeTruthy()
    })

    test('muestra cuántos entornos hay y lo que ocupan, y "Borrar entornos" los quita', async () => {
      const client = new FakeClient({ apiKeys: { anthropic: 'sk-ant' } })
      client.seedExercise()
      client.seedExercise()
      await client.saveProfile(makeProfileInput({ knownLanguages: [{ name: 'Rust', level: 'advanced' }] }))
      const removeEnvImages = vi.spyOn(client, 'removeEnvImages')
      window.location.hash = '#/settings'
      render(
        <ApiProvider client={client}>
          <App />
        </ApiProvider>,
      )
      expect(await within(await screen.findByRole('region', { name: 'Ejercicios' })).findByText('2 entornos · 1,0 GB')).toBeTruthy()

      fireEvent.click(within(section()).getByRole('button', { name: 'Borrar entornos' }))
      const group = within(section()).getByRole('group', { name: 'Borrar entornos' })
      expect(group.textContent).toContain('Se reconstruyen')
      fireEvent.click(within(group).getByRole('button', { name: 'Confirmar' }))

      await waitFor(() => expect(removeEnvImages).toHaveBeenCalledTimes(1))
      await screen.findByText('2 entornos borrados')
      expect(await within(section()).findByText('0 entornos · 0,0 KB')).toBeTruthy()
    })

    test('si borrar entornos falla, el error sale en la sección', async () => {
      const client = await renderSettings()
      client.failWith('removeEnvImages', new AppError('docker', 'Docker ha fallado'))
      fireEvent.click(within(section()).getByRole('button', { name: 'Borrar entornos' }))
      fireEvent.click(within(within(section()).getByRole('group', { name: 'Borrar entornos' })).getByRole('button', { name: 'Confirmar' }))
      expect(await within(section()).findByRole('alert')).toBeTruthy()
    })
  })
})

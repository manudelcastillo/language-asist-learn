import { fireEvent, screen, waitFor } from '@testing-library/react'
import { describe, expect, test, vi } from 'vitest'
import { AppError } from '../api/client'
import { FakeClient, makeSettings, type FakeClientOptions } from '../api/fakeClient'
import type { AppSettings } from '../api/types'
import { renderWithApp } from '../test/renderWithApp'
import AiSetupForm from './AiSetupForm'

const KEY_SAVED = 'Hay una API key guardada. Escribe otra solo si quieres sustituirla.'
const KEY_MISSING = 'No hay ninguna API key guardada para este proveedor.'

/** Renderiza el formulario y espera a que cargue el estado de la key. */
async function renderForm(options: FakeClientOptions = {}, allowDeleteKey = false) {
  const client = new FakeClient(options)
  const onDone = vi.fn()
  const rendered = await renderWithApp(
    <AiSetupForm onDone={onDone} allowDeleteKey={allowDeleteKey} />,
    client,
  )
  if ((options.settings?.ai?.provider ?? 'anthropic') !== 'ollama') {
    await screen.findByText(options.apiKeys ? KEY_SAVED : KEY_MISSING)
  }
  return { client, onDone, ...rendered }
}

/** Ajustes de IA que envía el formulario con Anthropic sin tocar nada. */
const ANTHROPIC_FORM = { ...makeSettings().ai, model: 'claude-opus-5-5' }

function aiSettings(ai: Partial<AppSettings['ai']>): Partial<AppSettings> {
  return { ai: { ...makeSettings().ai, ...ai } }
}

function click(name: string) {
  fireEvent.click(screen.getByRole('button', { name }))
}

function typeKey(key: string) {
  fireEvent.change(screen.getByLabelText('API key'), { target: { value: key } })
}

function selectProvider(provider: string) {
  fireEvent.change(screen.getByLabelText('Proveedor'), { target: { value: provider } })
}

function modelSelect() {
  return screen.getByLabelText('Modelo') as HTMLSelectElement
}

function optionValues(select: HTMLSelectElement) {
  return Array.from(select.options).map((o) => o.value)
}

describe('AiSetupForm', () => {
  test('parte de los ajustes actuales', async () => {
    await renderForm({
      settings: aiSettings({
        provider: 'openai',
        model: 'gpt-x',
        openaiBaseUrl: 'https://llm.example/v1',
      }),
    })
    expect((screen.getByLabelText('Proveedor') as HTMLSelectElement).value).toBe('openai')
    expect((screen.getByLabelText('URL base') as HTMLInputElement).value).toBe(
      'https://llm.example/v1',
    )
    expect(modelSelect().value).toBe('gpt-x')
  })

  test('con Ollama oculta el campo de key', async () => {
    await renderForm({ settings: aiSettings({ provider: 'ollama' }) })
    expect(screen.queryByLabelText('API key')).toBeNull()
    expect((screen.getByLabelText('URL base') as HTMLInputElement).value).toBe(
      'http://localhost:11434',
    )
  })

  test('al elegir Ollama desaparece el campo de key', async () => {
    await renderForm()
    expect(screen.getByLabelText('API key').getAttribute('type')).toBe('password')
    selectProvider('ollama')
    expect(screen.queryByLabelText('API key')).toBeNull()
  })

  test('con Anthropic la URL base está dentro de Avanzado', async () => {
    await renderForm()
    const url = screen.getByLabelText('URL base') as HTMLInputElement
    expect(url.value).toBe('https://api.anthropic.com')
    const details = url.closest('details')
    expect(details?.querySelector('summary')?.textContent).toBe('Avanzado')
    selectProvider('openai')
    expect(screen.getByLabelText('URL base').closest('details')).toBeNull()
  })

  test('muestra si hay una key guardada', async () => {
    await renderForm({ apiKeys: { anthropic: 'sk-ant' } })
    expect(screen.getByText(KEY_SAVED)).toBeTruthy()
  })

  test('con Anthropic precarga claude-opus-5-5 tras "Cargar modelos"', async () => {
    const { client } = await renderForm({
      apiKeys: { anthropic: 'sk-ant' },
      models: {
        anthropic: [
          { id: 'claude-haiku-5', displayName: 'Claude Haiku 5' },
          { id: 'claude-opus-5-5', displayName: 'Claude Opus 5.5' },
        ],
      },
    })
    const listModels = vi.spyOn(client, 'listModels')

    click('Cargar modelos')

    await screen.findByRole('option', { name: 'Claude Haiku 5' })
    expect(listModels).toHaveBeenCalledWith(ANTHROPIC_FORM, undefined)
    expect(optionValues(modelSelect())).toEqual(['claude-haiku-5', 'claude-opus-5-5'])
    expect(modelSelect().value).toBe('claude-opus-5-5')
  })

  test('con OpenAI no preselecciona modelo y guarda el elegido', async () => {
    const { client, onDone, setSettings } = await renderForm({
      settings: aiSettings({ provider: 'openai' }),
      apiKeys: { openai: 'sk-oa' },
      models: { openai: [{ id: 'gpt-a', displayName: null }, { id: 'gpt-b', displayName: null }] },
    })

    click('Cargar modelos')
    await screen.findByRole('option', { name: 'gpt-b' })
    expect(modelSelect().value).toBe('')

    fireEvent.change(modelSelect(), { target: { value: 'gpt-b' } })
    fireEvent.change(screen.getByLabelText('URL base'), {
      target: { value: 'https://llm.example/v1' },
    })
    click('Guardar configuración de IA')

    await waitFor(() => expect(onDone).toHaveBeenCalledTimes(1))
    const saved = await client.getSettings()
    expect(saved.ai).toMatchObject({
      provider: 'openai',
      model: 'gpt-b',
      openaiBaseUrl: 'https://llm.example/v1',
    })
    expect(setSettings).toHaveBeenLastCalledWith(saved)
  })

  test('"Cargar modelos" usa los valores del formulario y la key escrita sin guardar nada', async () => {
    const { client, setSettings } = await renderForm({
      settings: aiSettings({ provider: 'openai' }),
      models: { openai: [{ id: 'gpt-a', displayName: null }] },
    })
    const setApiKey = vi.spyOn(client, 'setApiKey')
    const saveSettings = vi.spyOn(client, 'saveSettings')
    const listModels = vi.spyOn(client, 'listModels')
    await screen.findByText(KEY_MISSING)

    typeKey('sk-oa-nueva')
    fireEvent.change(screen.getByLabelText('URL base'), {
      target: { value: ' https://llm.example/v1 ' },
    })
    click('Cargar modelos')

    await screen.findByRole('option', { name: 'gpt-a' })
    expect(listModels).toHaveBeenCalledWith(
      { ...makeSettings().ai, provider: 'openai', openaiBaseUrl: 'https://llm.example/v1' },
      'sk-oa-nueva',
    )
    expect(setApiKey).not.toHaveBeenCalled()
    expect(saveSettings).not.toHaveBeenCalled()
    expect(setSettings).not.toHaveBeenCalled()
    expect(await client.hasApiKey('openai')).toBe(false)
    expect((await client.getSettings()).ai.openaiBaseUrl).toBe('https://api.openai.com/v1')
    expect((screen.getByLabelText('API key') as HTMLInputElement).value).toBe('sk-oa-nueva')
    expect(screen.getByText(KEY_MISSING)).toBeTruthy()
  })

  test('"Probar conexión" usa el modelo elegido sin guardar nada', async () => {
    const { client, setSettings } = await renderForm({
      models: {
        anthropic: [
          { id: 'claude-haiku-5', displayName: 'Claude Haiku 5' },
          { id: 'claude-opus-5-5', displayName: 'Claude Opus 5.5' },
        ],
      },
    })
    const setApiKey = vi.spyOn(client, 'setApiKey')
    const saveSettings = vi.spyOn(client, 'saveSettings')
    const testConnection = vi.spyOn(client, 'testConnection')

    typeKey('sk-ant-nueva')
    click('Cargar modelos')
    await screen.findByRole('option', { name: 'Claude Haiku 5' })
    fireEvent.change(modelSelect(), { target: { value: 'claude-haiku-5' } })
    click('Probar conexión')

    const status = await screen.findByRole('status')
    expect(status.textContent).toContain('✓')
    expect(testConnection).toHaveBeenCalledWith(
      { ...makeSettings().ai, model: 'claude-haiku-5' },
      'sk-ant-nueva',
    )
    expect(setApiKey).not.toHaveBeenCalled()
    expect(saveSettings).not.toHaveBeenCalled()
    expect(setSettings).not.toHaveBeenCalled()
    expect(await client.hasApiKey('anthropic')).toBe(false)
    expect((screen.getByLabelText('API key') as HTMLInputElement).value).toBe('sk-ant-nueva')
  })

  test('sin key escrita, cargar y probar usan la key guardada (sin pasar key)', async () => {
    const { client } = await renderForm({ apiKeys: { anthropic: 'sk-ant' } })
    const listModels = vi.spyOn(client, 'listModels')
    const testConnection = vi.spyOn(client, 'testConnection')

    typeKey('   ')
    click('Cargar modelos')
    await screen.findByRole('option', { name: 'Claude Opus 5.5' })
    click('Probar conexión')
    await screen.findByRole('status')

    expect(listModels).toHaveBeenCalledWith(ANTHROPIC_FORM, undefined)
    expect(testConnection).toHaveBeenCalledWith(ANTHROPIC_FORM, undefined)
  })

  test('"Guardar" guarda la key escrita y después los ajustes, sin la key', async () => {
    const { client, onDone, setSettings } = await renderForm()
    const calls: string[] = []
    const setApiKey = vi.spyOn(client, 'setApiKey')
    setApiKey.mockImplementation(async (provider, key) => {
      calls.push('setApiKey')
      return FakeClient.prototype.setApiKey.call(client, provider, key)
    })
    const saveSettings = vi.spyOn(client, 'saveSettings')
    saveSettings.mockImplementation(async (settings) => {
      calls.push('saveSettings')
      return FakeClient.prototype.saveSettings.call(client, settings)
    })

    typeKey('sk-ant-nueva')
    click('Guardar configuración de IA')

    await waitFor(() => expect(onDone).toHaveBeenCalledTimes(1))
    expect(calls).toEqual(['setApiKey', 'saveSettings'])
    expect(setApiKey).toHaveBeenCalledWith('anthropic', 'sk-ant-nueva')
    expect(await client.hasApiKey('anthropic')).toBe(true)
    expect(screen.getByText(KEY_SAVED)).toBeTruthy()
    expect((screen.getByLabelText('API key') as HTMLInputElement).value).toBe('')
    expect(JSON.stringify(saveSettings.mock.calls)).not.toContain('sk-ant-nueva')
    expect(JSON.stringify(setSettings.mock.calls)).not.toContain('sk-ant-nueva')
  })

  test('sin key escrita no llama a setApiKey', async () => {
    const { client, onDone } = await renderForm({ apiKeys: { anthropic: 'sk-ant' } })
    const setApiKey = vi.spyOn(client, 'setApiKey')

    click('Guardar configuración de IA')

    await waitFor(() => expect(onDone).toHaveBeenCalledTimes(1))
    expect(setApiKey).not.toHaveBeenCalled()
  })

  test('cambiar de proveedor resetea modelo, lista y resultado de la prueba', async () => {
    await renderForm({
      settings: aiSettings({ provider: 'openai', model: 'gpt-a' }),
      apiKeys: { openai: 'sk-oa', anthropic: 'sk-ant' },
      models: { openai: [{ id: 'gpt-a', displayName: null }, { id: 'gpt-b', displayName: null }] },
    })

    click('Cargar modelos')
    await screen.findByRole('option', { name: 'gpt-b' })
    click('Probar conexión')
    await screen.findByRole('status')
    typeKey('sk-a-medias')

    selectProvider('anthropic')

    expect(modelSelect().value).toBe('claude-opus-5-5')
    expect(optionValues(modelSelect())).toEqual(['claude-opus-5-5'])
    expect(screen.queryByRole('status')).toBeNull()
    expect((screen.getByLabelText('API key') as HTMLInputElement).value).toBe('')
    await screen.findByText(KEY_SAVED)

    selectProvider('ollama')
    expect(modelSelect().value).toBe('')
  })

  test('"Probar conexión" correcta muestra ✓', async () => {
    await renderForm({ apiKeys: { anthropic: 'sk-ant' } })
    click('Probar conexión')
    const status = await screen.findByRole('status')
    expect(status.textContent).toContain('✓')
  })

  test('"Probar conexión" avisa con ⚠ si el modelo no está en la lista', async () => {
    await renderForm({
      apiKeys: { anthropic: 'sk-ant' },
      models: { anthropic: [{ id: 'claude-haiku-5', displayName: null }] },
    })
    click('Probar conexión')
    const status = await screen.findByRole('status')
    expect(status.textContent).toContain('⚠')
    expect(status.textContent).toContain('claude-opus-5-5')
  })

  test('testConnection con fallo ai.auth muestra "API key no válida"', async () => {
    const { client } = await renderForm({ apiKeys: { anthropic: 'sk-ant' } })
    client.failWith('testConnection', new AppError('ai.auth', '401 Unauthorized'))

    click('Probar conexión')

    const alert = await screen.findByRole('alert')
    expect(alert.textContent).toContain('API key no válida')
    expect(screen.queryByRole('status')).toBeNull()
  })

  test('setApiKey con fallo secretStoreUnavailable explica el llavero y no guarda ajustes', async () => {
    const { client, onDone, setSettings } = await renderForm()
    client.failWith('setApiKey', new AppError('secretStoreUnavailable', 'no hay Secret Service'))
    const saveSettings = vi.spyOn(client, 'saveSettings')

    typeKey('sk-ant-nueva')
    click('Guardar configuración de IA')

    const alert = await screen.findByRole('alert')
    expect(alert.textContent).toContain('gnome-keyring')
    expect(alert.textContent).toContain('KWallet')
    expect(saveSettings).not.toHaveBeenCalled()
    expect(setSettings).not.toHaveBeenCalled()
    expect(onDone).not.toHaveBeenCalled()
    expect(screen.getByRole('button', { name: 'Guardar configuración de IA' })).toHaveProperty(
      'disabled',
      false,
    )
  })

  test('si saveSettings falla al guardar no llama a onDone', async () => {
    const { client, onDone, setSettings } = await renderForm({ apiKeys: { anthropic: 'sk-ant' } })
    client.failWith('saveSettings', new AppError('db', 'disco lleno'))

    click('Guardar configuración de IA')

    const alert = await screen.findByRole('alert')
    expect(alert.textContent).toContain('Error en la base de datos local')
    expect(onDone).not.toHaveBeenCalled()
    expect(setSettings).not.toHaveBeenCalled()
  })

  test('rechaza una URL base vacía al cargar modelos o probar sin llamar al core', async () => {
    const { client } = await renderForm({
      settings: aiSettings({ provider: 'openai' }),
      apiKeys: { openai: 'sk-oa' },
    })
    const listModels = vi.spyOn(client, 'listModels')
    const testConnection = vi.spyOn(client, 'testConnection')
    fireEvent.change(screen.getByLabelText('URL base'), { target: { value: ' ' } })

    click('Cargar modelos')
    expect((await screen.findByRole('alert')).textContent).toContain(
      'La URL base no puede estar vacía.',
    )
    click('Probar conexión')
    await screen.findByRole('alert')

    expect(listModels).not.toHaveBeenCalled()
    expect(testConnection).not.toHaveBeenCalled()
  })

  test('los botones se deshabilitan mientras hay una petición', async () => {
    await renderForm({ apiKeys: { anthropic: 'sk-ant' } })

    click('Cargar modelos')

    const load = screen.getByRole('button', { name: 'Cargar modelos' })
    expect(load).toHaveProperty('disabled', true)
    expect(screen.getByRole('button', { name: 'Probar conexión' })).toHaveProperty('disabled', true)
    expect(screen.getByLabelText('Proveedor')).toHaveProperty('disabled', true)
    await waitFor(() => expect(load).toHaveProperty('disabled', false))
  })

  test('todos los controles se deshabilitan mientras hay una petición', async () => {
    await renderForm({ apiKeys: { anthropic: 'sk-ant' } })

    click('Cargar modelos')

    expect(screen.getByLabelText('API key')).toHaveProperty('disabled', true)
    expect(screen.getByLabelText('URL base')).toHaveProperty('disabled', true)
    expect(modelSelect().disabled).toBe(true)
    await waitFor(() => expect(modelSelect().disabled).toBe(false))
  })

  test('rechaza una URL base vacía sin guardar nada', async () => {
    const { client, onDone } = await renderForm({
      settings: aiSettings({ provider: 'openai' }),
      apiKeys: { openai: 'sk-oa' },
    })
    const saveSettings = vi.spyOn(client, 'saveSettings')
    fireEvent.change(screen.getByLabelText('URL base'), { target: { value: '   ' } })

    click('Guardar configuración de IA')

    const alert = await screen.findByRole('alert')
    expect(alert.textContent).toContain('La URL base no puede estar vacía.')
    expect(saveSettings).not.toHaveBeenCalled()
    expect(onDone).not.toHaveBeenCalled()
  })

  test('con key escrita y URL vacía no guarda la key ni los ajustes', async () => {
    const { client } = await renderForm()
    const setApiKey = vi.spyOn(client, 'setApiKey')
    const saveSettings = vi.spyOn(client, 'saveSettings')
    typeKey('sk-ant-nueva')
    fireEvent.change(screen.getByLabelText('URL base'), { target: { value: '' } })

    click('Guardar configuración de IA')

    const alert = await screen.findByRole('alert')
    expect(alert.textContent).toContain('La URL base no puede estar vacía.')
    expect(setApiKey).not.toHaveBeenCalled()
    expect(saveSettings).not.toHaveBeenCalled()
    expect((screen.getByLabelText('API key') as HTMLInputElement).value).toBe('sk-ant-nueva')
    expect(screen.getByText(KEY_MISSING)).toBeTruthy()
  })

  test.each(['localhost:11434', 'ftp://x.test', 'api.openai.com/v1'])(
    'rechaza la URL base %s sin http(s) al guardar, cargar o probar',
    async (url) => {
      const { client, onDone } = await renderForm({
        settings: aiSettings({ provider: 'openai' }),
        apiKeys: { openai: 'sk-oa' },
      })
      const saveSettings = vi.spyOn(client, 'saveSettings')
      const listModels = vi.spyOn(client, 'listModels')
      const testConnection = vi.spyOn(client, 'testConnection')
      fireEvent.change(screen.getByLabelText('URL base'), { target: { value: url } })

      for (const button of ['Guardar configuración de IA', 'Cargar modelos', 'Probar conexión']) {
        click(button)
        const alert = await screen.findByRole('alert')
        expect(alert.textContent).toContain('La URL base debe empezar por http:// o https://.')
      }
      expect(saveSettings).not.toHaveBeenCalled()
      expect(listModels).not.toHaveBeenCalled()
      expect(testConnection).not.toHaveBeenCalled()
      expect(onDone).not.toHaveBeenCalled()
    },
  )

  test('acepta URL base http y https (sin distinguir mayúsculas)', async () => {
    const { client, onDone } = await renderForm({
      settings: aiSettings({ provider: 'ollama' }),
    })
    fireEvent.change(screen.getByLabelText('URL base'), {
      target: { value: 'HTTP://192.168.1.10:11434' },
    })
    click('Guardar configuración de IA')
    await waitFor(() => expect(onDone).toHaveBeenCalledTimes(1))
    expect((await client.getSettings()).ai.ollamaBaseUrl).toBe('HTTP://192.168.1.10:11434')
  })

  describe('allowDeleteKey', () => {
    test('sin la prop no hay botón de borrar', async () => {
      await renderForm({ apiKeys: { anthropic: 'sk-ant' } })
      expect(screen.queryByRole('button', { name: 'Borrar API key' })).toBeNull()
    })

    test('borra la key guardada y actualiza el aviso', async () => {
      const { client } = await renderForm({ apiKeys: { anthropic: 'sk-ant' } }, true)
      const deleteApiKey = vi.spyOn(client, 'deleteApiKey')

      click('Borrar API key')

      await screen.findByText(KEY_MISSING)
      expect(deleteApiKey).toHaveBeenCalledWith('anthropic')
      expect(screen.queryByRole('button', { name: 'Borrar API key' })).toBeNull()
    })

    test('no aparece si no hay key guardada ni con Ollama', async () => {
      await renderForm({}, true)
      expect(screen.queryByRole('button', { name: 'Borrar API key' })).toBeNull()
      selectProvider('ollama')
      expect(screen.queryByRole('button', { name: 'Borrar API key' })).toBeNull()
    })

    test('un fallo al borrar se muestra y conserva el estado', async () => {
      const { client } = await renderForm({ apiKeys: { anthropic: 'sk-ant' } }, true)
      client.failWith('deleteApiKey', new AppError('secretStoreUnavailable', 'bloqueado'))

      click('Borrar API key')

      const alert = await screen.findByRole('alert')
      expect(alert.textContent).toContain('llavero')
      expect(screen.getByText(KEY_SAVED)).toBeTruthy()
    })
  })
})

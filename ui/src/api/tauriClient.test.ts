import { invoke } from '@tauri-apps/api/core'
import { beforeEach, describe, expect, test, vi } from 'vitest'
import { AppError } from './client'
import { makeProfileInput, makeSettings } from './fakeClient'
import { TauriClient } from './tauriClient'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

const invokeMock = vi.mocked(invoke)

describe('TauriClient', () => {
  beforeEach(() => {
    invokeMock.mockReset()
    invokeMock.mockResolvedValue(undefined)
  })

  test('cada método llama a su comando con los argumentos de Rust', async () => {
    const client = new TauriClient()
    const settings = makeSettings()
    const input = makeProfileInput()

    await client.getSettings()
    await client.saveSettings(settings)
    await client.getProfile()
    await client.saveProfile(input)
    await client.setApiKey('openai', 'sk')
    await client.hasApiKey('anthropic')
    await client.deleteApiKey('anthropic')
    await client.listModels(settings.ai)
    await client.testConnection(settings.ai, 'sk-form')

    expect(invokeMock.mock.calls).toEqual([
      ['get_settings', undefined],
      ['save_settings', { settings }],
      ['get_profile', undefined],
      ['save_profile', { input }],
      ['set_api_key', { provider: 'openai', key: 'sk' }],
      ['has_api_key', { provider: 'anthropic' }],
      ['delete_api_key', { provider: 'anthropic' }],
      ['list_models', { ai: settings.ai, apiKey: null }],
      ['test_connection', { ai: settings.ai, apiKey: 'sk-form' }],
    ])
  })

  test('devuelve el resultado del comando', async () => {
    invokeMock.mockResolvedValue(true)
    expect(await new TauriClient().hasApiKey('anthropic')).toBe(true)
  })

  test('convierte el {kind, message} rechazado en AppError', async () => {
    invokeMock.mockRejectedValue({ kind: 'ai.auth', message: 'clave rechazada' })
    const error = await new TauriClient().testConnection(makeSettings().ai).catch((e: unknown) => e)
    expect(error).toBeInstanceOf(AppError)
    expect(error).toMatchObject({ kind: 'ai.auth', message: 'clave rechazada' })
  })

  test('un rechazo sin forma conocida se convierte en AppError "unknown"', async () => {
    invokeMock.mockRejectedValue('comando no encontrado')
    const error = await new TauriClient().getSettings().catch((e: unknown) => e)
    expect(error).toBeInstanceOf(AppError)
    expect(error).toMatchObject({ kind: 'unknown', message: 'comando no encontrado' })
  })
})

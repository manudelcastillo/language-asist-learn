import { describe, expect, test } from 'vitest'
import { AppError } from './client'
import { FakeClient, makeProfileInput, makeSettings } from './fakeClient'
import type { ProviderKind } from './types'

async function rejection(promise: Promise<unknown>): Promise<AppError> {
  const error = await promise.then(
    () => {
      throw new Error('se esperaba un rechazo')
    },
    (e: unknown) => e,
  )
  expect(error).toBeInstanceOf(AppError)
  return error as AppError
}

describe('FakeClient', () => {
  test('saveProfile y getProfile hacen el roundtrip', async () => {
    const client = new FakeClient()
    expect(await client.getProfile()).toBeNull()

    const input = makeProfileInput({
      knownLanguages: [{ name: '  Rust ', level: 'advanced' }],
      yearsExperience: 7,
    })
    const saved = await client.saveProfile(input)
    const loaded = await client.getProfile()

    expect(loaded).toEqual(saved)
    expect(loaded?.knownLanguages).toEqual([{ name: 'Rust', level: 'advanced' }])
    expect(loaded?.yearsExperience).toBe(7)
    expect(loaded?.id).toMatch(/^[0-9a-f-]{36}$/)
  })

  test('saveProfile conserva el id del perfil existente', async () => {
    const client = new FakeClient()
    const first = await client.saveProfile(makeProfileInput())
    const second = await client.saveProfile(makeProfileInput({ notes: 'otra' }))
    expect(second.id).toBe(first.id)
  })

  test('saveProfile valida como el core', async () => {
    const client = new FakeClient()
    const empty = await rejection(client.saveProfile(makeProfileInput({ knownLanguages: [] })))
    expect(empty.kind).toBe('invalidInput')
    const blank = await rejection(
      client.saveProfile(makeProfileInput({ knownLanguages: [{ name: '  ', level: 'beginner' }] })),
    )
    expect(blank.kind).toBe('invalidInput')
    expect(await client.getProfile()).toBeNull()
  })

  test('saveSettings y getSettings hacen el roundtrip sin compartir referencias', async () => {
    const client = new FakeClient()
    const settings = await client.getSettings()
    settings.uiLanguage = 'en'
    expect((await client.getSettings()).uiLanguage).toBe('es')

    await client.saveSettings(settings)
    settings.ai.model = 'mutado'
    const loaded = await client.getSettings()
    expect(loaded.uiLanguage).toBe('en')
    expect(loaded.ai.model).toBeNull()
  })

  test('failWith hace que el método rechace con ese error', async () => {
    const client = new FakeClient()
    client.failWith('getSettings', new AppError('db', 'disco roto'))
    const error = await rejection(client.getSettings())
    expect(error.kind).toBe('db')
    expect(error.message).toBe('disco roto')

    client.clearFailure('getSettings')
    await expect(client.getSettings()).resolves.toBeDefined()
  })

  test('API keys: guardar, consultar y borrar; Ollama no usa key', async () => {
    const client = new FakeClient()
    expect(await client.hasApiKey('anthropic')).toBe(false)
    await client.setApiKey('anthropic', ' sk-test ')
    expect(await client.hasApiKey('anthropic')).toBe(true)
    await client.deleteApiKey('anthropic')
    expect(await client.hasApiKey('anthropic')).toBe(false)

    expect((await rejection(client.setApiKey('openai', '   '))).kind).toBe('invalidInput')
    expect((await rejection(client.setApiKey('ollama', 'x'))).kind).toBe('invalidInput')
    expect(await client.hasApiKey('ollama')).toBe(false)
  })

  test('listModels exige key salvo en Ollama y usa los modelos configurados', async () => {
    const client = new FakeClient({ models: { ollama: [{ id: 'llama3', displayName: null }] } })
    const ai = (provider: ProviderKind) => ({ ...makeSettings().ai, provider })
    expect((await rejection(client.listModels(ai('anthropic')))).kind).toBe('missingApiKey')
    expect((await rejection(client.listModels(ai('anthropic'), '  '))).kind).toBe('missingApiKey')
    expect(await client.listModels(ai('ollama'))).toEqual([{ id: 'llama3', displayName: null }])

    // Una key pasada se usa sin guardarla.
    expect((await client.listModels(ai('anthropic'), 'sk')).map((m) => m.id)).toEqual([
      'claude-opus-5-5',
    ])
    expect(await client.hasApiKey('anthropic')).toBe(false)

    await client.setApiKey('anthropic', 'sk')
    expect((await client.listModels(ai('anthropic'))).map((m) => m.id)).toEqual(['claude-opus-5-5'])
  })

  test('testConnection comprueba el modelo efectivo de los ajustes recibidos', async () => {
    const client = new FakeClient({ apiKeys: { anthropic: 'sk' } })
    const ai = makeSettings().ai
    expect(await client.testConnection(ai)).toEqual({ modelFound: true, modelsCount: 1 })
    expect(await client.testConnection({ ...ai, model: 'otro' })).toEqual({
      modelFound: false,
      modelsCount: 1,
    })
    // No usa ni modifica los ajustes guardados.
    expect(await client.getSettings()).toEqual(makeSettings())
  })
})

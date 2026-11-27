import { describe, expect, test } from 'vitest'
import { ERROR_KINDS } from '../api/types'
import en from './en.json'
import es from './es.json'
import i18n from '.'

function keyPaths(value: unknown, prefix = ''): string[] {
  if (typeof value !== 'object' || value === null) return [prefix]
  return Object.entries(value).flatMap(([key, child]) =>
    keyPaths(child, prefix ? `${prefix}.${key}` : key),
  )
}

describe('i18n', () => {
  test('es y en tienen exactamente las mismas claves', () => {
    expect(keyPaths(en).sort()).toEqual(keyPaths(es).sort())
  })

  test.each(['es', 'en'])('hay texto para cada kind de error en %s', (lng) => {
    const t = i18n.getFixedT(lng)
    for (const kind of [...ERROR_KINDS, 'generic']) {
      const key = `errors.${kind}`
      expect(i18n.exists(key, { lng }), key).toBe(true)
      expect(typeof t(key), key).toBe('string')
    }
  })

  test('ERROR_KINDS incluye los kinds del hito 2', () => {
    expect(ERROR_KINDS).toEqual(
      expect.arrayContaining(['cancelled', 'internal', 'ai.toolsUnsupported']),
    )
  })

  test('ERROR_KINDS incluye los kinds del hito 3', () => {
    expect(ERROR_KINDS).toEqual(
      expect.arrayContaining(['dockerUnavailable', 'docker', 'exerciseUnverifiable', 'ai.truncated']),
    )
  })

  test('dockerUnavailable remite a Ajustes y ai.truncated explica el corte', () => {
    expect(i18n.getFixedT('es')('errors.dockerUnavailable')).toContain('Ajustes')
    expect(i18n.getFixedT('en')('errors.dockerUnavailable')).toContain('Settings')
    expect(i18n.getFixedT('es')('errors.ai.truncated')).toContain('larga')
    expect(i18n.getFixedT('en')('errors.ai.truncated')).toContain('long')
  })

  test('las claves con punto como ai.auth resuelven', () => {
    expect(i18n.getFixedT('es')('errors.ai.auth')).toBe('API key no válida')
    expect(i18n.getFixedT('en')('errors.ai.auth')).toBe('Invalid API key')
  })

  test('el error del llavero explica gnome-keyring o KWallet', () => {
    for (const lng of ['es', 'en']) {
      const text = i18n.getFixedT(lng)('errors.secretStoreUnavailable')
      expect(text).toContain('gnome-keyring')
      expect(text).toContain('KWallet')
    }
  })

  test('ai.toolsUnsupported explica que el modelo no admite herramientas y qué hacer', () => {
    const es = i18n.getFixedT('es')('errors.ai.toolsUnsupported')
    expect(es).toContain('herramientas')
    expect(es).toContain('Ajustes')
    expect(es).toContain('palabras clave')
    const en = i18n.getFixedT('en')('errors.ai.toolsUnsupported')
    expect(en).toContain('tools')
    expect(en).toContain('Settings')
    expect(en).toContain('keywords')
  })

  test('cambiar de idioma actualiza el lang del documento', async () => {
    await i18n.changeLanguage('en')
    expect(document.documentElement.lang).toBe('en')
    await i18n.changeLanguage('es')
    expect(document.documentElement.lang).toBe('es')
  })
})

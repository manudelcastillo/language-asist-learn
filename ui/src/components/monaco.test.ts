import { afterEach, describe, expect, test, vi } from 'vitest'
import { defineThemes, languageForPath, themeFor, type Monaco } from './monaco'

describe('languageForPath', () => {
  test.each([
    ['src/app.ts', 'typescript'],
    ['App.tsx', 'typescript'],
    ['index.js', 'javascript'],
    ['App.jsx', 'javascript'],
    ['package.json', 'json'],
    ['main.py', 'python'],
    ['src/main.rs', 'rust'],
    ['main.go', 'go'],
    ['Main.java', 'java'],
    ['app.rb', 'ruby'],
    ['index.php', 'php'],
    ['main.c', 'c'],
    ['util.h', 'c'],
    ['main.cpp', 'cpp'],
    ['Program.cs', 'csharp'],
    ['styles.css', 'css'],
    ['index.html', 'html'],
    ['README.md', 'markdown'],
    ['run.sh', 'shell'],
    ['ci.yml', 'yaml'],
    ['compose.yaml', 'yaml'],
    ['Cargo.toml', 'ini'],
    ['schema.sql', 'sql'],
    ['lib/app.ex', 'elixir'],
    ['main.swift', 'swift'],
    ['Main.kt', 'kotlin'],
    ['Dockerfile', 'dockerfile'],
    ['docker/Dockerfile', 'dockerfile'],
    ['MAIN.PY', 'python'],
    ['notas.txt', 'plaintext'],
    ['Makefile', 'plaintext'],
    ['.gitignore', 'plaintext'],
  ])('%s → %s', (path, language) => {
    expect(languageForPath(path)).toBe(language)
  })
})

describe('temas de Monaco', () => {
  afterEach(() => {
    document.documentElement.removeAttribute('style')
  })

  function fakeApi() {
    const defineTheme = vi.fn()
    return { api: { editor: { defineTheme } } as unknown as Monaco, defineTheme }
  }

  test('themeFor elige el tema según el esquema del sistema', () => {
    expect(themeFor(true)).toBe('lal-dark')
    expect(themeFor(false)).toBe('lal-light')
  })

  test('defineThemes registra ambos temas', () => {
    const { api, defineTheme } = fakeApi()
    defineThemes(api)
    expect(defineTheme.mock.calls.map(([name]) => name)).toEqual(['lal-dark', 'lal-light'])
  })

  test('el fondo del editor es el fondo de código de la app y la sintaxis sus colores', () => {
    const root = document.documentElement
    root.style.setProperty('--color-code-bg', '#03003a')
    root.style.setProperty('--color-text', '#ffffff')
    root.style.setProperty('--color-syntax-keyword', '#ff7b72')
    const { api, defineTheme } = fakeApi()
    defineThemes(api)
    const dark = defineTheme.mock.calls.find(([name]) => name === 'lal-dark')?.[1]
    expect(dark.colors['editor.background']).toBe('#03003a')
    expect(dark.colors['editor.foreground']).toBe('#ffffff')
    expect(dark.rules).toContainEqual(expect.objectContaining({ token: 'keyword', foreground: 'ff7b72' }))
  })

  test('una variable ausente o inválida usa un color de reserva válido', () => {
    const root = document.documentElement
    root.style.setProperty('--color-code-bg', 'rgb(1, 2, 3)')
    const { api, defineTheme } = fakeApi()
    defineThemes(api)
    for (const [, theme] of defineTheme.mock.calls) {
      const values = [...Object.values(theme.colors), ...theme.rules.map((r: { foreground: string }) => `#${r.foreground}`)]
      for (const value of values) expect(value).toMatch(/^#[0-9a-f]{6}([0-9a-f]{2})?$/i)
    }
  })

  test('un color corto (#fff, como lo deja el minificador) se pasa a Monaco con seis dígitos', () => {
    const root = document.documentElement
    for (const name of ['--color-text', '--color-code-bg', '--color-syntax-keyword', '--color-accent']) {
      root.style.setProperty(name, '#fa0')
    }
    const { api, defineTheme } = fakeApi()
    defineThemes(api)
    for (const [, theme] of defineTheme.mock.calls) {
      expect(theme.colors['editor.background']).toBe('#ffaa00')
      expect(theme.colors['editor.foreground']).toBe('#ffaa00')
      const values = [...Object.values(theme.colors), ...theme.rules.map((r: { foreground: string }) => `#${r.foreground}`)]
      for (const value of values) expect(value).toMatch(/^#[0-9a-f]{6}([0-9a-f]{2})?$/i)
    }
  })
})

import { act, render, screen } from '@testing-library/react'
import { describe, expect, test } from 'vitest'
import { AppError } from '../api/client'
import i18n from '../i18n'
import ErrorMessage from './ErrorMessage'

describe('ErrorMessage', () => {
  test('traduce ai.auth en español', () => {
    render(<ErrorMessage error={new AppError('ai.auth', 'detalle')} />)
    expect(screen.getByRole('alert').textContent).toContain('API key no válida')
  })

  test('traduce ai.auth en inglés', async () => {
    await act(() => i18n.changeLanguage('en'))
    render(<ErrorMessage error={new AppError('ai.auth', 'detalle')} />)
    expect(screen.getByRole('alert').textContent).toContain('Invalid API key')
  })

  test('muestra el message como detalle', () => {
    render(<ErrorMessage error={new AppError('db', 'disco lleno')} />)
    const alert = screen.getByRole('alert')
    expect(alert.textContent).toContain('Error en la base de datos local')
    expect(alert.textContent).toContain('disco lleno')
  })

  test('un kind desconocido muestra el texto genérico más el detalle', () => {
    render(<ErrorMessage error={new AppError('raro', 'algo concreto')} />)
    const alert = screen.getByRole('alert')
    expect(alert.textContent).toContain('Algo ha fallado')
    expect(alert.textContent).toContain('algo concreto')
  })

  test('un error que no es AppError muestra el texto genérico y su mensaje', () => {
    render(<ErrorMessage error={new TypeError('se rompió')} />)
    const alert = screen.getByRole('alert')
    expect(alert.textContent).toContain('Algo ha fallado')
    expect(alert.textContent).toContain('se rompió')
  })

  test.each([
    'ai.network',
    'ai.http',
    'ai.invalidResponse',
    'db',
    'io',
    'invalidInput',
    'internal',
    'otro.desconocido',
  ])('%s muestra el detalle del core', (kind) => {
    render(<ErrorMessage error={new AppError(kind, 'DETALLE-CORE')} />)
    expect(screen.getByRole('alert').textContent).toContain('DETALLE-CORE')
  })

  test.each([
    'ai.auth',
    'missingApiKey',
    'secretStoreUnavailable',
    'ai.refusal',
    'ai.timeout',
    'ai.rateLimited',
    'notFound',
    'cancelled',
    'ai.toolsUnsupported',
  ])('%s oculta el detalle (el título basta)', (kind) => {
    render(<ErrorMessage error={new AppError(kind, 'DETALLE-CORE')} />)
    const alert = screen.getByRole('alert')
    expect(alert.textContent).not.toContain('DETALLE-CORE')
    expect(alert.querySelector('.error-message__detail')).toBeNull()
  })
})

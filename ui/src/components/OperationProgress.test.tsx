import { act, fireEvent, render, screen } from '@testing-library/react'
import { describe, expect, test, vi } from 'vitest'
import { makeOperation } from '../api/fakeClient'
import type { ExploreProgress } from '../api/types'
import i18n from '../i18n'
import OperationProgress from './OperationProgress'

function progress(overrides: Partial<ExploreProgress> = {}): ExploreProgress {
  return {
    steps: 9,
    maxSteps: 30,
    bytesRead: 84 * 1024,
    maxBytes: 200 * 1024,
    activity: 'read_file src/main.rs',
    ...overrides,
  }
}

describe('OperationProgress', () => {
  test('muestra la actividad, los pasos y los KB leídos de una exploración', () => {
    render(
      <OperationProgress
        operation={makeOperation({ kind: 'explore', progress: progress() })}
        onCancel={() => {}}
      />,
    )
    expect(screen.getByText('read_file src/main.rs').tagName).toBe('CODE')
    expect(screen.getByText('9/30 pasos · 84 KB leídos')).toBeTruthy()
    expect(screen.getByRole('progressbar')).toBeTruthy()
  })

  test('por debajo de 10 KB muestra un decimal, con el formato del idioma', async () => {
    const op = makeOperation({ kind: 'explore', progress: progress({ bytesRead: 2560 }) })
    const { rerender } = render(<OperationProgress operation={op} onCancel={() => {}} />)
    expect(screen.getByText(/2,5 KB leídos/)).toBeTruthy()

    await act(() => i18n.changeLanguage('en'))
    rerender(<OperationProgress operation={op} onCancel={() => {}} />)
    expect(screen.getByText('9/30 steps · 2.5 KB read')).toBeTruthy()
  })

  test('sin progreso aún (o en una sección) solo muestra el indicador y Cancelar', () => {
    render(
      <OperationProgress operation={makeOperation({ kind: 'section' })} onCancel={() => {}} />,
    )
    expect(screen.getByRole('progressbar')).toBeTruthy()
    expect(screen.queryByText(/pasos/)).toBeNull()
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeTruthy()
  })

  test('Cancelar llama a onCancel una vez y se desactiva', () => {
    const onCancel = vi.fn()
    render(<OperationProgress operation={makeOperation()} onCancel={onCancel} />)
    const button = screen.getByRole('button', { name: 'Cancelar' })
    fireEvent.click(button)
    fireEvent.click(button)
    expect(onCancel).toHaveBeenCalledTimes(1)
    expect((button as HTMLButtonElement).disabled).toBe(true)
  })

  test('con failed y ai.toolsUnsupported muestra su texto traducido', () => {
    render(
      <OperationProgress
        operation={makeOperation({
          kind: 'explore',
          status: 'failed',
          error: { kind: 'ai.toolsUnsupported', message: 'el modelo no admite herramientas' },
        })}
        onCancel={() => {}}
      />,
    )
    const alert = screen.getByRole('alert')
    expect(alert.textContent).toContain(i18n.t('errors.ai.toolsUnsupported'))
    expect(screen.queryByRole('button', { name: 'Cancelar' })).toBeNull()
    expect(screen.queryByRole('progressbar')).toBeNull()
  })

  test('cancelada lo dice, y terminada no muestra nada', () => {
    const { container, rerender } = render(
      <OperationProgress operation={makeOperation({ status: 'cancelled' })} onCancel={() => {}} />,
    )
    expect(screen.getByText('Cancelada')).toBeTruthy()
    rerender(
      <OperationProgress operation={makeOperation({ status: 'done' })} onCancel={() => {}} />,
    )
    expect(container.textContent).toBe('')
  })
})

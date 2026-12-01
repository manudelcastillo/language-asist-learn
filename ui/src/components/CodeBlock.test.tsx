import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, test, vi } from 'vitest'
import { COPIED_FEEDBACK_MS } from './CodeBlock'
import Markdown from './Markdown'

const SOURCE = '```js\nlet a = 1\nlet b = 2\n```'

function mockClipboard(writeText = vi.fn<(text: string) => Promise<void>>().mockResolvedValue(undefined)) {
  Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
  return writeText
}

describe('CodeBlock', () => {
  afterEach(() => {
    Reflect.deleteProperty(navigator, 'clipboard')
    vi.useRealTimers()
  })

  test('copia el contenido del bloque, sin el resaltado, y lo marca como copiado un momento', async () => {
    vi.useFakeTimers()
    const writeText = mockClipboard()
    render(<Markdown source={SOURCE} />)
    const button = screen.getByRole('button', { name: 'Copiar código' })

    fireEvent.click(button)
    await act(async () => {})

    expect(writeText).toHaveBeenCalledExactlyOnceWith('let a = 1\nlet b = 2\n')
    expect(screen.getByRole('button', { name: 'Copiado' }).className).toContain('markdown__copy--copied')
    expect(screen.getByRole('status').textContent).toBe('Copiado')

    act(() => {
      vi.advanceTimersByTime(COPIED_FEEDBACK_MS)
    })
    expect(screen.getByRole('button', { name: 'Copiar código' }).className).not.toContain('--copied')
  })

  test('si el portapapeles falla o no existe, no se marca como copiado', async () => {
    render(<Markdown source={SOURCE} />)
    fireEvent.click(screen.getByRole('button', { name: 'Copiar código' }))
    await act(async () => {})
    expect(screen.queryByRole('button', { name: 'Copiado' })).toBeNull()

    mockClipboard(vi.fn().mockRejectedValue(new Error('sin permiso')))
    fireEvent.click(screen.getByRole('button', { name: 'Copiar código' }))
    await act(async () => {})
    expect(screen.queryByRole('button', { name: 'Copiado' })).toBeNull()
  })

  test('el código en línea no lleva botón de copiar', () => {
    render(<Markdown source={'Texto `en línea`.'} />)
    expect(screen.queryByRole('button')).toBeNull()
  })
})

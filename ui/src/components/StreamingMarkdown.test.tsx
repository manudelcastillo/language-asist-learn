import { act, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest'
import StreamingMarkdown from './StreamingMarkdown'

const renders = vi.hoisted(() => ({ count: 0 }))

vi.mock('./Markdown', () => ({
  default: ({ source }: { source: string }) => {
    renders.count += 1
    return <div data-testid="markdown">{source}</div>
  },
}))

describe('StreamingMarkdown', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    renders.count = 0
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  test('muchos fragmentos seguidos dan pocos renders y al final se ve el texto entero', () => {
    let text = ''
    const { rerender } = render(<StreamingMarkdown source={text} />)
    for (let i = 0; i < 200; i++) {
      text += `palabra${i} `
      rerender(<StreamingMarkdown source={text} />)
      // Los fragmentos llegan cada ~2 ms.
      act(() => {
        vi.advanceTimersByTime(2)
      })
    }
    // 200 fragmentos en ~400 ms: como mucho uno cada 80 ms, más el primero.
    expect(renders.count).toBeLessThanOrEqual(8)
    act(() => {
      vi.advanceTimersByTime(100)
    })
    expect(screen.getByTestId('markdown').textContent).toBe(text)
  })

  test('el último fragmento se muestra aunque no llegue ninguno más', () => {
    const { rerender } = render(<StreamingMarkdown source="uno" />)
    rerender(<StreamingMarkdown source="uno dos" />)
    rerender(<StreamingMarkdown source="uno dos tres" />)
    expect(screen.getByTestId('markdown').textContent).not.toBe('uno dos tres')
    act(() => {
      vi.advanceTimersByTime(80)
    })
    expect(screen.getByTestId('markdown').textContent).toBe('uno dos tres')
  })
})

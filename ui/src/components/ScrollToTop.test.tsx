import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, test, vi } from 'vitest'
import ScrollToTop from './ScrollToTop'

function scrollTo(y: number) {
  Object.defineProperty(window, 'scrollY', { value: y, configurable: true })
  act(() => {
    window.dispatchEvent(new Event('scroll'))
  })
}

afterEach(() => {
  Object.defineProperty(window, 'scrollY', { value: 0, configurable: true })
})

describe('ScrollToTop', () => {
  test('no aparece arriba del todo ni con poco desplazamiento', () => {
    render(<ScrollToTop />)
    expect(screen.queryByRole('button', { name: 'Volver arriba' })).toBeNull()
    scrollTo(300)
    expect(screen.queryByRole('button', { name: 'Volver arriba' })).toBeNull()
  })

  test('aparece al bajar bastante, vuelve arriba al pulsarlo y se oculta de nuevo', () => {
    const scroll = vi.fn()
    vi.stubGlobal('scrollTo', scroll)
    render(<ScrollToTop />)

    scrollTo(900)
    fireEvent.click(screen.getByRole('button', { name: 'Volver arriba' }))
    expect(scroll).toHaveBeenCalledWith({ top: 0, behavior: 'smooth' })

    scrollTo(0)
    expect(screen.queryByRole('button', { name: 'Volver arriba' })).toBeNull()
    vi.unstubAllGlobals()
  })
})

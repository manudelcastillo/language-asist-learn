import { act, fireEvent, render, screen } from '@testing-library/react'
import { describe, expect, test, vi } from 'vitest'
import ScrollToTop from './ScrollToTop'

function renderWithZone() {
  render(
    <>
      <div data-scroll-root data-testid="zone" />
      <div data-testid="other" />
      <ScrollToTop />
    </>,
  )
  return screen.getByTestId('zone')
}

/** Desplaza `el` hasta `y` y avisa como lo haría el navegador. */
function scroll(el: HTMLElement, y: number) {
  Object.defineProperty(el, 'scrollTop', { value: y, configurable: true, writable: true })
  act(() => {
    el.dispatchEvent(new Event('scroll'))
  })
}

const backToTop = () => screen.queryByRole('button', { name: 'Volver arriba' })

describe('ScrollToTop', () => {
  test('no aparece arriba del todo ni con poco desplazamiento', () => {
    const zone = renderWithZone()
    expect(backToTop()).toBeNull()
    scroll(zone, 300)
    expect(backToTop()).toBeNull()
  })

  test('aparece al bajar bastante una zona desplazable, la devuelve arriba y se oculta', () => {
    const zone = renderWithZone()
    const scrollTo = vi.fn()
    zone.scrollTo = scrollTo

    scroll(zone, 900)
    fireEvent.click(backToTop()!)
    expect(scrollTo).toHaveBeenCalledWith({ top: 0, behavior: 'smooth' })

    scroll(zone, 0)
    expect(backToTop()).toBeNull()
  })

  test('ignora el desplazamiento de elementos que no son zonas de la app', () => {
    renderWithZone()
    scroll(screen.getByTestId('other'), 900)
    expect(backToTop()).toBeNull()
  })
})

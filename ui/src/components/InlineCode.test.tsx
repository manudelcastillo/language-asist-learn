import { render } from '@testing-library/react'
import { describe, expect, test } from 'vitest'
import InlineCode from './InlineCode'

describe('InlineCode', () => {
  test('pinta como código lo que va entre comillas invertidas', () => {
    const { container } = render(<InlineCode text="Lit solo en `src/components/bob-*` (no en vistas)" />)
    expect(container.querySelector('code')?.textContent).toBe('src/components/bob-*')
    expect(container.textContent).toBe('Lit solo en src/components/bob-* (no en vistas)')
  })

  test('una comilla sin cerrar se queda como texto', () => {
    const { container } = render(<InlineCode text="uso de ` suelto" />)
    expect(container.querySelector('code')).toBeNull()
    expect(container.textContent).toBe('uso de ` suelto')
  })
})

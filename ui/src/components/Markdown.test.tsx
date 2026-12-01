import { render, screen } from '@testing-library/react'
import { describe, expect, test } from 'vitest'
import Markdown from './Markdown'

describe('Markdown', () => {
  test('renderiza un bloque de código con su clase de lenguaje y resaltado', () => {
    const { container } = render(<Markdown source={'```rust\nfn main() {}\n```'} />)
    const code = container.querySelector('pre > code')
    expect(code?.className).toContain('language-rust')
    expect(code?.className).toContain('hljs')
    expect(code?.querySelector('.hljs-keyword')?.textContent).toBe('fn')
  })

  test('envuelve cada bloque de código en un contenedor (donde va su botón de copiar)', () => {
    const { container } = render(<Markdown source={'```js\nlet a = 1\n```\n\nTexto `en línea`.'} />)
    const pre = container.querySelector('pre')
    expect(pre?.parentElement?.classList.contains('markdown__code')).toBe(true)
    // El código en línea no lleva contenedor.
    expect(container.querySelectorAll('.markdown__code')).toHaveLength(1)
  })

  test('renderiza una tabla GFM', () => {
    render(<Markdown source={'| A | B |\n|---|---|\n| 1 | 2 |'} />)
    expect(screen.getByRole('table')).toBeTruthy()
    expect(screen.getByRole('columnheader', { name: 'A' })).toBeTruthy()
    expect(screen.getByRole('cell', { name: '2' })).toBeTruthy()
  })

  test('no convierte HTML crudo en elementos', () => {
    const { container } = render(
      <Markdown source={'Hola <script>alert(1)</script>\n\n<img src="x" onerror="alert(1)">'} />,
    )
    expect(container.querySelector('script')).toBeNull()
    expect(container.querySelector('img')).toBeNull()
  })

  test('un enlace no es navegable: muestra el texto y la URL', () => {
    const { container } = render(<Markdown source="Mira [la guía](https://example.com/guia)." />)
    expect(container.querySelector('a')).toBeNull()
    expect(container.textContent).toBe('Mira la guía (https://example.com/guia).')
  })

  test('un enlace automático muestra la URL una sola vez', () => {
    const { container } = render(<Markdown source="Ver https://example.com" />)
    expect(container.querySelector('a')).toBeNull()
    expect(container.textContent).toBe('Ver https://example.com')
  })

  test('las imágenes no se cargan: se muestra su texto alternativo', () => {
    const { container } = render(<Markdown source="![Diagrama](https://example.com/d.png)" />)
    expect(container.querySelector('img')).toBeNull()
    expect(container.textContent).toBe('Diagrama')
  })

  test('sin headingOffset los títulos conservan su nivel', () => {
    render(<Markdown source={'# Uno\n\n## Dos'} />)
    expect(screen.getByRole('heading', { level: 1, name: 'Uno' })).toBeTruthy()
    expect(screen.getByRole('heading', { level: 2, name: 'Dos' })).toBeTruthy()
  })

  test('headingOffset baja los títulos de nivel, como mucho hasta h6', () => {
    render(<Markdown source={'# Uno\n\n## Dos\n\n##### Cinco\n\n###### Seis'} headingOffset={2} />)
    expect(screen.getByRole('heading', { level: 3, name: 'Uno' })).toBeTruthy()
    expect(screen.getByRole('heading', { level: 4, name: 'Dos' })).toBeTruthy()
    expect(screen.getByRole('heading', { level: 6, name: 'Cinco' })).toBeTruthy()
    expect(screen.getByRole('heading', { level: 6, name: 'Seis' })).toBeTruthy()
    expect(screen.queryByRole('heading', { level: 1 })).toBeNull()
  })
})

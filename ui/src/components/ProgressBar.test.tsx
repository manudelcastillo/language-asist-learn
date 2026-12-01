import { render, screen } from '@testing-library/react'
import { describe, expect, test } from 'vitest'
import ProgressBar from './ProgressBar'

describe('ProgressBar', () => {
  test('expone el progreso y rellena la proporción hecha', () => {
    const { container } = render(<ProgressBar done={1} total={4} label="Progreso de Rust" />)
    const bar = screen.getByRole('progressbar', { name: 'Progreso de Rust' })
    expect(bar.getAttribute('aria-valuemin')).toBe('0')
    expect(bar.getAttribute('aria-valuemax')).toBe('4')
    expect(bar.getAttribute('aria-valuenow')).toBe('1')
    expect((container.querySelector('.progress__fill') as HTMLElement).style.width).toBe('25%')
  })

  test('sin secciones queda vacía', () => {
    const { container } = render(<ProgressBar done={0} total={0} label="x" />)
    expect((container.querySelector('.progress__fill') as HTMLElement).style.width).toBe('0%')
  })
})

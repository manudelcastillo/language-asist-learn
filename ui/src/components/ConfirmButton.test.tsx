import { render, screen, within } from '@testing-library/react'
import { describe, expect, test, vi } from 'vitest'
import { userShim as user } from '../test/userShim'
import ConfirmButton from './ConfirmButton'

function renderButton() {
  const onConfirm = vi.fn()
  render(<ConfirmButton label="Borrar plan" message="No se puede deshacer." onConfirm={onConfirm} />)
  return { onConfirm }
}

describe('ConfirmButton', () => {
  test('pide confirmación antes de actuar y lleva el foco a Confirmar', () => {
    const { onConfirm } = renderButton()
    user.click(screen.getByRole('button', { name: 'Borrar plan' }))
    expect(onConfirm).not.toHaveBeenCalled()
    const group = screen.getByRole('group', { name: 'Borrar plan' })
    expect(within(group).getByText('No se puede deshacer.')).toBeTruthy()
    const confirm = within(group).getByRole('button', { name: 'Confirmar' })
    expect(document.activeElement).toBe(confirm)
    user.click(confirm)
    expect(onConfirm).toHaveBeenCalledTimes(1)
    expect(screen.queryByRole('group')).toBeNull()
  })

  test('Cancelar vuelve al botón sin actuar', () => {
    const { onConfirm } = renderButton()
    user.click(screen.getByRole('button', { name: 'Borrar plan' }))
    user.click(screen.getByRole('button', { name: 'Cancelar' }))
    expect(onConfirm).not.toHaveBeenCalled()
    expect(screen.queryByRole('group')).toBeNull()
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Borrar plan' }))
  })
})

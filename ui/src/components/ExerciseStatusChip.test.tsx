import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import '../i18n'
import { DifficultyChip } from './ExerciseStatusChip'

describe('DifficultyChip', () => {
  it.each(['easy', 'medium', 'hard'] as const)('lleva la clase de color de la dificultad %s', (difficulty) => {
    const { container } = render(<DifficultyChip difficulty={difficulty} />)
    const chip = container.querySelector('.chip')
    expect(chip).not.toBeNull()
    expect(chip!.classList.contains(`chip--${difficulty}`)).toBe(true)
    expect(screen.getByText(chip!.textContent!)).toBe(chip)
  })
})

import { describe, expect, test } from 'vitest'
import type { Exercise } from '../../api/types'
import { recommendedExercise } from './recommended'

function exercise(position: number, status: Exercise['status']): Exercise {
  return {
    id: `e${position}`,
    learningId: 'l',
    sectionId: 's',
    position,
    title: `Ejercicio ${position}`,
    goal: '',
    difficulty: 'easy',
    status,
    kind: null,
    note: null,
    statement: null,
    canRun: false,
    workspacePath: null,
    envReady: false,
    solutionRevealed: false,
    updatedAt: '2026-12-01T10:00:00Z',
  }
}

describe('recommendedExercise', () => {
  test('sin ejercicios no hay recomendado', () => {
    expect(recommendedExercise([])).toBeUndefined()
  })

  test('con todos superados no hay recomendado', () => {
    expect(recommendedExercise([exercise(1, 'passed'), exercise(2, 'passed')])).toBeUndefined()
  })

  test('es el de menor posición que no está superado', () => {
    const list = [exercise(1, 'passed'), exercise(2, 'ready'), exercise(3, 'outlined')]
    expect(recommendedExercise(list)?.id).toBe('e2')
  })

  test('no depende del orden de entrada', () => {
    const list = [exercise(3, 'outlined'), exercise(1, 'passed'), exercise(2, 'failed')]
    expect(recommendedExercise(list)?.id).toBe('e2')
  })
})

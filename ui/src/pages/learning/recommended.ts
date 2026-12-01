import type { Exercise } from '../../api/types'

/** El ejercicio por el que seguir: el de menor posición aún sin superar; `undefined` si no queda ninguno. */
export function recommendedExercise(exercises: Exercise[]): Exercise | undefined {
  return exercises
    .filter((exercise) => exercise.status !== 'passed')
    .reduce<Exercise | undefined>(
      (best, exercise) => (best === undefined || exercise.position < best.position ? exercise : best),
      undefined,
    )
}

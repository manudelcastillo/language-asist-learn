import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'
import { useApi } from '../api/ApiContext'
import type { ExerciseDetail } from '../api/types'
import type { ExerciseAction } from '../pages/useExerciseAction'
import ConfirmButton from './ConfirmButton'
import ErrorMessage from './ErrorMessage'
import RowMenu from './RowMenu'
import { notifyReviewChanged } from './reviewEvents'
import { useDockerReady } from './dockerStatus'
import StableLabel from './StableLabel'

interface Props {
  exercise: ExerciseDetail
  /** Guarda lo pendiente; devuelve lo que no se ha podido guardar. */
  save(): Promise<string[]>
  /** Hay una operación del ejercicio en curso (cualquiera). */
  operationRunning: boolean
  /** Preparar, ejecutar o comprobar en curso o arrancando: no se puede restablecer. */
  practiceRunning: boolean
  /** Se están restableciendo los archivos: el menú entero queda deshabilitado. */
  resetting: boolean
  rebuild: ExerciseAction
  /** Tras "Ver solución": vuelve a leer el árbol y el ejercicio. */
  onSolutionRevealed(): void
  /** "Restablecer archivos": restablece, avisa y vuelve a cargar los archivos. */
  resetFiles(): Promise<void>
  /** El ejercicio ya no existe: hay que salir de la página. */
  onDeleted(): void
}

/**
 * Menú "Más" de la cabecera: ver la solución, restablecer los archivos,
 * reconstruir el entorno, abrir la carpeta y borrar el ejercicio. Lo que
 * cambia o borra pide confirmación; antes de restablecer o borrar se guarda
 * lo pendiente (y si algo no se puede guardar, no se hace).
 */
export default function ExerciseMenu(props: Props) {
  const { exercise, save, operationRunning, practiceRunning, rebuild } = props
  const { t } = useTranslation()
  const api = useApi()
  const docker = useDockerReady()
  const [error, setError] = useState<unknown>(null)
  const [unsaved, setUnsaved] = useState<string[]>([])
  const [working, setWorking] = useState(false)

  /** Ejecuta una acción del menú: una a la vez, con su error en línea. */
  async function perform(action: () => Promise<void>, { saveFirst = false } = {}) {
    if (working) return
    setWorking(true)
    setError(null)
    setUnsaved([])
    try {
      if (saveFirst) {
        const pending = await save()
        if (pending.length > 0) {
          setUnsaved(pending)
          return
        }
      }
      await action()
    } catch (failure) {
      setError(failure)
    } finally {
      setWorking(false)
    }
  }

  const revealSolution = () =>
    perform(async () => {
      await api.revealSolution(exercise.id)
      toast.success(t('exercise.menu.solutionDone'))
      props.onSolutionRevealed()
    })

  const reset = () =>
    perform(() => props.resetFiles(), { saveFirst: true })

  const remove = () =>
    perform(
      async () => {
        await api.deleteExercise(exercise.id)
        toast.success(t('exercise.menu.deleted'))
        props.onDeleted()
      },
      { saveFirst: true },
    )

  const openFolder = () => perform(() => api.openExerciseFolder(exercise.id))

  const struggle = () =>
    perform(async () => {
      await api.addExerciseConcept(exercise.id)
      toast.success(t('review.struggle.added'))
      notifyReviewChanged()
    })

  return (
    <div className="exercise-menu">
      <RowMenu label={t('exercise.menu.label')} disabled={props.resetting}>
        {(close) => {
          const then = (action: () => Promise<void>) => () => {
            close()
            void action()
          }
          return (
            <>
              <ConfirmButton
                label={t('exercise.menu.solution')}
                message={t('exercise.menu.solutionConfirm')}
                disabled={working}
                onConfirm={then(revealSolution)}
              />
              <ConfirmButton
                label={t('exercise.menu.reset')}
                message={t('exercise.menu.resetConfirm')}
                disabled={working || practiceRunning}
                onConfirm={then(reset)}
              />
              {exercise.kind === 'tested' && (
                <button
                  type="button"
                  disabled={operationRunning || rebuild.busy || !rebuild.loaded || !docker.ready}
                  onClick={then(async () => {
                    await rebuild.start(() => api.startRebuild(exercise.id))
                  })}
                >
                  {t('exercise.menu.rebuild')}
                </button>
              )}
              {(exercise.status === 'ready' || exercise.status === 'passed') && (
                <StruggleItem exerciseId={exercise.id} disabled={working} onAdd={then(struggle)} />
              )}
              <button type="button" disabled={working} onClick={then(openFolder)}>
                {t('exercise.menu.openFolder')}
              </button>
              <ConfirmButton
                label={t('exercise.menu.delete')}
                message={
                  exercise.workspacePath === null
                    ? t('exercise.menu.deleteConfirmNoFolder')
                    : t('exercise.menu.deleteConfirm', { path: exercise.workspacePath })
                }
                disabled={working}
                onConfirm={then(remove)}
              />
            </>
          )
        }}
      </RowMenu>
      {unsaved.length > 0 && (
        <p role="alert" className="error-message">
          {t('exercise.unsaved', { files: unsaved.join(', ') })}
        </p>
      )}
      {error !== null && <ErrorMessage error={error} />}
    </div>
  )
}

/**
 * "Me cuesta" del menú. Vive solo mientras el menú está abierto, así que
 * consulta los repasos al abrirlo (no al montar la página) para saber si el
 * ejercicio ya está entre los activos.
 */
function StruggleItem({
  exerciseId,
  disabled,
  onAdd,
}: {
  exerciseId: string
  disabled: boolean
  onAdd: () => void
}) {
  const { t } = useTranslation()
  const api = useApi()
  // Hasta saber si ya está entre los activos, la entrada no se puede pulsar.
  const [state, setState] = useState<'loading' | 'already' | 'available'>('loading')
  useEffect(() => {
    let current = true
    api.listConcepts().then(
      (concepts) => {
        if (current) {
          const found = concepts.some((c) => c.exerciseId === exerciseId && c.status === 'active')
          setState(found ? 'already' : 'available')
        }
      },
      // Sin la lista, la entrada queda disponible: añadir es idempotente.
      () => {
        if (current) setState('available')
      },
    )
    return () => {
      current = false
    }
  }, [api, exerciseId])

  return (
    <button type="button" disabled={disabled || state !== 'available'} onClick={onAdd}>
      <StableLabel
        shown={t(state === 'already' ? 'review.exercise.alreadyAdded' : 'review.exercise.struggle')}
        labels={[t('review.exercise.alreadyAdded'), t('review.exercise.struggle')]}
      />
    </button>
  )
}

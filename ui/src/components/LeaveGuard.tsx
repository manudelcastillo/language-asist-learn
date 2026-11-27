import { useCallback, useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useBlocker, type BlockerFunction } from 'react-router'
import type { ExerciseFiles } from '../pages/useExerciseFiles'

/**
 * Al salir de la página por un enlace de la app con cambios pendientes, los
 * guarda antes; si alguno no se puede guardar (conflicto sin resolver,
 * borrado en disco, escritura fallida) no sale y pregunta: "Salir sin
 * guardar" o "Quedarme". Necesita un router de datos (`createHashRouter`).
 */
export default function LeaveGuard({ files }: { files: ExerciseFiles }) {
  const { t } = useTranslation()
  const latest = useRef(files)
  useEffect(() => {
    latest.current = files
  })
  const shouldBlock = useCallback<BlockerFunction>(
    ({ currentLocation, nextLocation }) =>
      currentLocation.pathname !== nextLocation.pathname && latest.current.pending(),
    [],
  )
  const blocker = useBlocker(shouldBlock)
  const blockerRef = useRef(blocker)
  useEffect(() => {
    blockerRef.current = blocker
  })
  const [asking, setAsking] = useState(false)
  const stayRef = useRef<HTMLButtonElement>(null)

  useEffect(() => {
    if (blocker.state !== 'blocked') return
    let active = true
    void latest.current.flush().then((saved) => {
      if (!active) return
      if (saved) blockerRef.current.proceed?.()
      else setAsking(true)
    })
    return () => {
      active = false
    }
  }, [blocker.state])

  useEffect(() => {
    if (asking) stayRef.current?.focus()
  }, [asking])

  if (!asking || blocker.state !== 'blocked') return null
  const unsaved = files.files.filter((f) => f.dirty).map((f) => f.path)
  return (
    <div role="alertdialog" aria-label={t('exercise.leave.title')} className="confirm leave-guard">
      <p className="confirm__message">{t('exercise.leave.message', { files: unsaved.join(', ') })}</p>
      <div className="actions">
        <button
          type="button"
          className="button--danger"
          onClick={() => {
            setAsking(false)
            blocker.proceed()
          }}
        >
          {t('exercise.leave.leave')}
        </button>
        <button
          ref={stayRef}
          type="button"
          onClick={() => {
            setAsking(false)
            blocker.reset()
          }}
        >
          {t('exercise.leave.stay')}
        </button>
      </div>
    </div>
  )
}

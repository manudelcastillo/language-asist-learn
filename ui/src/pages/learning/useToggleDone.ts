import { useState } from 'react'
import { useApi } from '../../api/ApiContext'
import type { LearningDetail, Section } from '../../api/types'

/** Marca la sección como hecha o pendiente (lo contrario de como está). */
export function useToggleDone(
  section: Section,
  onChange: (detail: LearningDetail) => void,
): { toggle(): void; busy: boolean; error: unknown } {
  const api = useApi()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>(null)

  function toggle() {
    setBusy(true)
    setError(null)
    api.setSectionDone(section.id, !section.done).then(
      (detail) => {
        setBusy(false)
        onChange(detail)
      },
      (e: unknown) => {
        setBusy(false)
        setError(e)
      },
    )
  }

  return { toggle, busy, error }
}

import { useEffect, useId, useRef, useState, type KeyboardEvent } from 'react'
import { useTranslation } from 'react-i18next'

/** Por qué no vale lo escrito: la clave de `exercise.files.problem`. */
export type NameProblem = 'empty' | 'separator' | 'invalidPath' | 'exists'

interface Props {
  /** Nombre accesible del campo. */
  label: string
  initial?: string
  /** `null` si vale. */
  validate(value: string): NameProblem | null
  /** Hace lo pedido; `true` si ha ido bien (entonces el campo se cierra). */
  onSubmit(value: string): Promise<boolean>
  onCancel(): void
}

/**
 * Campo en línea para un nombre o una ruta: recibe el foco, Enter confirma
 * (si vale) y Escape cancela. Un nombre que no vale se explica debajo.
 */
export default function NameInput({ label, initial = '', validate, onSubmit, onCancel }: Props) {
  const { t } = useTranslation()
  const problemId = useId()
  const ref = useRef<HTMLInputElement>(null)
  const [value, setValue] = useState(initial)
  const [problem, setProblem] = useState<NameProblem | null>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    ref.current?.focus()
    ref.current?.select()
  }, [])

  async function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === 'Escape') {
      event.preventDefault()
      onCancel()
      return
    }
    if (event.key !== 'Enter' || busy) return
    event.preventDefault()
    const found = validate(value)
    setProblem(found)
    if (found) return
    setBusy(true)
    const done = await onSubmit(value)
    setBusy(false)
    if (done) onCancel()
  }

  return (
    <div className="name-input">
      <input
        ref={ref}
        aria-label={label}
        value={value}
        readOnly={busy}
        aria-invalid={problem !== null}
        aria-describedby={problem ? problemId : undefined}
        spellCheck={false}
        autoCapitalize="off"
        autoComplete="off"
        onChange={(event) => setValue(event.target.value)}
        onKeyDown={(event) => void onKeyDown(event)}
      />
      {problem && (
        <p id={problemId} className="name-input__problem">
          {t(`exercise.files.problem.${problem}`)}
        </p>
      )}
    </div>
  )
}

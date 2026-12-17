import { X } from 'lucide-react'
import { useId, useState } from 'react'
import { useTranslation } from 'react-i18next'

interface Props {
  exclusions: string[]
  onChange(exclusions: string[]): void
  disabled?: boolean
}

/**
 * Exclusiones del usuario editables: cada patrón con su botón de quitar y
 * un campo para añadir otro (con Intro o "Añadir"). Un patrón vacío o
 * repetido no se añade. Guardar es cosa de quien lo usa.
 */
export default function ExclusionsEditor({ exclusions, onChange, disabled = false }: Props) {
  const { t } = useTranslation()
  const inputId = useId()
  const [draft, setDraft] = useState('')

  function add() {
    const pattern = draft.trim()
    if (pattern !== '' && !exclusions.includes(pattern)) onChange([...exclusions, pattern])
    setDraft('')
  }

  return (
    <>
      <ul className="chip-list">
        {exclusions.map((pattern) => (
          <li key={pattern}>
            <code>{pattern}</code>
            <button
              type="button"
              className="chip-list__remove"
              aria-label={t('permission.removeExclusion', { pattern })}
              disabled={disabled}
              onClick={() => onChange(exclusions.filter((e) => e !== pattern))}
            >
              <X size={14} strokeWidth={1.5} aria-hidden="true" />
            </button>
          </li>
        ))}
      </ul>
      <div className="language-row exclusions-editor__add">
        <div className="field">
          <label htmlFor={inputId}>{t('permission.addExclusionLabel')}</label>
          <input
            id={inputId}
            value={draft}
            disabled={disabled}
            placeholder="docs/**"
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault()
                add()
              }
            }}
          />
        </div>
        <button type="button" disabled={disabled} onClick={add}>
          {t('permission.add')}
        </button>
      </div>
    </>
  )
}

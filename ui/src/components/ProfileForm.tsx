import { useId, useRef, useState, type FormEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { useApi } from '../api/ApiContext'
import { AppError } from '../api/client'
import type { LearnerProfile, LearnerProfileInput, Level } from '../api/types'
import { useAppState } from '../appState'
import ErrorMessage from './ErrorMessage'

const LEVELS: Level[] = ['beginner', 'intermediate', 'advanced', 'expert']

/** Fila editable de lenguaje. `key` solo sirve para que React no mezcle filas al quitar. */
interface LanguageRow {
  key: number
  name: string
  level: Level
}

function addRow(rows: LanguageRow[]): LanguageRow[] {
  const key = Math.max(-1, ...rows.map((row) => row.key)) + 1
  return [...rows, { key, name: '', level: 'beginner' }]
}

interface Props {
  /** Datos con los que se rellena el formulario (p. ej. el perfil actual). */
  initial?: LearnerProfileInput | null
  /** Se llama tras guardar en el core y actualizar el estado de la app. */
  onSaved(profile: LearnerProfile): void
  /** Se llama cuando el usuario cambia cualquier campo o añade/quita un lenguaje. */
  onEdit?(): void
}

/**
 * Formulario del perfil del alumno. Valida en cliente las mismas reglas que
 * el core (al menos un lenguaje, ninguno sin nombre, años como `u8`).
 */
export default function ProfileForm({ initial, onSaved, onEdit }: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const { setProfile } = useAppState()
  const id = useId()

  const [rows, setRows] = useState<LanguageRow[]>(() =>
    initial
      ? initial.knownLanguages.map((k, index) => ({ key: index, name: k.name, level: k.level }))
      : [{ key: 0, name: '', level: 'beginner' }],
  )
  const [years, setYears] = useState(initial?.yearsExperience?.toString() ?? '')
  const yearsRef = useRef<HTMLInputElement>(null)
  const [yearsInvalid, setYearsInvalid] = useState(false)
  const [projectKinds, setProjectKinds] = useState(initial?.projectKinds ?? '')
  const [learningPreferences, setLearningPreferences] = useState(
    initial?.learningPreferences ?? '',
  )
  const [notes, setNotes] = useState(initial?.notes ?? '')
  const [submitted, setSubmitted] = useState(false)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<unknown>(null)

  const updateRow = (key: number, change: Partial<LanguageRow>) =>
    setRows((current) => current.map((row) => (row.key === key ? { ...row, ...change } : row)))

  /** Años como `u8`, `null` si está vacío o `undefined` si no son válidos. */
  function parseYears(): number | null | undefined {
    // Con texto no numérico el navegador deja `value` en '' y marca
    // `badInput`: sin esta comprobación se guardaría `null` en silencio.
    if (yearsRef.current?.validity.badInput) return undefined
    if (years.trim() === '') return null
    const value = Number(years)
    return Number.isInteger(value) && value >= 0 && value <= 255 ? value : undefined
  }

  /** Devuelve la entrada para el core, o el texto del primer error de validación. */
  function validate(): LearnerProfileInput | string {
    if (rows.length === 0) return t('profile.errors.noLanguages')
    if (rows.some((row) => row.name.trim() === '')) return t('profile.errors.emptyName')
    const yearsExperience = parseYears()
    if (yearsExperience === undefined) return t('profile.errors.years')
    return {
      knownLanguages: rows.map((row) => ({ name: row.name.trim(), level: row.level })),
      yearsExperience,
      projectKinds,
      learningPreferences,
      notes,
    }
  }

  async function handleSubmit(event: FormEvent) {
    event.preventDefault()
    setSubmitted(true)
    const input = validate()
    setYearsInvalid(parseYears() === undefined)
    if (typeof input === 'string') {
      setError(new AppError('invalidInput', input))
      return
    }
    setError(null)
    setSaving(true)
    try {
      const profile = await api.saveProfile(input)
      setProfile(profile)
      onSaved(profile)
    } catch (e) {
      setError(e)
    } finally {
      setSaving(false)
    }
  }

  const yearsId = `${id}-years`
  const projectKindsId = `${id}-project-kinds`
  const preferencesId = `${id}-preferences`
  const notesId = `${id}-notes`

  return (
    <form onSubmit={handleSubmit} onChange={() => onEdit?.()} noValidate>
      <fieldset>
        <legend>{t('profile.languages')}</legend>
        {rows.map((row, index) => {
          const n = index + 1
          const nameId = `${id}-lang-${row.key}-name`
          const levelId = `${id}-lang-${row.key}-level`
          return (
            <div key={row.key} className="language-row">
              <div className="field">
                <label htmlFor={nameId}>{t('profile.languageName', { n })}</label>
                <input
                  id={nameId}
                  value={row.name}
                  aria-invalid={submitted && row.name.trim() === ''}
                  onChange={(e) => updateRow(row.key, { name: e.target.value })}
                />
              </div>
              <div className="field">
                <label htmlFor={levelId}>{t('profile.languageLevel', { n })}</label>
                <select
                  id={levelId}
                  value={row.level}
                  onChange={(e) => updateRow(row.key, { level: e.target.value as Level })}
                >
                  {LEVELS.map((level) => (
                    <option key={level} value={level}>
                      {t(`profile.levels.${level}`)}
                    </option>
                  ))}
                </select>
              </div>
              <button
                type="button"
                aria-label={t('profile.removeLanguage', { n })}
                onClick={() => {
                  setRows((current) => current.filter((r) => r.key !== row.key))
                  onEdit?.()
                }}
              >
                {t('profile.remove')}
              </button>
            </div>
          )
        })}
        <div className="actions">
          <button
            type="button"
            onClick={() => {
              setRows(addRow)
              onEdit?.()
            }}
          >
            {t('profile.addLanguage')}
          </button>
        </div>
      </fieldset>

      <div className="field">
        <label htmlFor={yearsId}>{t('profile.years')}</label>
        <input
          id={yearsId}
          ref={yearsRef}
          type="number"
          min={0}
          max={255}
          step={1}
          value={years}
          aria-invalid={yearsInvalid}
          onChange={(e) => setYears(e.target.value)}
        />
        <span className="hint">{t('profile.optional')}</span>
      </div>
      <div className="field">
        <label htmlFor={projectKindsId}>{t('profile.projectKinds')}</label>
        <textarea
          id={projectKindsId}
          value={projectKinds}
          onChange={(e) => setProjectKinds(e.target.value)}
        />
      </div>
      <div className="field">
        <label htmlFor={preferencesId}>{t('profile.learningPreferences')}</label>
        <textarea
          id={preferencesId}
          value={learningPreferences}
          onChange={(e) => setLearningPreferences(e.target.value)}
        />
      </div>
      <div className="field">
        <label htmlFor={notesId}>{t('profile.notes')}</label>
        <textarea id={notesId} value={notes} onChange={(e) => setNotes(e.target.value)} />
      </div>

      {error !== null && <ErrorMessage error={error} />}

      <div className="actions">
        <button type="submit" className="button--primary" disabled={saving}>
          {t('profile.save')}
        </button>
      </div>
    </form>
  )
}

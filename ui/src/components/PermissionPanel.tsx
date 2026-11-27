import { useEffect, useId, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'
import { AppError } from '../api/client'
import { useApi } from '../api/ApiContext'
import type { Repo } from '../api/types'
import { useAppState } from '../appState'
import ErrorMessage from './ErrorMessage'
import { errorTitle } from './errorText'

interface Props {
  repo: Repo
  /** Se llama con el repo ya con permiso, haya arrancado o no la detección. */
  onGranted(repo: Repo): void
  onCancel?(): void
}

/**
 * Pide permiso para que la IA lea el repo (solo lectura): muestra el
 * proveedor y modelo activos, la ruta y las exclusiones (las de siempre y
 * las del usuario, editables). "Permitir y explorar" guarda las exclusiones
 * si cambiaron, da el permiso y lanza la detección.
 */
export default function PermissionPanel({ repo, onGranted, onCancel }: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const { settings } = useAppState()
  const inputId = useId()
  const [defaults, setDefaults] = useState<string[]>([])
  const [defaultsError, setDefaultsError] = useState<unknown>(null)
  const [exclusions, setExclusions] = useState(repo.exclusions)
  const [draft, setDraft] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>(null)

  useEffect(() => {
    let cancelled = false
    api.defaultExclusions().then(
      (list) => {
        if (!cancelled) setDefaults(list)
      },
      (e: unknown) => {
        if (!cancelled) setDefaultsError(e)
      },
    )
    return () => {
      cancelled = true
    }
  }, [api])

  const { provider, model } = settings.ai
  const providerName = t(`aiSetup.providers.${provider}`)
  const modelName = model ?? t('permission.defaultModel')

  function addExclusion() {
    const pattern = draft.trim()
    if (pattern !== '' && !exclusions.includes(pattern)) setExclusions([...exclusions, pattern])
    setDraft('')
  }

  const changed =
    exclusions.length !== repo.exclusions.length ||
    exclusions.some((e, i) => e !== repo.exclusions[i])

  async function allow() {
    setBusy(true)
    setError(null)
    try {
      if (changed) await api.setRepoExclusions(repo.id, exclusions)
      const granted = await api.grantRepoPermission(repo.id)
      try {
        await api.startDetection(repo.id)
      } catch (e) {
        // El permiso ya está dado y la página del repo permite reintentar;
        // como el panel se desmonta al navegar, el aviso va en un toast.
        const { kind, message } = AppError.from(e)
        toast.error(t('permission.detectionFailed'), {
          description: [errorTitle(t, kind), message].filter((x) => x !== '').join(' '),
        })
      }
      onGranted(granted)
    } catch (e) {
      setError(e)
      setBusy(false)
    }
  }

  return (
    <section className="panel permission-panel" aria-labelledby={`${inputId}-title`}>
      <h2 id={`${inputId}-title`}>{t('permission.title')}</h2>
      <p>
        {provider === 'ollama'
          ? t('permission.textLocal', { model: modelName })
          : t('permission.text', { provider: providerName, model: modelName })}
      </p>
      <p>
        <code>{repo.path}</code>
      </p>

      <h3>{t('permission.defaultExclusions')}</h3>
      <p className="hint">{t('permission.defaultExclusionsHint')}</p>
      {defaultsError !== null && <ErrorMessage error={defaultsError} />}
      <ul className="chip-list">
        {defaults.map((pattern) => (
          <li key={pattern}>
            <code>{pattern}</code>
          </li>
        ))}
      </ul>

      <h3>{t('permission.userExclusions')}</h3>
      <ul className="chip-list">
        {exclusions.map((pattern) => (
          <li key={pattern}>
            <code>{pattern}</code>
            <button
              type="button"
              className="chip-list__remove"
              aria-label={t('permission.removeExclusion', { pattern })}
              disabled={busy}
              onClick={() => setExclusions(exclusions.filter((e) => e !== pattern))}
            >
              ×
            </button>
          </li>
        ))}
      </ul>
      <div className="language-row">
        <div className="field">
          <label htmlFor={inputId}>{t('permission.addExclusionLabel')}</label>
          <input
            id={inputId}
            value={draft}
            disabled={busy}
            placeholder="docs/**"
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault()
                addExclusion()
              }
            }}
          />
        </div>
        <button type="button" disabled={busy} onClick={addExclusion}>
          {t('permission.add')}
        </button>
      </div>

      {error !== null && <ErrorMessage error={error} />}
      <div className="actions">
        {onCancel && (
          <button type="button" disabled={busy} onClick={onCancel}>
            {t('permission.cancel')}
          </button>
        )}
        <button type="button" className="button--primary" disabled={busy} onClick={() => void allow()}>
          {t('permission.allow')}
        </button>
      </div>
    </section>
  )
}

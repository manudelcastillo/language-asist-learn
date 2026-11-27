import { useEffect, useId, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { toast } from 'sonner'
import { AppError } from '../api/client'
import { useApi } from '../api/ApiContext'
import { effectiveModel } from '../api/models'
import type { Repo } from '../api/types'
import { useAppState } from '../appState'
import ErrorMessage from './ErrorMessage'
import ExclusionsEditor from './ExclusionsEditor'
import { errorTitle } from './errorText'

interface Props {
  repo: Repo
  /** Se llama con el repo ya con permiso, haya arrancado o no la detección. */
  onGranted(repo: Repo): void
  onCancel?(): void
}

/**
 * Pide permiso para que la IA lea el repo (solo lectura): muestra el
 * proveedor y el modelo que se usará (sin modelo, no deja permitir), la ruta y las exclusiones (las de siempre y
 * las del usuario, editables). "Permitir y explorar" guarda las exclusiones
 * si cambiaron, da el permiso y lanza la detección.
 */
export default function PermissionPanel({ repo, onGranted, onCancel }: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const { settings } = useAppState()
  const titleId = useId()
  const [defaults, setDefaults] = useState<string[]>([])
  const [defaultsError, setDefaultsError] = useState<unknown>(null)
  const [exclusions, setExclusions] = useState(repo.exclusions)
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

  const { provider } = settings.ai
  const providerName = t(`aiSetup.providers.${provider}`)
  // El mismo que usará el core; sin modelo no se puede explorar.
  const model = effectiveModel(settings.ai)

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
    <section className="panel permission-panel" aria-labelledby={titleId}>
      <h2 id={titleId}>{t('permission.title')}</h2>
      {model === null ? (
        <p role="note">
          {t('permission.noModel', { provider: providerName })}{' '}
          <Link to="/settings">{t('permission.settingsLink')}</Link>
        </p>
      ) : (
        <p>
          {provider === 'ollama'
            ? t('permission.textLocal', { model })
            : t('permission.text', { provider: providerName, model })}
        </p>
      )}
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
      <ExclusionsEditor exclusions={exclusions} onChange={setExclusions} disabled={busy} />

      {error !== null && <ErrorMessage error={error} />}
      <div className="actions">
        {onCancel && (
          <button type="button" disabled={busy} onClick={onCancel}>
            {t('permission.cancel')}
          </button>
        )}
        <button
          type="button"
          className="button--primary"
          disabled={busy || model === null}
          onClick={() => void allow()}
        >
          {t('permission.allow')}
        </button>
      </div>
    </section>
  )
}

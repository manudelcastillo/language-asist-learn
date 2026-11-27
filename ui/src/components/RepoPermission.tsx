import { useId, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'
import { useApi } from '../api/ApiContext'
import type { Repo } from '../api/types'
import ConfirmButton from './ConfirmButton'
import ErrorMessage from './ErrorMessage'
import ExclusionsEditor from './ExclusionsEditor'
import { formatDateTime } from './formatDate'

interface Props {
  /** Con permiso vigente. */
  repo: Repo
  /** Se llama con el repo guardado (exclusiones nuevas o permiso retirado). */
  onChange(repo: Repo): void
}

/**
 * Permiso vigente de un repo: cuándo se dio, las exclusiones del usuario
 * (se guardan con "Guardar exclusiones") y "Revocar permiso", con
 * confirmación.
 */
export default function RepoPermission({ repo, onChange }: Props) {
  const { t, i18n } = useTranslation()
  const api = useApi()
  const titleId = useId()
  const [exclusions, setExclusions] = useState(repo.exclusions)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>(null)

  const changed =
    exclusions.length !== repo.exclusions.length ||
    exclusions.some((e, i) => e !== repo.exclusions[i])

  async function run(action: () => Promise<Repo>, done: string) {
    setBusy(true)
    setError(null)
    try {
      const saved = await action()
      setExclusions(saved.exclusions)
      setBusy(false)
      toast.success(done)
      onChange(saved)
    } catch (e) {
      setError(e)
      setBusy(false)
    }
  }

  return (
    <section className="panel" aria-labelledby={titleId}>
      <h2 id={titleId}>{t('repo.permission.title')}</h2>
      {repo.permissionGrantedAt !== null && (
        <p>
          {t('repo.permission.grantedAt', {
            date: formatDateTime(repo.permissionGrantedAt, i18n.language),
          })}
        </p>
      )}
      <h3>{t('permission.userExclusions')}</h3>
      <ExclusionsEditor exclusions={exclusions} onChange={setExclusions} disabled={busy} />
      {error !== null && <ErrorMessage error={error} />}
      <div className="actions">
        <button
          type="button"
          disabled={busy || !changed}
          onClick={() =>
            void run(() => api.setRepoExclusions(repo.id, exclusions), t('repo.permission.saved'))
          }
        >
          {t('repo.permission.saveExclusions')}
        </button>
        <ConfirmButton
          label={t('repo.permission.revoke')}
          message={t('repo.permission.revokeConfirm')}
          disabled={busy}
          onConfirm={() =>
            void run(() => api.revokeRepoPermission(repo.id), t('repo.permission.revoked'))
          }
        />
      </div>
    </section>
  )
}

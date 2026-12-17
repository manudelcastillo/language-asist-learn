import { ICON } from '../components/icon'
import { FolderOpen } from 'lucide-react'
import { useId, useState, type FormEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { useNavigate } from 'react-router'
import { toast } from 'sonner'
import { AppError } from '../api/client'
import { useApi } from '../api/ApiContext'
import type { Repo } from '../api/types'
import { useBreadcrumbs } from '../components/breadcrumbsContext'
import ErrorMessage from '../components/ErrorMessage'
import PermissionPanel from '../components/PermissionPanel'

/** Alta de un aprendizaje: desde una carpeta local (con permiso) o desde una palabra clave. */
export default function NewLearning() {
  const { t } = useTranslation()
  useBreadcrumbs([{ label: t('newLearning.title') }])
  const api = useApi()
  const navigate = useNavigate()
  const keywordId = useId()
  const [keyword, setKeyword] = useState('')
  const [generating, setGenerating] = useState(false)
  const [keywordError, setKeywordError] = useState<unknown>(null)
  const [picking, setPicking] = useState(false)
  const [repoError, setRepoError] = useState<unknown>(null)
  /** Repo esperando permiso; `added` si lo ha añadido esta misma elección. */
  const [pending, setPending] = useState<{ repo: Repo; added: boolean } | null>(null)

  async function pickFolder() {
    setPicking(true)
    setRepoError(null)
    try {
      const path = await api.pickFolder()
      if (path === null) return
      // `addRepo` devuelve el repo existente si ya estaba: se mira antes para
      // saber si cancelar debe quitarlo.
      const known = new Set((await api.listRepos()).map((r) => r.id))
      const repo = await api.addRepo(path)
      if (repo.permissionGrantedAt !== null) {
        navigate(`/repos/${repo.id}`)
      } else {
        setPending({ repo, added: !known.has(repo.id) })
      }
    } catch (e) {
      setRepoError(e)
    } finally {
      setPicking(false)
    }
  }

  /** Cancelar el permiso no deja en Inicio un repo sin permiso añadido aquí. */
  function cancelPermission() {
    if (pending?.added) {
      api.removeRepo(pending.repo.id).catch((e: unknown) => setRepoError(e))
    }
    setPending(null)
  }

  async function createPlan(event: FormEvent) {
    event.preventDefault()
    const word = keyword.trim()
    if (word === '') {
      setKeywordError(new AppError('invalidInput', t('newLearning.emptyKeyword')))
      return
    }
    setGenerating(true)
    setKeywordError(null)
    try {
      const started = await api.startLearning({ keyword: word })
      if (started.learningId === null) {
        throw new AppError('internal', t('newLearning.noPlan'))
      }
      toast.success(t('newLearning.created'))
      navigate(`/learnings/${started.learningId}`)
    } catch (e) {
      setKeywordError(e)
      setGenerating(false)
    }
  }

  return (
    <section>
      <h1>{t('newLearning.title')}</h1>

      <div className="panel">
        <h2>{t('newLearning.fromRepo.title')}</h2>
        <p>{t('newLearning.fromRepo.text')}</p>
        {repoError !== null && <ErrorMessage error={repoError} />}
        <div className="actions">
          <button type="button" disabled={picking || pending !== null} onClick={() => void pickFolder()}>
            <FolderOpen {...ICON} />
            {t('newLearning.fromRepo.pick')}
          </button>
        </div>
      </div>

      {pending && (
        <PermissionPanel
          repo={pending.repo}
          onCancel={cancelPermission}
          onGranted={(repo) => navigate(`/repos/${repo.id}`)}
        />
      )}

      <form className="panel" onSubmit={(e) => void createPlan(e)} noValidate>
        <h2>{t('newLearning.keyword.title')}</h2>
        <p>{t('newLearning.keyword.text')}</p>
        <div className="field">
          <label htmlFor={keywordId}>{t('newLearning.keyword.label')}</label>
          <input
            id={keywordId}
            value={keyword}
            disabled={generating}
            placeholder={t('newLearning.keyword.placeholder')}
            onChange={(e) => setKeyword(e.target.value)}
          />
        </div>
        {keywordError !== null && <ErrorMessage error={keywordError} />}
        {generating && <p role="status">{t('newLearning.generating')}</p>}
        <div className="actions">
          <button type="submit" className="button--primary" disabled={generating}>
            {t('newLearning.keyword.submit')}
          </button>
        </div>
      </form>
    </section>
  )
}

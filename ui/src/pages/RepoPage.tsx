import { useCallback, useEffect, useId, useRef, useState, type FormEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, useNavigate, useParams } from 'react-router'
import { toast } from 'sonner'
import { AppError } from '../api/client'
import { useApi } from '../api/ApiContext'
import type { FileRead, Repo, Technology } from '../api/types'
import { useBreadcrumbs } from '../components/breadcrumbsContext'
import ConfirmButton from '../components/ConfirmButton'
import ErrorMessage from '../components/ErrorMessage'
import FileReads from '../components/FileReads'
import OperationProgress from '../components/OperationProgress'
import PermissionPanel from '../components/PermissionPanel'
import RepoPermission from '../components/RepoPermission'
import TechnologyList from '../components/TechnologyList'
import { useOperation, useOperationDone } from '../operations'

/** Lo que muestra la página, cargado al entrar. */
interface RepoData {
  repo: Repo
  technologies: Technology[]
  reads: FileRead[]
  /** `technologyId` → `learningId` de los planes ya creados. */
  plans: Record<string, string>
}

type Load =
  | { status: 'loading' }
  | { status: 'notFound' }
  | { status: 'error'; error: unknown }
  | { status: 'ready'; data: RepoData }

/**
 * Página de un repo: permiso, detección de tecnologías (con su progreso),
 * la lista para elegir qué aprender, palabras clave a mano y el registro de
 * archivos leídos.
 */
export default function RepoPage() {
  const { t } = useTranslation()
  const api = useApi()
  const { repoId = '' } = useParams()
  // Con el repo al que corresponde: al cambiar de repo vuelve a "cargando".
  const [loaded, setLoaded] = useState<{ repoId: string; load: Load } | null>(null)
  const load: Load = loaded?.repoId === repoId ? loaded.load : { status: 'loading' }

  useEffect(() => {
    let cancelled = false
    Promise.all([
      api.getRepo(repoId),
      api.listTechnologies(repoId),
      api.repoReads(repoId),
      api.listLearnings(),
    ]).then(
      ([repo, technologies, reads, learnings]) => {
        const plans: Record<string, string> = {}
        for (const l of learnings) if (l.technologyId !== null) plans[l.technologyId] = l.id
        const data = { repo, technologies, reads, plans }
        if (!cancelled) setLoaded({ repoId, load: { status: 'ready', data } })
      },
      (error: unknown) => {
        if (cancelled) return
        const notFound = AppError.from(error).kind === 'notFound'
        setLoaded({ repoId, load: notFound ? { status: 'notFound' } : { status: 'error', error } })
      },
    )
    return () => {
      cancelled = true
    }
  }, [api, repoId])

  // Solo cambia los datos si siguen siendo del repo que pidió el cambio: una
  // respuesta tardía de otro repo se descarta.
  const update = useCallback((forRepoId: string, change: (data: RepoData) => RepoData) => {
    setLoaded((current) =>
      current?.repoId === forRepoId && current.load.status === 'ready'
        ? { ...current, load: { status: 'ready', data: change(current.load.data) } }
        : current,
    )
  }, [])

  switch (load.status) {
    case 'loading':
      return <p className="hint">{t('app.loading')}</p>
    case 'error':
      return <ErrorMessage error={load.error} />
    case 'notFound':
      return (
        <section>
          <h1>{t('repo.notFound')}</h1>
          <Link to="/">{t('repo.backHome')}</Link>
        </section>
      )
    case 'ready':
      return <LoadedRepo data={load.data} update={update} />
  }
}

function LoadedRepo({
  data,
  update,
}: {
  data: RepoData
  update(repoId: string, change: (data: RepoData) => RepoData): void
}) {
  const { t } = useTranslation()
  const api = useApi()
  const navigate = useNavigate()
  const techTitleId = useId()
  const { repo, technologies, reads, plans } = data
  useBreadcrumbs([{ label: repo.name }])
  const granted = repo.permissionGrantedAt !== null
  const detection = useOperation({ kind: 'detect', repoId: repo.id })
  const detecting = detection?.status === 'running'
  // Sin herramientas no hay detección: el aviso propio sustituye al error genérico.
  const toolsUnsupported =
    detection?.status === 'failed' && detection.error?.kind === 'ai.toolsUnsupported'
  const hasTechnologies = technologies.length > 0
  // Sin permiso ni tecnologías solo queda dar permiso o añadir palabras clave.
  const showTechnologies = granted || hasTechnologies
  const [starting, setStarting] = useState(false)
  const [detectError, setDetectError] = useState<unknown>(null)
  const [removing, setRemoving] = useState(false)
  const [removeError, setRemoveError] = useState<unknown>(null)
  const mounted = useRef(true)

  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])

  const setRepo = (next: Repo) => update(repo.id, (d) => ({ ...d, repo: next }))
  const putTechnology = (tech: Technology) =>
    update(repo.id, (d) => ({
      ...d,
      technologies: d.technologies.some((x) => x.id === tech.id)
        ? d.technologies.map((x) => (x.id === tech.id ? tech : x))
        : [...d.technologies, tech],
    }))

  useOperationDone(detection, () => {
    const repoId = repo.id
    Promise.all([api.listTechnologies(repoId), api.repoReads(repoId)]).then(
      ([nextTechnologies, nextReads]) =>
        update(repoId, (d) => ({ ...d, technologies: nextTechnologies, reads: nextReads })),
      (e: unknown) => {
        if (mounted.current) setDetectError(e)
      },
    )
  })

  async function redetect() {
    setStarting(true)
    setDetectError(null)
    try {
      await api.startDetection(repo.id)
    } catch (e) {
      setDetectError(e)
    } finally {
      setStarting(false)
    }
  }

  async function remove() {
    setRemoving(true)
    setRemoveError(null)
    try {
      await api.removeRepo(repo.id)
      toast.success(t('repo.remove.done'))
      navigate('/')
    } catch (e) {
      setRemoveError(e)
      setRemoving(false)
    }
  }

  return (
    <section className="repo-page">
      <h1>{repo.name}</h1>
      <p>
        <code>{repo.path}</code>
      </p>

      {!granted && <PermissionPanel repo={repo} onGranted={setRepo} />}

      <section className="panel" aria-labelledby={techTitleId}>
        <h2 id={techTitleId}>{t('repo.tech.title')}</h2>
        {!granted && hasTechnologies && (
          <p role="note" className="hint">
            {t('repo.detection.noPermission')}
          </p>
        )}
        {showTechnologies && (
          <div className="actions">
            <button
              type="button"
              disabled={!granted || detecting || starting}
              onClick={() => void redetect()}
            >
              {t('repo.detection.redetect')}
            </button>
          </div>
        )}
        {toolsUnsupported && (
          <p role="note" className="warning-message">
            {t('repo.detection.toolsUnsupported')}
          </p>
        )}
        {detection && !toolsUnsupported && (
          <OperationProgress
            operation={detection}
            onCancel={() => {
              api.cancelOperation(detection.id).catch((e: unknown) => setDetectError(e))
            }}
          />
        )}
        {detectError !== null && <ErrorMessage error={detectError} />}
        {showTechnologies && (
          <TechnologyList technologies={technologies} plans={plans} onChange={putTechnology} />
        )}
        <KeywordForm repoId={repo.id} onAdded={putTechnology} />
      </section>

      <FileReads reads={reads} />

      {granted && <RepoPermission repo={repo} onChange={setRepo} />}

      <div className="panel">
        {removeError !== null && <ErrorMessage error={removeError} />}
        <ConfirmButton
          label={t('repo.remove.button')}
          message={t('repo.remove.confirm')}
          disabled={removing}
          onConfirm={() => void remove()}
        />
      </div>
    </section>
  )
}

/** Añadir a mano una palabra clave, que entra confirmada en la lista. */
function KeywordForm({ repoId, onAdded }: { repoId: string; onAdded(tech: Technology): void }) {
  const { t } = useTranslation()
  const api = useApi()
  const inputId = useId()
  const [keyword, setKeyword] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>(null)

  async function submit(event: FormEvent) {
    event.preventDefault()
    const name = keyword.trim()
    if (name === '') return
    setBusy(true)
    setError(null)
    try {
      onAdded(await api.addKeyword(repoId, name))
      setKeyword('')
      toast.success(t('repo.keyword.added'))
    } catch (e) {
      setError(e)
    } finally {
      setBusy(false)
    }
  }

  return (
    <form className="keyword-form" onSubmit={(e) => void submit(e)} noValidate>
      <div className="language-row">
        <div className="field">
          <label htmlFor={inputId}>{t('repo.keyword.label')}</label>
          <input
            id={inputId}
            value={keyword}
            disabled={busy}
            placeholder={t('repo.keyword.placeholder')}
            onChange={(e) => setKeyword(e.target.value)}
          />
        </div>
        <button type="submit" disabled={busy}>
          {t('repo.keyword.add')}
        </button>
      </div>
      {error !== null && <ErrorMessage error={error} />}
    </form>
  )
}

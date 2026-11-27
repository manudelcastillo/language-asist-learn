import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { useApi } from '../api/ApiContext'
import type { Learning, Repo } from '../api/types'
import { useAppState } from '../appState'
import ErrorMessage from '../components/ErrorMessage'

/** Resultado de comprobar si el proveedor guardado tiene la key que necesita. */
type KeyCheck = { status: 'pending' } | { status: 'ok' } | { status: 'missing' } | { status: 'error'; error: unknown }

/** Aprendizajes y repos; `null` mientras cargan. */
type Lists = { learnings: Learning[]; repos: Repo[] }

function LearningRow({ learning }: { learning: Learning }) {
  const { t } = useTranslation()
  const { id, technology, repoName, sectionsDone, sectionsTotal } = learning
  return (
    <li>
      <Link to={`/learnings/${id}`} className="list-row">
        <span className="list-row__title">{technology}</span>
        {repoName !== null ? (
          <span className="list-row__meta">{repoName}</span>
        ) : (
          <span className="list-row__meta list-row__meta--muted">{t('home.learnings.noRepo')}</span>
        )}
        <span className="list-row__count">
          {sectionsDone}/{sectionsTotal}
        </span>
        <div
          className="progress"
          role="progressbar"
          aria-label={t('home.learnings.progress', { technology })}
          aria-valuemin={0}
          aria-valuemax={sectionsTotal}
          aria-valuenow={sectionsDone}
        >
          <div
            className="progress__fill"
            style={{ width: sectionsTotal === 0 ? 0 : `${(sectionsDone / sectionsTotal) * 100}%` }}
          />
        </div>
      </Link>
    </li>
  )
}

export default function Home() {
  const { t } = useTranslation()
  const api = useApi()
  const { settings } = useAppState()
  const provider = settings.ai.provider
  const [lists, setLists] = useState<Lists | null>(null)
  const [listsError, setListsError] = useState<unknown>(null)
  const [keyCheck, setKeyCheck] = useState<{ provider: string; check: KeyCheck } | null>(null)
  const check: KeyCheck =
    provider === 'ollama'
      ? { status: 'ok' }
      : keyCheck?.provider === provider
        ? keyCheck.check
        : { status: 'pending' }

  useEffect(() => {
    let cancelled = false
    Promise.all([api.listLearnings(), api.listRepos()]).then(
      ([learnings, repos]) => {
        if (!cancelled) setLists({ learnings, repos })
      },
      (error: unknown) => {
        if (!cancelled) setListsError(error)
      },
    )
    return () => {
      cancelled = true
    }
  }, [api])

  useEffect(() => {
    if (provider === 'ollama') return
    let cancelled = false
    api.hasApiKey(provider).then(
      (has) => {
        if (!cancelled) setKeyCheck({ provider, check: { status: has ? 'ok' : 'missing' } })
      },
      (error: unknown) => {
        if (!cancelled) setKeyCheck({ provider, check: { status: 'error', error } })
      },
    )
    return () => {
      cancelled = true
    }
  }, [api, provider])

  return (
    <section>
      <h1>{t('home.title')}</h1>
      {check.status === 'missing' && (
        <div role="note" className="warning-message">
          <p>
            <strong>{t('home.aiNotice.title')}</strong> {t('home.aiNotice.text')}
          </p>
          <Link to="/settings">{t('home.aiNotice.link')}</Link>
        </div>
      )}
      {check.status === 'error' && <ErrorMessage error={check.error} />}
      <p>
        <Link to="/new" className="button button--primary">
          {t('home.newLearning')}
        </Link>
      </p>
      {listsError !== null && <ErrorMessage error={listsError} />}
      <h2>{t('home.learnings.title')}</h2>
      {lists &&
        (lists.learnings.length === 0 ? (
          <p>{t('home.learnings.empty')}</p>
        ) : (
          <ul className="list">
            {lists.learnings.map((learning) => (
              <LearningRow key={learning.id} learning={learning} />
            ))}
          </ul>
        ))}
      <h2>{t('home.repos.title')}</h2>
      {lists &&
        (lists.repos.length === 0 ? (
          <p>{t('home.repos.empty')}</p>
        ) : (
          <ul className="list">
            {lists.repos.map((repo) => (
              <li key={repo.id}>
                <Link to={`/repos/${repo.id}`} className="list-row">
                  <span className="list-row__title">{repo.name}</span>
                  <span className="list-row__meta list-row__meta--muted">
                    {repo.permissionGrantedAt !== null
                      ? t('home.repos.granted')
                      : t('home.repos.notGranted')}
                  </span>
                </Link>
              </li>
            ))}
          </ul>
        ))}
      <p>
        <Link to="/settings">{t('home.settingsLink')}</Link>
      </p>
    </section>
  )
}

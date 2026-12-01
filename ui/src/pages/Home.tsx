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

function LearningCard({ learning }: { learning: Learning }) {
  const { t } = useTranslation()
  const { id, technology, repoName, sectionsDone, sectionsTotal } = learning
  const percent = sectionsTotal === 0 ? 0 : Math.round((sectionsDone / sectionsTotal) * 100)
  const finished = sectionsTotal > 0 && sectionsDone === sectionsTotal
  const titleId = `home-learning-${id}`
  const action = sectionsTotal === 0 ? 'open' : finished ? 'review' : 'continue'
  return (
    <li className="card home-card">
      <h3 id={titleId}>{technology}</h3>
      {repoName !== null ? (
        <p className="home-card__meta">{repoName}</p>
      ) : (
        <p className="home-card__meta home-card__meta--muted">{t('home.learnings.noRepo')}</p>
      )}
      {sectionsTotal > 0 && (
        <div className="home-card__progress">
          <div
            className="progress"
            role="progressbar"
            aria-label={t('home.learnings.progress', { technology })}
            aria-valuemin={0}
            aria-valuemax={sectionsTotal}
            aria-valuenow={sectionsDone}
          >
            <div className="progress__fill" style={{ width: `${percent}%` }} />
          </div>
          <p className="home-card__meta">
            {t('home.learnings.summary', { done: sectionsDone, total: sectionsTotal, percent })}
          </p>
        </div>
      )}
      <Link
        to={`/learnings/${id}`}
        aria-describedby={titleId}
        className={action === 'continue' ? 'button button--primary home-card__action' : 'button home-card__action'}
      >
        {t(`home.learnings.${action}`)}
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

  const learnings = lists?.learnings ?? []
  // Hasta que cargan las listas se muestra el título neutro de la página.
  const heading = !lists
    ? t('home.title')
    : learnings.length > 0
      ? t('home.greeting.continue')
      : t('home.greeting.start')

  return (
    <section className="home">
      <h1>{heading}</h1>
      <p className="home-subtitle">{t('home.subtitle')}</p>
      <p>
        <Link to="/new" className="button button--primary button--large">
          {t('home.newLearning')}
        </Link>
      </p>
      {check.status === 'missing' && (
        <div role="note" className="warning-message">
          <p>
            <strong>{t('home.aiNotice.title')}</strong> {t('home.aiNotice.text')}
          </p>
          <Link to="/settings">{t('home.aiNotice.link')}</Link>
        </div>
      )}
      {check.status === 'error' && <ErrorMessage error={check.error} />}
      {listsError !== null && <ErrorMessage error={listsError} />}
      <h2>{t('home.learnings.title')}</h2>
      {lists && (
        <ul className="card-grid home-grid">
          {learnings.length === 0 ? (
            <li className="card home-card">
              <p>{t('home.learnings.empty')}</p>
              <Link to="/new" className="button button--primary home-card__action">
                {t('home.newLearning')}
              </Link>
            </li>
          ) : (
            learnings.map((learning) => <LearningCard key={learning.id} learning={learning} />)
          )}
          {lists.repos.length > 0 && (
            <li className="card home-card">
              <h3>{t('home.repos.title')}</h3>
              <ul className="home-repos">
                {lists.repos.map((repo) => (
                  <li key={repo.id}>
                    <Link to={`/repos/${repo.id}`} className="home-repos__link">
                      <span className="home-repos__name">{repo.name}</span>
                      <span className={repo.permissionGrantedAt !== null ? 'chip chip--granted' : 'chip chip--neutral'}>
                        {repo.permissionGrantedAt !== null ? t('home.repos.granted') : t('home.repos.notGranted')}
                      </span>
                    </Link>
                  </li>
                ))}
              </ul>
            </li>
          )}
        </ul>
      )}
    </section>
  )
}

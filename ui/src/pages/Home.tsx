import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { useApi } from '../api/ApiContext'
import { useAppState } from '../appState'
import ErrorMessage from '../components/ErrorMessage'

/** Resultado de comprobar si el proveedor guardado tiene la key que necesita. */
type KeyCheck = { status: 'pending' } | { status: 'ok' } | { status: 'missing' } | { status: 'error'; error: unknown }

export default function Home() {
  const { t } = useTranslation()
  const api = useApi()
  const { settings } = useAppState()
  const provider = settings.ai.provider
  const [check, setCheck] = useState<KeyCheck>({ status: 'pending' })

  useEffect(() => {
    if (provider === 'ollama') {
      setCheck({ status: 'ok' })
      return
    }
    let cancelled = false
    setCheck({ status: 'pending' })
    api.hasApiKey(provider).then(
      (has) => {
        if (!cancelled) setCheck({ status: has ? 'ok' : 'missing' })
      },
      (error: unknown) => {
        if (!cancelled) setCheck({ status: 'error', error })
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
      <h2>{t('home.learnings.title')}</h2>
      <p>{t('home.learnings.empty')}</p>
      <p>
        <Link to="/settings">{t('home.settingsLink')}</Link>
      </p>
    </section>
  )
}

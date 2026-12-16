import { useId, useState, type FormEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { toast } from 'sonner'
import { useApi } from '../api/ApiContext'
import type { AppSettings, UiLanguage } from '../api/types'
import { useAppState } from '../appState'
import AiSetupForm from '../components/AiSetupForm'
import { useBreadcrumbs } from '../components/breadcrumbsContext'
import ErrorMessage from '../components/ErrorMessage'
import ExercisesSettings from '../components/ExercisesSettings'
import ProfileForm from '../components/ProfileForm'

const LANGUAGES: UiLanguage[] = ['es', 'en']

/** `id` de la sección de ejercicios: a ella lleva "Ver cómo arreglarlo" de Docker. */
const EXERCISES_SECTION = 'settings-exercises'

/** Ajustes: idioma, perfil, IA y ejercicios. Cada sección se guarda por separado y lo confirma con una notificación. */
export default function Settings() {
  const { t, i18n } = useTranslation()
  const { profile } = useAppState()
  useBreadcrumbs([{ label: t('nav.settings') }])

  return (
    <section>
      <h1>{t('settings.title')}</h1>

      {/* En ventana ancha, dos columnas (el orden de lectura sigue siendo el de aquí). */}
      <div className="settings-page__panels">
        <section className="panel" aria-labelledby="settings-language">
          <h2 id="settings-language">{t('settings.language.title')}</h2>
          <LanguageForm
            // El aviso sale ya en el idioma recién elegido, que `t` aún no refleja.
            onSaved={(lng) => toast.success(i18n.t('settings.saved.language', { lng }))}
          />
        </section>

        <section className="panel" aria-labelledby="settings-profile">
          <h2 id="settings-profile">{t('settings.profile.title')}</h2>
          <ProfileForm initial={profile} onSaved={() => toast.success(t('settings.saved.profile'))} />
        </section>

        <section className="panel" aria-labelledby="settings-ai">
          <h2 id="settings-ai">{t('settings.ai.title')}</h2>
          <AiSetupForm allowDeleteKey onDone={() => toast.success(t('settings.saved.ai'))} />
        </section>

        <section className="panel" id={EXERCISES_SECTION} aria-labelledby={`${EXERCISES_SECTION}-title`}>
          <h2 id={`${EXERCISES_SECTION}-title`}>{t('settings.exercises.title')}</h2>
          <ExercisesSettings />
        </section>
      </div>

      {import.meta.env.DEV && (
        <p className="hint">
          <Link to="/estilo">Guía de estilo (solo en desarrollo)</Link>
        </p>
      )}
    </section>
  )
}

/** Idioma de la interfaz y del contenido. El cambio se aplica al guardar. */
function LanguageForm({ onSaved }: { onSaved(uiLanguage: UiLanguage): void }) {
  const { t } = useTranslation()
  const api = useApi()
  const { settings, setSettings } = useAppState()
  const id = useId()
  const [uiLanguage, setUiLanguage] = useState(settings.uiLanguage)
  const [contentLanguage, setContentLanguage] = useState(settings.contentLanguage)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<unknown>(null)

  async function handleSubmit(event: FormEvent) {
    event.preventDefault()
    setSaving(true)
    setError(null)
    try {
      const next: AppSettings = { ...settings, uiLanguage, contentLanguage }
      await api.saveSettings(next)
      setSettings(next)
      onSaved(uiLanguage)
    } catch (e) {
      setError(e)
    } finally {
      setSaving(false)
    }
  }

  const uiId = `${id}-ui`
  const contentId = `${id}-content`

  return (
    <form onSubmit={handleSubmit}>
      <div className="field">
        <label htmlFor={uiId}>{t('settings.language.ui')}</label>
        <select
          id={uiId}
          value={uiLanguage}
          disabled={saving}
          onChange={(e) => setUiLanguage(e.target.value as UiLanguage)}
        >
          {LANGUAGES.map((l) => (
            <option key={l} value={l}>
              {t(`settings.language.names.${l}`)}
            </option>
          ))}
        </select>
      </div>
      <div className="field">
        <label htmlFor={contentId}>{t('settings.language.content')}</label>
        <select
          id={contentId}
          value={contentLanguage ?? ''}
          disabled={saving}
          onChange={(e) =>
            setContentLanguage(e.target.value === '' ? null : (e.target.value as UiLanguage))
          }
        >
          <option value="">{t('settings.language.sameAsUi')}</option>
          {LANGUAGES.map((l) => (
            <option key={l} value={l}>
              {t(`settings.language.names.${l}`)}
            </option>
          ))}
        </select>
      </div>
      {error !== null && <ErrorMessage error={error} />}
      <div className="actions">
        <button type="submit" className="button--primary" disabled={saving}>
          {t('settings.language.save')}
        </button>
      </div>
    </form>
  )
}

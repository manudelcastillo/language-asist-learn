import { useId, useState, type FormEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { useApi } from '../api/ApiContext'
import type { AppSettings, UiLanguage } from '../api/types'
import { useAppState } from '../appState'
import AiSetupForm from '../components/AiSetupForm'
import ErrorMessage from '../components/ErrorMessage'
import ProfileForm from '../components/ProfileForm'

const LANGUAGES: UiLanguage[] = ['es', 'en']

type Section = 'language' | 'profile' | 'ai'

/** Ajustes: idioma, perfil e IA. Cada sección se guarda por separado. */
export default function Settings() {
  const { t } = useTranslation()
  const { profile } = useAppState()
  const [saved, setSaved] = useState<Section | null>(null)
  /** Al volver a editar una sección, su aviso de "Guardado" ya no vale. */
  const edited = (section: Section) => () =>
    setSaved((current) => (current === section ? null : current))

  const savedNotice = (section: Section) =>
    saved === section && (
      <p role="status" className="success-message">
        {t('settings.saved')}
      </p>
    )

  return (
    <section>
      <h1>{t('settings.title')}</h1>

      <section aria-labelledby="settings-language">
        <h2 id="settings-language">{t('settings.language.title')}</h2>
        <LanguageForm onSaved={() => setSaved('language')} onEdit={edited('language')} />
        {savedNotice('language')}
      </section>

      <section aria-labelledby="settings-profile">
        <h2 id="settings-profile">{t('settings.profile.title')}</h2>
        <ProfileForm
          initial={profile}
          onSaved={() => setSaved('profile')}
          onEdit={edited('profile')}
        />
        {savedNotice('profile')}
      </section>

      <section aria-labelledby="settings-ai">
        <h2 id="settings-ai">{t('settings.ai.title')}</h2>
        <AiSetupForm allowDeleteKey onDone={() => setSaved('ai')} onEdit={edited('ai')} />
        {savedNotice('ai')}
      </section>
    </section>
  )
}

/** Idioma de la interfaz y del contenido. El cambio se aplica al guardar. */
function LanguageForm({ onSaved, onEdit }: { onSaved(): void; onEdit(): void }) {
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
      onSaved()
    } catch (e) {
      setError(e)
    } finally {
      setSaving(false)
    }
  }

  const uiId = `${id}-ui`
  const contentId = `${id}-content`

  return (
    <form onSubmit={handleSubmit} onChange={onEdit}>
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

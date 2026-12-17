import { ICON } from './icon'
import { FolderOpen } from 'lucide-react'
import { useEffect, useId, useState, type FormEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'
import { useApi } from '../api/ApiContext'
import type { ImagesUsage } from '../api/types'
import { useAppState } from '../appState'
import ConfirmButton from './ConfirmButton'
import DockerGate from './DockerGate'
import ErrorMessage from './ErrorMessage'
import { formatBytes } from './formatBytes'

/** Contenido de la sección "Ejercicios" de Ajustes: carpeta de trabajo, Docker y entornos. */
export default function ExercisesSettings() {
  const { t } = useTranslation()
  return (
    <>
      <WorkspaceForm />
      <DockerGate>
        {(docker) =>
          docker.report?.state === 'ready' && (
            <p className="hint" role="status">
              {t('settings.exercises.dockerReady', { version: docker.report.version })}
            </p>
          )
        }
      </DockerGate>
      <EnvironmentsUsage />
    </>
  )
}

/** Carpeta donde se crean los ejercicios. Guardar no mueve lo ya creado. */
function WorkspaceForm() {
  const { t } = useTranslation()
  const api = useApi()
  const { settings, setSettings } = useAppState()
  const inputId = useId()
  const [value, setValue] = useState(settings.workspaceDir ?? '')
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<unknown>(null)

  async function pick() {
    setError(null)
    try {
      const folder = await api.pickFolder()
      if (folder !== null) setValue(folder)
    } catch (e) {
      setError(e)
    }
  }

  async function handleSubmit(event: FormEvent) {
    event.preventDefault()
    setSaving(true)
    setError(null)
    try {
      const trimmed = value.trim()
      const next = { ...settings, workspaceDir: trimmed === '' ? null : trimmed }
      await api.saveSettings(next)
      setValue(trimmed)
      setSettings(next)
      toast.success(t('settings.saved.exercises'))
    } catch (e) {
      setError(e)
    } finally {
      setSaving(false)
    }
  }

  return (
    <form onSubmit={(e) => void handleSubmit(e)}>
      <h3>{t('settings.exercises.folder.title')}</h3>
      <p>
        {t('settings.exercises.folder.current', {
          path: settings.workspaceDir ?? t('settings.exercises.folder.default'),
        })}
      </p>
      <div className="field">
        <label htmlFor={inputId}>{t('settings.exercises.folder.label')}</label>
        <input
          id={inputId}
          type="text"
          value={value}
          disabled={saving}
          placeholder={t('settings.exercises.folder.default')}
          onChange={(e) => setValue(e.target.value)}
        />
        <p className="hint">{t('settings.exercises.folder.note')}</p>
      </div>
      {error !== null && <ErrorMessage error={error} />}
      <div className="actions">
        <button type="button" disabled={saving} onClick={() => void pick()}>
          <FolderOpen {...ICON} />
          {t('settings.exercises.folder.pick')}
        </button>
        <button type="submit" className="button--primary" disabled={saving}>
          {t('settings.exercises.folder.save')}
        </button>
      </div>
    </form>
  )
}

/** Imágenes de Docker de los entornos: cuántas hay, lo que ocupan y "Borrar entornos". */
function EnvironmentsUsage() {
  const { t, i18n } = useTranslation()
  const api = useApi()
  const [usage, setUsage] = useState<ImagesUsage | null>(null)
  const [error, setError] = useState<unknown>(null)
  // Cada borrado lo sube para volver a leer el espacio que queda.
  const [reloads, setReloads] = useState(0)

  useEffect(() => {
    let cancelled = false
    api.envImagesUsage().then(
      (next) => {
        if (!cancelled) setUsage(next)
      },
      (e: unknown) => {
        if (!cancelled) setError(e)
      },
    )
    return () => {
      cancelled = true
    }
  }, [api, reloads])

  async function remove() {
    setError(null)
    try {
      const count = await api.removeEnvImages()
      toast.success(t('settings.exercises.env.removed', { count }))
      setReloads((n) => n + 1)
    } catch (e) {
      setError(e)
    }
  }

  return (
    <div>
      <h3>{t('settings.exercises.env.title')}</h3>
      <p>
        {usage
          ? t('settings.exercises.env.usage', {
              count: usage.count,
              size: formatBytes(usage.bytes, i18n.language),
            })
          : t('settings.exercises.env.loading')}
      </p>
      {error !== null && <ErrorMessage error={error} />}
      <div className="actions">
        <ConfirmButton
          label={t('settings.exercises.env.remove')}
          message={t('settings.exercises.env.removeConfirm')}
          onConfirm={() => void remove()}
        />
      </div>
    </div>
  )
}

import { useEffect, useId, useState, type FormEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { useApi } from '../api/ApiContext'
import { AppError } from '../api/client'
import type { AiSettings, AppSettings, ConnectionReport, ModelInfo, ProviderKind } from '../api/types'
import { useAppState } from '../appState'
import ErrorMessage from './ErrorMessage'

const PROVIDERS: ProviderKind[] = ['anthropic', 'openai', 'ollama']

/** Modelo por defecto de cada proveedor (`ProviderKind::default_model` del core). */
const DEFAULT_MODEL: Record<ProviderKind, string | null> = {
  anthropic: 'claude-opus-5-5',
  openai: null,
  ollama: null,
}

const BASE_URL_FIELD = {
  anthropic: 'anthropicBaseUrl',
  openai: 'openaiBaseUrl',
  ollama: 'ollamaBaseUrl',
} as const satisfies Record<ProviderKind, keyof AiSettings>

type BaseUrls = Pick<AiSettings, (typeof BASE_URL_FIELD)[ProviderKind]>

const needsApiKey = (provider: ProviderKind) => provider !== 'ollama'

interface Props {
  /** Se llama tras guardar la key (si se escribió) y los ajustes. */
  onDone(): void
  /** Muestra "Borrar API key" cuando hay una key guardada (p. ej. en Ajustes). */
  allowDeleteKey?: boolean
  /** Avisa cuando empieza o termina una petición (p. ej. para deshabilitar otros botones). */
  onBusyChange?(busy: boolean): void
  /** Se llama cuando el usuario cambia cualquier campo. */
  onEdit?(): void
}

/**
 * Configuración del proveedor de IA. Parte de los ajustes actuales. La API
 * key solo va al llavero (`setApiKey`): nunca se guarda en los ajustes.
 */
export default function AiSetupForm({
  onDone,
  allowDeleteKey = false,
  onBusyChange,
  onEdit,
}: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const { settings, setSettings } = useAppState()
  const id = useId()

  const [provider, setProvider] = useState(settings.ai.provider)
  const [model, setModel] = useState(settings.ai.model ?? DEFAULT_MODEL[settings.ai.provider])
  const [baseUrls, setBaseUrls] = useState<BaseUrls>({
    anthropicBaseUrl: settings.ai.anthropicBaseUrl,
    openaiBaseUrl: settings.ai.openaiBaseUrl,
    ollamaBaseUrl: settings.ai.ollamaBaseUrl,
  })
  const [apiKey, setApiKey] = useState('')
  /** `null` mientras se consulta (o con Ollama). */
  const [hasApiKey, setHasApiKey] = useState<boolean | null>(null)
  const [models, setModels] = useState<ModelInfo[] | null>(null)
  const [report, setReport] = useState<ConnectionReport | null>(null)
  /** Hay una petición en curso: se deshabilitan las acciones y el proveedor. */
  const [busy, setBusyState] = useState(false)
  const [error, setError] = useState<unknown>(null)

  function setBusy(next: boolean) {
    setBusyState(next)
    onBusyChange?.(next)
  }

  useEffect(() => {
    if (!needsApiKey(provider)) return
    let cancelled = false
    api.hasApiKey(provider).then(
      (has) => {
        if (!cancelled) setHasApiKey(has)
      },
      (e: unknown) => {
        if (!cancelled) setError(e)
      },
    )
    return () => {
      cancelled = true
    }
  }, [api, provider])

  function changeProvider(next: ProviderKind) {
    setProvider(next)
    setModel(DEFAULT_MODEL[next])
    setModels(null)
    setReport(null)
    setApiKey('')
    setHasApiKey(null)
    setError(null)
  }

  /**
   * Ajustes de IA tal como están en el formulario (sin guardar). Valida la
   * URL base del proveedor elegido antes de usarlos.
   */
  function formAi(): AiSettings {
    const baseUrl = baseUrls[BASE_URL_FIELD[provider]].trim()
    if (baseUrl === '') {
      throw new AppError('invalidInput', t('aiSetup.errors.emptyBaseUrl'))
    }
    if (!/^https?:\/\//i.test(baseUrl)) {
      throw new AppError('invalidInput', t('aiSetup.errors.invalidBaseUrl'))
    }
    return {
      provider,
      model,
      anthropicBaseUrl: baseUrls.anthropicBaseUrl.trim(),
      openaiBaseUrl: baseUrls.openaiBaseUrl.trim(),
      ollamaBaseUrl: baseUrls.ollamaBaseUrl.trim(),
    }
  }

  /** La key escrita, si hay; si no, el core usa la del llavero. */
  function typedKey(): string | undefined {
    return needsApiKey(provider) && apiKey.trim() !== '' ? apiKey : undefined
  }

  /**
   * Lo único que guarda: primero la key escrita (si la hay) y luego los
   * ajustes. Si la key falla, no se tocan los ajustes.
   */
  async function persist(): Promise<void> {
    // Antes de tocar el llavero: si la URL no vale, no se guarda nada.
    const ai = formAi()
    const key = typedKey()
    if (key !== undefined) {
      await api.setApiKey(provider, key)
      setApiKey('')
      setHasApiKey(true)
    }
    const next: AppSettings = { ...settings, ai }
    await api.saveSettings(next)
    setSettings(next)
  }

  /** Ejecuta `task`; los errores van a `ErrorMessage`. */
  async function run(task: () => Promise<void>) {
    setBusy(true)
    setError(null)
    try {
      await task()
    } catch (e) {
      setError(e)
    } finally {
      setBusy(false)
    }
  }

  // No guarda nada: usa los valores del formulario y la key escrita. El
  // modelo elegido (con Anthropic, el por defecto) sigue seleccionado.
  const loadModels = () =>
    run(async () => {
      setModels(await api.listModels(formAi(), typedKey()))
    })

  async function deleteKey() {
    setBusy(true)
    setError(null)
    try {
      await api.deleteApiKey(provider)
      setHasApiKey(false)
      // El resultado de la prueba ya no refleja la configuración.
      setReport(null)
    } catch (e) {
      setError(e)
    } finally {
      setBusy(false)
    }
  }

  const testConnection = () => {
    setReport(null)
    return run(async () => {
      setReport(await api.testConnection(formAi(), typedKey()))
    })
  }

  function handleSubmit(event: FormEvent) {
    event.preventDefault()
    void run(async () => {
      await persist()
      onDone()
    })
  }

  const urlField = BASE_URL_FIELD[provider]
  const modelOptions = modelOptionsFor(models, model)
  const providerId = `${id}-provider`
  const keyId = `${id}-key`
  const keyHintId = `${id}-key-hint`
  const urlId = `${id}-url`
  const modelId = `${id}-model`

  const urlInput = (
    <div className="field">
      <label htmlFor={urlId}>{t('aiSetup.baseUrl')}</label>
      <input
        id={urlId}
        type="url"
        value={baseUrls[urlField]}
        disabled={busy}
        onChange={(e) => setBaseUrls((current) => ({ ...current, [urlField]: e.target.value }))}
      />
    </div>
  )

  return (
    <form onSubmit={handleSubmit} onChange={() => onEdit?.()} noValidate>
      <div className="field">
        <label htmlFor={providerId}>{t('aiSetup.provider')}</label>
        <select
          id={providerId}
          value={provider}
          disabled={busy}
          onChange={(e) => changeProvider(e.target.value as ProviderKind)}
        >
          {PROVIDERS.map((p) => (
            <option key={p} value={p}>
              {t(`aiSetup.providers.${p}`)}
            </option>
          ))}
        </select>
      </div>

      {needsApiKey(provider) && (
        <div className="field">
          <label htmlFor={keyId}>{t('aiSetup.apiKey')}</label>
          <input
            id={keyId}
            type="password"
            autoComplete="off"
            value={apiKey}
            disabled={busy}
            aria-describedby={keyHintId}
            onChange={(e) => setApiKey(e.target.value)}
          />
          <span id={keyHintId} className="hint">
            {hasApiKey === true && t('aiSetup.apiKeySaved')}
            {hasApiKey === false && t('aiSetup.apiKeyMissing')}
          </span>
        </div>
      )}

      {provider === 'anthropic' ? (
        <details>
          <summary>{t('aiSetup.advanced')}</summary>
          {urlInput}
        </details>
      ) : (
        urlInput
      )}

      <div className="field">
        <label htmlFor={modelId}>{t('aiSetup.model')}</label>
        <select
          id={modelId}
          value={model ?? ''}
          disabled={busy}
          onChange={(e) => {
            setModel(e.target.value === '' ? null : e.target.value)
            setReport(null)
          }}
        >
          {model === null && <option value="">{t('aiSetup.chooseModel')}</option>}
          {modelOptions.map((m) => (
            <option key={m.id} value={m.id}>
              {m.displayName ?? m.id}
            </option>
          ))}
        </select>
        {models?.length === 0 && <span className="hint">{t('aiSetup.noModels')}</span>}
      </div>

      <div className="actions">
        <button type="button" disabled={busy} onClick={() => void loadModels()}>
          {t('aiSetup.loadModels')}
        </button>
        <button type="button" disabled={busy} onClick={() => void testConnection()}>
          {t('aiSetup.testConnection')}
        </button>
        {allowDeleteKey && needsApiKey(provider) && hasApiKey === true && (
          <button type="button" disabled={busy} onClick={() => void deleteKey()}>
            {t('aiSetup.deleteKey')}
          </button>
        )}
      </div>

      {report && (
        <p role="status" className={report.modelFound ? 'success-message' : 'warning-message'}>
          {reportText(report)}
        </p>
      )}
      {error !== null && <ErrorMessage error={error} />}

      <div className="actions">
        <button type="submit" className="button--primary" disabled={busy}>
          {t('aiSetup.save')}
        </button>
      </div>
    </form>
  )

  function reportText(r: ConnectionReport): string {
    if (r.modelFound) return t('aiSetup.testOk', { count: r.modelsCount })
    const effective = model ?? DEFAULT_MODEL[provider]
    return effective === null
      ? t('aiSetup.testNoModel')
      : t('aiSetup.testModelMissing', { model: effective })
  }
}

/**
 * Opciones del selector: los modelos cargados y, si el elegido no está entre
 * ellos (o aún no se han cargado), también el elegido.
 */
function modelOptionsFor(models: ModelInfo[] | null, selected: string | null): ModelInfo[] {
  const list = models ?? []
  if (selected === null || list.some((m) => m.id === selected)) return list
  return [{ id: selected, displayName: null }, ...list]
}

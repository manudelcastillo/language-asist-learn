import { useTranslation } from 'react-i18next'
import { AppError } from '../api/client'
import type { ErrorKind } from '../api/types'
import { errorTitle } from './errorText'

/**
 * Kinds cuyo texto traducido ya lo dice todo: el `message` del core (en
 * español) no añade nada y no se muestra.
 */
const SELF_EXPLANATORY: ReadonlySet<string> = new Set<ErrorKind>([
  'ai.auth',
  'missingApiKey',
  'secretStoreUnavailable',
  'ai.refusal',
  'ai.timeout',
  'ai.rateLimited',
  'notFound',
  'cancelled',
  'ai.toolsUnsupported',
  'ai.truncated',
])

/**
 * Muestra un error: el texto traducido de su `kind` (`errors.<kind>`, o
 * `errors.generic` si no se conoce) y, si aporta información, el `message`
 * como detalle.
 */
export default function ErrorMessage({ error }: { error: unknown }) {
  const { t } = useTranslation()
  const { kind, message } = AppError.from(error)
  const title = errorTitle(t, kind)
  return (
    <div role="alert" className="error-message">
      <p className="error-message__title">{title}</p>
      {message && !SELF_EXPLANATORY.has(kind) && <p className="error-message__detail">{message}</p>}
    </div>
  )
}

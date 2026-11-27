import { useTranslation } from 'react-i18next'
import { AppError } from '../api/client'
import { ERROR_KINDS, type ErrorKind } from '../api/types'

function isKnownKind(kind: string): kind is ErrorKind {
  return (ERROR_KINDS as readonly string[]).includes(kind)
}

/**
 * Muestra un error: el texto traducido de su `kind` (`errors.<kind>`, o
 * `errors.generic` si no se conoce) y el `message` como detalle.
 */
export default function ErrorMessage({ error }: { error: unknown }) {
  const { t } = useTranslation()
  const { kind, message } = AppError.from(error)
  const title = isKnownKind(kind) ? t(`errors.${kind}`) : t('errors.generic')
  return (
    <div role="alert" className="error-message">
      <p className="error-message__title">{title}</p>
      {message && <p className="error-message__detail">{message}</p>}
    </div>
  )
}

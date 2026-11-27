import { useTranslation } from 'react-i18next'
import { useScrolledFar } from './useScrolledFar'

/**
 * Botón flotante, abajo a la derecha, para volver al principio de la zona
 * que se está leyendo. Solo aparece cuando está bastante desplazada.
 */
export default function ScrollToTop() {
  const { t } = useTranslation()
  const { far, scrollToTop } = useScrolledFar()
  if (!far) return null

  return (
    <button
      type="button"
      className="scroll-to-top"
      aria-label={t('app.scrollToTop')}
      title={t('app.scrollToTop')}
      onClick={scrollToTop}
    >
      <svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true">
        <path
          d="M8 13V3.5M3.5 8 8 3.5 12.5 8"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.75"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
    </button>
  )
}

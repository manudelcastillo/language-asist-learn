import { ArrowUp } from 'lucide-react'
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
      <ArrowUp size={18} strokeWidth={1.5} aria-hidden="true" />
    </button>
  )
}

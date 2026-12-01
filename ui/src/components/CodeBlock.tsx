import { useEffect, useRef, useState, type ComponentPropsWithoutRef } from 'react'
import { useTranslation } from 'react-i18next'

/** Cuánto dura a la vista la marca de "copiado". */
export const COPIED_FEEDBACK_MS = 2000

/**
 * Un bloque de código del Markdown con su botón de copiar: tenue hasta que
 * se pasa el ratón o recibe el foco, y con una marca durante un momento
 * cuando el contenido ya está en el portapapeles.
 */
export default function CodeBlock(props: ComponentPropsWithoutRef<'pre'>) {
  const { t } = useTranslation()
  const preRef = useRef<HTMLPreElement>(null)
  const [copied, setCopied] = useState(false)

  useEffect(() => {
    if (!copied) return
    const timer = window.setTimeout(() => setCopied(false), COPIED_FEEDBACK_MS)
    return () => window.clearTimeout(timer)
  }, [copied])

  async function copy() {
    // Sin API del portapapeles (o sin permiso) no se marca nada: el código
    // se puede seleccionar y copiar a mano.
    if (!navigator.clipboard) return
    try {
      await navigator.clipboard.writeText(preRef.current?.textContent ?? '')
      setCopied(true)
    } catch {
      // Igual que sin API.
    }
  }

  return (
    <div className="markdown__code">
      <pre ref={preRef} {...props} />
      <button
        type="button"
        className={`markdown__copy${copied ? ' markdown__copy--copied' : ''}`}
        aria-label={copied ? t('code.copied') : t('code.copy')}
        title={copied ? t('code.copied') : t('code.copy')}
        onClick={() => void copy()}
      >
        <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
          {copied ? (
            <path d="M5 12.5l4.5 4.5L19 7.5" />
          ) : (
            <>
              <rect x="9" y="9" width="11" height="11" rx="2" />
              <path d="M15 9V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h3" />
            </>
          )}
        </svg>
      </button>
      {/* Para lectores de pantalla: el cambio de icono no se anuncia solo. */}
      <span className="visually-hidden" role="status">
        {copied ? t('code.copied') : ''}
      </span>
    </div>
  )
}

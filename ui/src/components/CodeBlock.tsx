import { Check, Copy } from 'lucide-react'
import { isValidElement, useEffect, useRef, useState, type ComponentPropsWithoutRef, type CSSProperties, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { codeLanguage, languageColors } from './codeLanguage'

/** Cuánto dura a la vista la marca de "copiado". */
export const COPIED_FEEDBACK_MS = 2000

/** La clase del `<code>` que va dentro del `<pre>`, donde el Markdown deja el lenguaje. */
function codeClassName(children: ReactNode): string | undefined {
  const code = Array.isArray(children) ? children.find(isValidElement) : children
  if (!isValidElement<{ className?: string }>(code)) return undefined
  return code.props.className
}

/**
 * Un bloque de código del Markdown con el nombre de su lenguaje montado
 * sobre el borde superior y su botón de copiar: tenue hasta que
 * se pasa el ratón o recibe el foco, y con una marca durante un momento
 * cuando el contenido ya está en el portapapeles.
 */
export default function CodeBlock(props: ComponentPropsWithoutRef<'pre'>) {
  const { t } = useTranslation()
  const preRef = useRef<HTMLPreElement>(null)
  const [copied, setCopied] = useState(false)
  const language = codeLanguage(codeClassName(props.children))
  const colors = language ? languageColors(language) : null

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
    <div className={`markdown__code${language ? ' markdown__code--labelled' : ''}`}>
      {language && (
        <span
          className={`markdown__language${colors ? ' markdown__language--colored' : ''}`}
          style={
            colors
              ? ({ '--language-bg': colors.background, '--language-text': colors.text } as CSSProperties)
              : undefined
          }
        >
          {language}
        </span>
      )}
      <pre ref={preRef} {...props} />
      <button
        type="button"
        className={`markdown__copy${copied ? ' markdown__copy--copied' : ''}`}
        aria-label={copied ? t('code.copied') : t('code.copy')}
        title={copied ? t('code.copied') : t('code.copy')}
        onClick={() => void copy()}
      >
        {copied ? <Check size={16} strokeWidth={1.5} aria-hidden="true" /> : <Copy size={16} strokeWidth={1.5} aria-hidden="true" />}
      </button>
      {/* Para lectores de pantalla: el cambio de icono no se anuncia solo. */}
      <span className="visually-hidden" role="status">
        {copied ? t('code.copied') : ''}
      </span>
    </div>
  )
}

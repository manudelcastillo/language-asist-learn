import { useId, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useApi } from '../api/ApiContext'
import { AppError } from '../api/client'
import type { LearningDetail, Section, UiLanguage } from '../api/types'
import type { SectionGeneration } from '../pages/useSectionGeneration'
import ConfirmButton from './ConfirmButton'
import ErrorMessage from './ErrorMessage'
import Markdown from './Markdown'
import OperationProgress from './OperationProgress'
import StreamingMarkdown from './StreamingMarkdown'

/** La página lleva h1 (plan) y h2 (sección): un `#` del contenido sale como h3. */
const CONTENT_HEADING_OFFSET = 2

interface Props {
  section: Section
  total: number
  /** Idioma del contenido generado. */
  language: UiLanguage
  generation: SectionGeneration
  /** No se puede generar (se explora el repo o se regenera el plan). */
  generationLocked: boolean
  /** No se puede cambiar nada (se regenera el plan). */
  locked: boolean
  /** El detalle guardado tras marcar la sección. */
  onChange(detail: LearningDetail): void
  /** Elegir la siguiente sección, si la hay. */
  onNext?: () => void
}

/**
 * La sección elegida: título, objetivo y contenido. Mientras se genera,
 * el Markdown llega por partes con su indicador y Cancelar; al regenerar,
 * el contenido anterior se ve atenuado hasta que llega el nuevo texto.
 */
export default function SectionContent({
  section,
  total,
  language,
  generation,
  generationLocked,
  locked,
  onChange,
  onNext,
}: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const titleId = useId()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>(null)
  const { operation, stream, startError, starting } = generation
  const running = operation?.status === 'running'
  const failed = operation?.status === 'failed' || startError !== null
  const cancelled = operation?.status === 'cancelled' && startError === null
  const hasContent = section.content !== null
  const generating = running || starting

  function toggleDone() {
    setBusy(true)
    setError(null)
    api.setSectionDone(section.id, !section.done).then(
      (detail) => {
        setBusy(false)
        onChange(detail)
      },
      (e: unknown) => {
        setBusy(false)
        setError(e)
      },
    )
  }

  let body = null
  if (running && stream !== '') {
    body = <StreamingMarkdown source={stream} headingOffset={CONTENT_HEADING_OFFSET} />
  } else if (section.content !== null) {
    body = (
      <div className={running ? 'section-content__stale' : undefined}>
        <Markdown source={section.content} headingOffset={CONTENT_HEADING_OFFSET} />
      </div>
    )
  } else if (running || starting) {
    body = (
      <p className="hint" role="status">
        {t('learning.section.generating')}
      </p>
    )
  }

  return (
    <article className="section-content" aria-labelledby={titleId}>
      <header className="section-content__header">
        <p className="hint">
          {t('learning.section.position', { position: section.position, total })}
        </p>
        <h2 id={titleId}>{section.title}</h2>
        <p className="section-content__goal">
          <strong>{t('learning.section.goal')}:</strong> {section.goal}
        </p>
      </header>

      {running && (
        <>
          {hasContent && stream === '' && (
            <p className="hint" role="status">
              {t('learning.section.regenerating')}
            </p>
          )}
          <OperationProgress
            operation={operation}
            onCancel={() => {
              api.cancelOperation(operation.id).catch((e: unknown) => setError(e))
            }}
          />
        </>
      )}
      {operation?.status === 'failed' && operation.error && (
        <ErrorMessage error={new AppError(operation.error.kind, operation.error.message)} />
      )}
      {startError !== null && <ErrorMessage error={startError} />}
      {cancelled && (
        <p role="note" className="hint">
          {t('learning.section.cancelled')}
        </p>
      )}
      {!running && !hasContent && (failed || cancelled) && (
        <div className="actions">
          <button
            type="button"
            className="button--primary"
            disabled={generationLocked || starting}
            onClick={generation.start}
          >
            {failed ? t('learning.section.retry') : t('learning.section.generate')}
          </button>
        </div>
      )}

      {body && (
        <div className="section-content__body" lang={language}>
          {body}
        </div>
      )}

      {error !== null && <ErrorMessage error={error} />}
      <div className="actions section-content__actions">
        {/* Sin contenido no hay nada que dar por hecho; desmarcar sí se puede siempre. */}
        <button
          type="button"
          disabled={locked || busy || generating || (!hasContent && !section.done)}
          aria-busy={generating}
          onClick={toggleDone}
        >
          {generating && <span className="spinner" aria-hidden="true" />}
          {generating
            ? t('learning.section.generating')
            : section.done
              ? t('learning.section.markPending')
              : t('learning.section.markDone')}
        </button>
        {hasContent && (
          <ConfirmButton
            label={t('learning.section.regenerate')}
            message={t('learning.section.regenerateConfirm')}
            disabled={generationLocked || running || starting}
            onConfirm={generation.start}
          />
        )}
        {onNext && (
          <button type="button" className="button--primary" onClick={onNext}>
            {t('learning.section.next')}
          </button>
        )}
      </div>
    </article>
  )
}

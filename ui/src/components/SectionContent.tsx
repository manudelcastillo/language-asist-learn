import { ICON } from './icon'
import { ArrowRight, Check, RefreshCw, Undo2 } from 'lucide-react'
import { useId, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { useApi } from '../api/ApiContext'
import { AppError } from '../api/client'
import type { LearningDetail, Section, UiLanguage } from '../api/types'
import { useToggleDone } from '../pages/learning/useToggleDone'
import type { SectionGeneration } from '../pages/useSectionGeneration'
import ConfirmButton from './ConfirmButton'
import ErrorMessage from './ErrorMessage'
import InlineCode from './InlineCode'
import Markdown from './Markdown'
import OperationProgress from './OperationProgress'
import { readingMinutes } from './readingMinutes'
import StreamingMarkdown from './StreamingMarkdown'
import StruggleButton from './StruggleButton'
import StableLabel from './StableLabel'

/** El título de la sección es el h1: un `#` del contenido sale como h2. */
const CONTENT_HEADING_OFFSET = 1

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
  /** Ruta de la práctica de esta sección. */
  practicePath: string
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
  practicePath,
}: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const titleId = useId()
  const toggleDone = useToggleDone(section, onChange)
  // Error al cancelar la generación.
  const [error, setError] = useState<unknown>(null)
  const { operation, stream, startError, starting } = generation
  const running = operation?.status === 'running'
  const failed = operation?.status === 'failed' || startError !== null
  const cancelled = operation?.status === 'cancelled' && startError === null
  const hasContent = section.content !== null
  const generating = running || starting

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
        <p className="eyebrow">
          {section.content === null
            ? t('learning.section.position', { position: section.position, total })
            : t('learning.section.positionWithTime', {
                position: section.position,
                total,
                minutes: readingMinutes(section.content),
              })}
        </p>
        <h1 id={titleId}>
          <InlineCode text={section.title} />
        </h1>
        <p className="section-content__goal">
          {/* La captura no rotula el objetivo: el rótulo queda para lectores de pantalla. */}
          <span className="visually-hidden">{t('learning.section.goal')}: </span>
          {section.goal}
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
      {toggleDone.error !== null && <ErrorMessage error={toggleDone.error} />}
      <div className="actions section-content__actions">
        {hasContent && !generating && (
          <Link to={practicePath} className="button button--primary button--large">
            {t('learning.section.goPractice')}
            <ArrowRight {...ICON} />
          </Link>
        )}
        {/* Sin contenido no hay nada que dar por hecho; desmarcar sí se puede siempre. */}
        <button
          type="button"
          className="button--large"
          disabled={locked || toggleDone.busy || generating || (!hasContent && !section.done)}
          aria-busy={generating}
          onClick={toggleDone.toggle}
        >
          {generating ? <span className="spinner" aria-hidden="true" /> : section.done ? <Undo2 {...ICON} /> : <Check {...ICON} />}
          <StableLabel
            shown={t(section.done ? 'learning.section.markPending' : 'learning.section.markDone')}
            labels={[t('learning.section.markPending'), t('learning.section.markDone')]}
          />
          {generating && <span className="visually-hidden">{t('learning.section.generating')}</span>}
        </button>
        {hasContent && (
          <ConfirmButton
            className="button--quiet"
            icon={<RefreshCw {...ICON} />}
            label={t('learning.section.regenerate')}
            message={t('learning.section.regenerateConfirm')}
            disabled={generationLocked || running || starting}
            onConfirm={generation.start}
          />
        )}
        {hasContent && !generating && <StruggleButton section={section} />}
        {onNext && (
          <button type="button" onClick={onNext}>
            {t('learning.section.next')}
            <ArrowRight {...ICON} />
          </button>
        )}
      </div>
    </article>
  )
}

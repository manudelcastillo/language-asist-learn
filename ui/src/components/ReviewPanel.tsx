import { useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'
import { useApi } from '../api/ApiContext'
import type { ExerciseDetail } from '../api/types'
import { useTextStream } from '../operations'
import type { ExerciseAction } from '../pages/useExerciseAction'
import AiNoticeDialog from './AiNoticeDialog'
import ErrorMessage from './ErrorMessage'
import Markdown from './Markdown'
import StreamingMarkdown from './StreamingMarkdown'
import type { AiNotice } from './aiNotice'
import { formatDateTime } from './formatDate'

interface Props {
  exercise: ExerciseDetail
  /** La revisión (compartida con "Pedir revisión" de la salida). */
  review: ExerciseAction
  notice: AiNotice
  onRequest(): void
  onReload(): Promise<unknown>
}

/**
 * La última revisión guardada y "Pedir revisión"; mientras se genera, el
 * texto en streaming (con Cancelar) y la anterior atenuada, que sigue ahí si
 * la nueva falla. En los ejercicios `reviewOnly` con revisión, "Marcar como
 * superado".
 */
export default function ReviewPanel({ exercise, review, notice, onRequest, onReload }: Props) {
  const { t, i18n } = useTranslation()
  const api = useApi()
  const stream = useTextStream(review.running ? review.operation?.id : undefined)
  const [marking, setMarking] = useState(false)
  const markingRef = useRef(false)
  const [markError, setMarkError] = useState<unknown>(null)
  const saved = exercise.review
  const canMark = exercise.kind === 'reviewOnly' && exercise.status === 'ready' && saved !== null

  function markPassed() {
    if (markingRef.current) return
    markingRef.current = true
    setMarking(true)
    setMarkError(null)
    api.markExercisePassed(exercise.id).then(
      () => {
        toast.success(t('exercise.review.marked'))
        void onReload().finally(() => {
          markingRef.current = false
          setMarking(false)
        })
      },
      (error: unknown) => {
        markingRef.current = false
        setMarking(false)
        setMarkError(error)
      },
    )
  }

  return (
    <div className="review-panel">
      <div className="actions">
        <button
          type="button"
          className="button--primary"
          disabled={review.busy || !review.loaded || notice.asking}
          onClick={onRequest}
        >
          {review.busy && <span className="spinner" aria-hidden="true" />}
          {t('exercise.output.review')}
        </button>
        {review.running && (
          <button type="button" disabled={review.cancelling} onClick={review.cancel}>
            {t('operation.cancel')}
          </button>
        )}
        {canMark && (
          <button type="button" disabled={marking || review.busy} onClick={markPassed}>
            {t('exercise.review.markPassed')}
          </button>
        )}
      </div>
      <AiNoticeDialog notice={notice} />
      {review.unsaved.length > 0 && (
        <p role="alert" className="error-message">
          {t('exercise.unsaved', { files: review.unsaved.join(', ') })}
        </p>
      )}
      {review.error !== null && <ErrorMessage error={review.error} />}
      {markError !== null && <ErrorMessage error={markError} />}
      {review.running && (
        <div className="review-panel__new">
          {stream === '' ? (
            <p role="status" className="review-panel__thinking">
              <span className="spinner" aria-hidden="true" />
              {t('operation.running.review')}
            </p>
          ) : (
            <StreamingMarkdown source={stream} headingOffset={1} />
          )}
        </div>
      )}
      {saved !== null ? (
        <article className={review.running ? 'review-panel__saved review-panel__saved--stale' : 'review-panel__saved'}>
          <p className="hint">{t('exercise.review.date', { date: formatDateTime(saved.createdAt, i18n.language) })}</p>
          <Markdown source={saved.content} headingOffset={1} />
        </article>
      ) : (
        !review.running && <p className="hint">{t('exercise.review.empty')}</p>
      )}
    </div>
  )
}

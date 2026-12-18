import { useEffect, useRef, useState, type Ref } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { useApi } from '../api/ApiContext'
import type { QuizResult, QuizRound } from '../api/types'
import ErrorMessage from './ErrorMessage'
import InlineCode from './InlineCode'
import Markdown from './Markdown'
import ProgressBar from './ProgressBar'
import { notifyReviewChanged } from './reviewEvents'
import { Plus } from 'lucide-react'
import { ICON } from './icon'
import StableLabel from './StableLabel'

interface PlayerProps {
  round: QuizRound
  onFinished(result: QuizResult): void
  /** "Nueva ronda" (IA); sin él no se ofrece. */
  onNew?(): void
  proposing?: boolean
  /** Empieza jugando aunque la ronda ya tenga un intento (repetirla). */
  replay?: boolean
}

/**
 * Juega una ronda desde la pregunta 1 y, al acabar, guarda el intento y
 * enseña el resultado. Una ronda ya jugada se abre en su último resultado.
 */
export default function QuizRoundPlayer({ round, onFinished, onNew, proposing = false, replay = false }: PlayerProps) {
  const { t } = useTranslation()
  const api = useApi()
  const total = round.questions.length
  const [index, setIndex] = useState(0)
  const [answers, setAnswers] = useState<number[]>([])
  const [result, setResult] = useState<QuizResult | null>(
    round.lastAttempt && !replay ? { attempt: round.lastAttempt, suggested: [] } : null,
  )
  const [finishError, setFinishError] = useState<unknown>(null)
  const [finishing, setFinishing] = useState(false)
  const nextRef = useRef<HTMLButtonElement>(null)
  const cardRef = useRef<HTMLElement>(null)
  const resultRef = useRef<HTMLElement>(null)
  // El foco solo se mueve tras una acción del usuario, no al abrir la vista (salvo al repetir desde la lista).
  const acted = useRef(replay)

  const question = round.questions[index]
  const picked = answers[index] as number | undefined
  const answered = picked !== undefined
  const last = index === total - 1

  // El foco pasa a "Siguiente" al elegir.
  useEffect(() => {
    if (answered) nextRef.current?.focus()
  }, [answered, index])

  // Tras "Siguiente", "Ver resultado" o repetir, el botón pulsado desaparece: el foco va a la tarjeta que toca.
  useEffect(() => {
    if (acted.current) (result ? resultRef : cardRef).current?.focus()
  }, [index, result])

  async function finish() {
    if (finishing) return
    acted.current = true
    setFinishing(true)
    setFinishError(null)
    try {
      const done = await api.finishQuiz(round.id, answers)
      setResult(done)
      if (done.suggested.length > 0) notifyReviewChanged()
      onFinished(done)
    } catch (e) {
      setFinishError(e)
    } finally {
      setFinishing(false)
    }
  }

  function repeat() {
    acted.current = true
    setAnswers([])
    setIndex(0)
    setResult(null)
  }

  if (result) {
    return <QuizResultView ref={resultRef} round={round} result={result} onRepeat={repeat} onNew={onNew} proposing={proposing} />
  }

  return (
    <article ref={cardRef} tabIndex={-1} className="card quiz-card" aria-label={t('quiz.round', { n: round.position })}>
      <div className="quiz-card__head">
        <p className="eyebrow">{t('quiz.questionOf', { n: index + 1, total })}</p>
        <ProgressBar done={index + (answered ? 1 : 0)} total={total} label={t('quiz.progress')} />
      </div>
      <div className="quiz-card__prompt">
        <Markdown source={question.prompt} headingOffset={2} />
      </div>
      <ol className="quiz-options">
        {question.options.map((option, i) => {
          const state = !answered ? '' : i === question.best ? 'best' : i === picked ? 'wrong' : 'dim'
          return (
            <li key={i} className={`quiz-option${state && ` quiz-option--${state}`}`}>
              <button
                type="button"
                className="quiz-option__button"
                disabled={answered}
                onClick={() => setAnswers([...answers.slice(0, index), i])}
              >
                {state === 'best' && <span className="visually-hidden">{t('quiz.best')}. </span>}
                {state === 'wrong' && <span className="visually-hidden">{t('quiz.yourAnswer')}. </span>}
                <span>
                  <InlineCode text={option.text} />
                </span>
              </button>
              {/* Siempre en el DOM, invisible hasta responder: al mostrarse no mueve nada. */}
              <div className={answered ? 'quiz-option__why' : 'quiz-option__why is-pending'} aria-hidden={!answered}>
                <Markdown source={option.why} headingOffset={2} />
              </div>
            </li>
          )
        })}
      </ol>
      {finishError !== null && <ErrorMessage error={finishError} />}
      <div className={answered ? 'actions' : 'actions is-pending'} aria-hidden={!answered} inert={!answered}>
          {finishError !== null ? (
            <button
              type="button"
              className="button--primary"
              disabled={finishing}
              aria-busy={finishing}
              onClick={() => void finish()}
            >
              {t('quiz.retry')}
            </button>
          ) : (
            <button
              ref={nextRef}
              type="button"
              className="button--primary"
              disabled={finishing}
              aria-busy={finishing}
              onClick={() => {
                if (last) return void finish()
                acted.current = true
                setIndex(index + 1)
              }}
            >
              <StableLabel shown={t(last ? 'quiz.seeResult' : 'quiz.next')} labels={[t('quiz.seeResult'), t('quiz.next')]} />
            </button>
          )}
      </div>
    </article>
  )
}

interface ResultProps {
  ref?: Ref<HTMLElement>
  round: QuizRound
  result: QuizResult
  onRepeat(): void
  onNew?(): void
  proposing: boolean
}

/** "4 de 5", las preguntas falladas con su concepto y las sugerencias de Repasar. */
export function QuizResultView({ ref, round, result, onRepeat, onNew, proposing }: ResultProps) {
  const { t } = useTranslation()
  const { attempt, suggested } = result
  const failed = round.questions.filter((q, i) => attempt.answers[i] !== q.best)
  return (
    <article ref={ref} tabIndex={-1} className="card quiz-card quiz-result" aria-label={t('quiz.round', { n: round.position })}>
      <p className="eyebrow">{t('quiz.round', { n: round.position })}</p>
      <p className="quiz-result__score">{t('quiz.score', { correct: attempt.correct, total: attempt.total })}</p>
      {failed.length > 0 && (
        <>
          <h3>{t('quiz.failed')}</h3>
          <ul className="quiz-result__failed">
            {failed.map((q) => (
              <li key={q.id}>
                <span className="quiz-result__prompt">
                  <InlineCode text={q.prompt} />
                </span>
                <span className="chip chip--neutral">
                  <InlineCode text={q.concept} />
                </span>
              </li>
            ))}
          </ul>
        </>
      )}
      {suggested.length > 0 && (
        <p>
          {t('quiz.suggested', { count: suggested.length })}{' '}
          <Link to="/repaso/conceptos">{t('quiz.goReview')}</Link>
        </p>
      )}
      <div className="actions">
        <button type="button" onClick={onRepeat}>
          {t('quiz.repeat')}
        </button>
        {onNew && (
          <button type="button" className="button--primary" disabled={proposing} aria-busy={proposing} onClick={onNew}>
            {proposing ? <span className="spinner" aria-hidden="true" /> : <Plus {...ICON} />}
            {t('quiz.more')}
            {proposing && <span className="visually-hidden">{t('quiz.preparing')}</span>}
          </button>
        )}
      </div>
    </article>
  )
}



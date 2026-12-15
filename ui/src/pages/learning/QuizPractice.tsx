import { useEffect, useId, useState } from 'react'
import type { TFunction } from 'i18next'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'
import { useApi } from '../../api/ApiContext'
import { AppError } from '../../api/client'
import type { QuizRound, Section } from '../../api/types'
import ErrorMessage from '../../components/ErrorMessage'
import { errorTitle } from '../../components/errorText'
import { formatDateTime } from '../../components/formatDate'
import { usePlan } from './PlanContext'
import PracticePanel from './PracticePanel'

/**
 * Práctica con preguntas de la sección: la ronda más reciente es la activa y
 * debajo van las anteriores. Pedir una ronda espera a la IA; su estado vive en
 * la página del plan (como el de los ejercicios), así que no se pide dos veces.
 * No usa Docker.
 */
export default function QuizPractice({ section }: { section: Section }) {
  const { t, i18n } = useTranslation()
  const api = useApi()
  const { planLocked, isProposingQuiz, setProposingQuiz } = usePlan()
  const previousId = useId()
  // `null` mientras carga.
  const [rounds, setRounds] = useState<QuizRound[] | null>(null)
  const [error, setError] = useState<unknown>(null)
  const proposing = isProposingQuiz(section.id)

  // Se vuelve a leer al soltar el core una propuesta (la de otra visita incluida).
  useEffect(() => {
    let cancelled = false
    api
      .quizRounds(section.id)
      .then((r) => !cancelled && setRounds([...r].sort((a, b) => b.position - a.position)))
      .catch((e) => !cancelled && setError(e))
    return () => {
      cancelled = true
    }
  }, [api, section.id, proposing])

  async function propose() {
    if (isProposingQuiz(section.id)) return
    const sectionId = section.id
    setProposingQuiz(sectionId, true)
    setError(null)
    try {
      const round = await api.proposeQuiz(sectionId)
      setRounds((current) => [round, ...(current ?? [])])
    } catch (e) {
      setError(e)
      // Si ya se salió de la vista, el error de abajo se pierde: el aviso se ve siempre.
      const { kind, message } = AppError.from(e)
      toast.error(errorTitle(t, kind), { description: message || undefined })
      return
    } finally {
      setProposingQuiz(sectionId, false)
    }
    toast.success(t('quiz.proposed'))
  }

  /** "Empezar ronda" (principal, sin rondas) o "Nueva ronda" (tenue). */
  const proposeButton = (first: boolean) => (
    <button
      type="button"
      className={first ? 'button--primary button--large' : 'button--quiet button--large'}
      disabled={planLocked || proposing}
      aria-busy={proposing}
      onClick={() => void propose()}
    >
      {proposing && <span className="spinner" aria-hidden="true" />}
      {proposing ? t('quiz.preparing') : first ? t('quiz.start') : t('quiz.more')}
    </button>
  )

  const [active, ...previous] = rounds ?? []

  return (
    <div className="practice-view__body">
      <div className="practice-view__exercises">
        {rounds === null ? (
          error === null ? <p role="status">{t('quiz.loading')}</p> : <ErrorMessage error={error} />
        ) : active === undefined ? (
          <div className="card practice-view__empty">
            <p>{t('quiz.intro')}</p>
            {error !== null && <ErrorMessage error={error} />}
            {proposeButton(true)}
          </div>
        ) : (
          <>
            <ActiveRound round={active} />
            {previous.length > 0 && (
              <div className="practice-view__others">
                <h2 id={previousId}>{t('quiz.previous')}</h2>
                <ul className="quiz-rounds" aria-labelledby={previousId}>
                  {previous.map((round) => (
                    <li key={round.id} className="card card--compact">
                      <span className="quiz-rounds__name">{t('quiz.round', { n: round.position })}</span>
                      <span className="quiz-rounds__meta">
                        {formatDateTime(round.createdAt, i18n.language)} · {roundScore(t, round) ?? t('quiz.unfinished')}
                      </span>
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </>
        )}
      </div>
      <PracticePanel section={section} error={rounds !== null && active ? error : null}>
        {active && proposeButton(false)}
      </PracticePanel>
    </div>
  )
}

function roundScore(t: TFunction, round: QuizRound): string | null {
  const a = round.lastAttempt
  return a && t('quiz.score', { correct: a.correct, total: a.total })
}

/** Marcador de la ronda activa; el reproductor y el resultado lo sustituyen. */
function ActiveRound({ round }: { round: QuizRound }) {
  const { t } = useTranslation()
  const score = roundScore(t, round)
  return (
    <article className="card quiz-active">
      <h2>{t('quiz.round', { n: round.position })}</h2>
      {score ? (
        <p className="quiz-active__score">{score}</p>
      ) : (
        <>
          <p>{t('quiz.roundQuestions', { n: round.position, count: round.questions.length })}</p>
          <button type="button" className="button--primary button--large" disabled>
            {t('quiz.play')}
          </button>
        </>
      )}
    </article>
  )
}

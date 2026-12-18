import { useEffect, useId, useState } from 'react'
import type { TFunction } from 'i18next'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'
import { useApi } from '../../api/ApiContext'
import { AppError } from '../../api/client'
import type { QuizAttempt, QuizRound, Section } from '../../api/types'
import ErrorMessage from '../../components/ErrorMessage'
import QuizRoundPlayer from '../../components/QuizRoundPlayer'
import { errorTitle } from '../../components/errorText'
import { formatDateTime } from '../../components/formatDate'
import { usePlan } from './PlanContext'
import PracticePanel from './PracticePanel'
import { ListChecks, Plus } from 'lucide-react'
import { ICON } from '../../components/icon'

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
  // Errores aparte: releer las rondas tras proponer no debe borrar el de la propuesta.
  const [loadError, setLoadError] = useState<unknown>(null)
  const [proposeError, setProposeError] = useState<unknown>(null)
  const error = proposeError ?? loadError
  // Ronda que se repite desde las anteriores (`n` reinicia el reproductor); `null`: la más reciente.
  const [replay, setReplay] = useState<{ id: string; n: number } | null>(null)
  const proposing = isProposingQuiz(section.id)

  // Se vuelve a leer al soltar el core una propuesta (la de otra visita incluida).
  useEffect(() => {
    let cancelled = false
    api
      .quizRounds(section.id)
      .then((r) => {
        if (cancelled) return
        setRounds([...r].sort((a, b) => b.position - a.position))
        setLoadError(null)
      })
      .catch((e) => !cancelled && setLoadError(e))
    return () => {
      cancelled = true
    }
  }, [api, section.id, proposing])

  async function propose() {
    if (isProposingQuiz(section.id)) return
    const sectionId = section.id
    setProposingQuiz(sectionId, true)
    setProposeError(null)
    try {
      const round = await api.proposeQuiz(sectionId)
      setRounds((current) => [round, ...(current ?? [])])
      setReplay(null)
    } catch (e) {
      setProposeError(e)
      // Si ya se salió de la vista, el error de abajo se pierde: el aviso se ve siempre.
      const { kind, message } = AppError.from(e)
      toast.error(errorTitle(t, kind), { description: message || undefined })
      return
    } finally {
      setProposingQuiz(sectionId, false)
    }
    toast.success(t('quiz.proposed'))
  }

  const shown = (replay && rounds?.find((r) => r.id === replay.id)) || rounds?.[0]
  const previous = (rounds ?? []).filter((r) => r !== shown)

  function finished(roundId: string, attempt: QuizAttempt) {
    setRounds((current) => current && current.map((r) => (r.id === roundId ? { ...r, lastAttempt: attempt } : r)))
  }

  return (
    <div className="practice-view__body">
      <PracticePanel section={section} error={rounds !== null && shown ? error : null}>
        {shown && (
          <button
            type="button"
            className="button--quiet button--large"
            disabled={planLocked || proposing}
            aria-busy={proposing}
            onClick={() => void propose()}
          >
            {proposing ? <span className="spinner" aria-hidden="true" /> : <Plus {...ICON} />}
            {t('quiz.another')}
            {proposing && <span className="visually-hidden">{t('quiz.preparing')}</span>}
          </button>
        )}
      </PracticePanel>
      <div className="practice-view__exercises">
        {rounds === null ? (
          error === null ? <p role="status">{t('quiz.loading')}</p> : <ErrorMessage error={error} />
        ) : shown === undefined ? (
          <div className="card practice-view__empty">
            <p>{t('quiz.intro')}</p>
            {error !== null && <ErrorMessage error={error} />}
            <button
              type="button"
              className="button--primary button--large"
              disabled={planLocked || proposing}
              aria-busy={proposing}
              onClick={() => void propose()}
            >
              {proposing ? <span className="spinner" aria-hidden="true" /> : <ListChecks {...ICON} />}
              {t('quiz.start')}
              {proposing && <span className="visually-hidden">{t('quiz.preparing')}</span>}
            </button>
          </div>
        ) : (
          <>
            <QuizRoundPlayer
              key={`${shown.id}:${replay?.n ?? 0}`}
              round={shown}
              replay={replay !== null}
              onFinished={({ attempt }) => finished(shown.id, attempt)}
              onNew={planLocked ? undefined : () => void propose()}
              proposing={proposing}
            />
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
                      <button
                        type="button"
                        className="button--quiet"
                        aria-label={t('quiz.repeatNamed', { n: round.position })}
                        onClick={() => setReplay({ id: round.id, n: (replay?.n ?? 0) + 1 })}
                      >
                        {t('quiz.repeatShort')}
                      </button>
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  )
}

function roundScore(t: TFunction, round: QuizRound): string | null {
  const a = round.lastAttempt
  return a && t('quiz.score', { correct: a.correct, total: a.total })
}

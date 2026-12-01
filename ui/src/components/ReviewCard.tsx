import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useNavigate } from 'react-router'
import { toast } from 'sonner'
import { useApi } from '../api/ApiContext'
import { AppError } from '../api/client'
import type { Concept, ExerciseDetail } from '../api/types'
import { useOperation, useOperationDone, useOperationsLoaded } from '../operations'
import ConfirmButton from './ConfirmButton'
import { DockerStatusProvider, useDockerReady } from './dockerStatus'
import ErrorMessage from './ErrorMessage'
import { errorTitle } from './errorText'
import Markdown from './Markdown'
import OperationProgress from './OperationProgress'
import ReviewGradeButtons from './ReviewGradeButtons'

interface Props {
  concept: Concept
  /** Tras calificar, con el concepto ya reprogramado. */
  onGraded(concept: Concept): void
  /** "Saltar": pasa al siguiente sin calificar. */
  onSkip(): void
}

/** Un concepto de "Repaso de hoy": una tarjeta (teórico) o rehacer su ejercicio (práctico). */
export default function ReviewCard(props: Props) {
  const { concept } = props
  return (
    <article className="card review-card" aria-labelledby={`review-${concept.id}`}>
      <p className="eyebrow">
        {concept.sectionTitle ? `${concept.technology} · ${concept.sectionTitle}` : concept.technology}
      </p>
      <h2 id={`review-${concept.id}`}>{concept.name}</h2>
      {concept.note && <p className="review-card__note">{concept.note}</p>}
      {concept.kind === 'practice' && concept.exerciseId !== null ? (
        <DockerStatusProvider>
          <PracticeReview {...props} exerciseId={concept.exerciseId} />
        </DockerStatusProvider>
      ) : (
        <TheoryReview {...props} />
      )}
    </article>
  )
}

/**
 * Teórico: la pregunta de la tarjeta que toca (rota con el número de
 * repasos), "Mostrar respuesta" y las calificaciones. Sin tarjetas,
 * "Generar tarjetas" (o su progreso si ya se están escribiendo) y "Saltar".
 */
function TheoryReview({ concept, onGraded, onSkip }: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const [cards, setCards] = useState(concept.cards)
  const [revealed, setRevealed] = useState(false)
  const [starting, setStarting] = useState(false)
  const [startError, setStartError] = useState<unknown>(null)
  const startingRef = useRef(false)
  const loaded = useOperationsLoaded()
  const operation = useOperation({ kind: 'cards', conceptId: concept.id })
  const generating = operation?.status === 'running'

  // Al terminar la generación, las tarjetas nuevas.
  useOperationDone(operation, () => {
    api.listConcepts().then(
      (all) => {
        const fresh = all.find((c) => c.id === concept.id)
        if (fresh) setCards(fresh.cards)
      },
      (error: unknown) => setStartError(error),
    )
  })

  const generate = () => {
    // Nunca dos a la vez: ni por doble clic ni con una ya en curso.
    if (startingRef.current || generating) return
    startingRef.current = true
    setStarting(true)
    setStartError(null)
    api.startConceptCards(concept.id).then(
      () => {
        startingRef.current = false
        setStarting(false)
      },
      (error: unknown) => {
        startingRef.current = false
        setStarting(false)
        setStartError(error)
      },
    )
  }

  if (cards.length === 0) {
    return (
      <>
        {operation && operation.status !== 'done' && (
          <OperationProgress operation={operation} onCancel={() => void api.cancelOperation(operation.id)} />
        )}
        {startError !== null && <ErrorMessage error={startError} />}
        {!generating && (
          <>
            <p className="hint">{t('review.session.noCards')}</p>
            <div className="actions">
              <button
                type="button"
                className="button--primary"
                disabled={!loaded || starting}
                onClick={generate}
              >
                {t('review.session.generateCards')}
              </button>
              <button type="button" onClick={onSkip}>
                {t('review.session.skip')}
              </button>
            </div>
          </>
        )}
      </>
    )
  }

  const sorted = [...cards].sort((a, b) => a.position - b.position)
  const card = sorted[concept.reviewCount % sorted.length]
  return (
    <>
      <div className="review-card__question">
        <Markdown source={card.question} />
      </div>
      {revealed ? (
        <>
          <div className="review-card__answer">
            <Markdown source={card.answer} />
          </div>
          <ReviewGradeButtons concept={concept} onGraded={onGraded} />
        </>
      ) : (
        <div className="actions">
          <button type="button" className="button--primary" onClick={() => setRevealed(true)}>
            {t('review.session.showAnswer')}
          </button>
        </div>
      )}
    </>
  )
}

type ExerciseLoad =
  | { status: 'loading' }
  | { status: 'error'; error: unknown }
  | { status: 'ready'; exercise: ExerciseDetail }

/** Texto de un error, sin el punto final (va dentro de una frase). */
function reasonOf(t: ReturnType<typeof useTranslation>['t'], error: unknown): string {
  return errorTitle(t, AppError.from(error).kind).replace(/\.$/, '')
}

/**
 * Práctico: el ejercicio y "Rehacer ejercicio", que (tras confirmar) lo
 * restablece y abre su página en modo repaso. Si no se puede (sin preparar,
 * sin Docker o porque falla), lo dice y ofrece calificarse igualmente.
 */
function PracticeReview({ concept, onGraded, exerciseId }: Props & { exerciseId: string }) {
  const { t } = useTranslation()
  const api = useApi()
  const navigate = useNavigate()
  const docker = useDockerReady()
  const [load, setLoad] = useState<ExerciseLoad>({ status: 'loading' })
  const [redoing, setRedoing] = useState(false)
  const [redoError, setRedoError] = useState<unknown>(null)

  useEffect(() => {
    let active = true
    api.getExercise(exerciseId).then(
      (exercise) => {
        if (active) setLoad({ status: 'ready', exercise })
      },
      (error: unknown) => {
        if (active) setLoad({ status: 'error', error })
      },
    )
    return () => {
      active = false
    }
  }, [api, exerciseId])

  if (load.status === 'loading') return <p className="hint">{t('app.loading')}</p>

  const exercise = load.status === 'ready' ? load.exercise : null
  const prepared = exercise !== null && (exercise.status === 'ready' || exercise.status === 'passed')
  // Los de solo revisión no ejecutan nada: no necesitan Docker.
  const needsDocker = exercise?.kind !== 'reviewOnly'

  let reason: string | null = null
  if (load.status === 'error') reason = reasonOf(t, load.error)
  else if (!prepared && exercise) {
    const status = t(`practice.status.${exercise.status}`)
    reason = t('review.session.notPrepared', { status })
  } else if (needsDocker && !docker.ready && docker.state !== 'checking') {
    reason = t(`docker.${docker.state}.short`).replace(/\.$/, '')
  } else if (redoError !== null) reason = reasonOf(t, redoError)

  const redo = () => {
    setRedoing(true)
    setRedoError(null)
    api.beginPracticeReview(concept.id).then(
      (folder) => {
        // Como "Restablecer archivos": dice dónde ha quedado la versión anterior.
        toast.success(
          folder === null ? t('exercise.menu.resetRecreated') : t('exercise.menu.resetDone', { folder }),
        )
        void navigate(`/exercises/${exerciseId}?repaso=${concept.id}`)
      },
      (error: unknown) => {
        setRedoing(false)
        setRedoError(error)
      },
    )
  }

  return (
    <>
      {exercise && (
        <div className="review-card__exercise">
          <p className="review-card__exercise-title">{exercise.title}</p>
          <p className="hint">{exercise.goal}</p>
        </div>
      )}
      {reason !== null ? (
        <>
          <p role="note" className="warning-message">
            {t('review.session.cantRedo', { reason })}
          </p>
          <ReviewGradeButtons concept={concept} onGraded={onGraded} />
        </>
      ) : (
        <div className="actions">
          <ConfirmButton
            label={t('review.session.redo')}
            message={t('review.session.redoConfirm')}
            className="button--primary"
            disabled={redoing || (needsDocker && !docker.ready)}
            onConfirm={redo}
          />
        </div>
      )}
    </>
  )
}

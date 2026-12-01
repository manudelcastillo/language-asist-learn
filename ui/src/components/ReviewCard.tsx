import { useCallback, useEffect, useRef, useState } from 'react'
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
import InlineCode from './InlineCode'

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
      <h2 id={`review-${concept.id}`}>
        <InlineCode text={concept.name} />
      </h2>
      {concept.note && <p className="review-card__note">{concept.note}</p>}
      {concept.kind === 'practice' ? (
        <DockerStatusProvider>
          <PracticeReview {...props} />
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
 * "Generar tarjetas" (o su progreso si ya se están escribiendo) y, siempre, "Saltar".
 */
function TheoryReview({ concept, onGraded, onSkip }: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const [cards, setCards] = useState(concept.cards)
  // Sin tarjetas en la lista de la sesión, hay que releer el concepto antes de
  // ofrecer "Generar tarjetas": su operación pudo terminar después de pedirla.
  const [fresh, setFresh] = useState(concept.cards.length > 0)
  const [revealed, setRevealed] = useState(false)
  const [startError, setStartError] = useState<unknown>(null)
  // Lanzada desde aquí: `true` hasta que el id se ve en las operaciones conocidas.
  const [pending, setPending] = useState<{ id: string | null } | null>(null)
  const startingRef = useRef(false)
  const loaded = useOperationsLoaded()
  const operation = useOperation({ kind: 'cards', conceptId: concept.id })
  const generating = operation?.status === 'running'
  const starting = pending !== null && (pending.id === null || operation?.id !== pending.id)

  const reloadCards = useCallback(
    () =>
      api.listConcepts().then(
        (all) => {
          const found = all.find((c) => c.id === concept.id)
          if (found) setCards(found.cards)
          setFresh(true)
        },
        (error: unknown) => setStartError(error),
      ),
    [api, concept.id],
  )

  useEffect(() => {
    if (concept.cards.length === 0) void reloadCards()
  }, [concept.cards.length, reloadCards])

  // Al terminar la generación, las tarjetas nuevas.
  useOperationDone(operation, () => void reloadCards())

  const generate = () => {
    // Nunca dos a la vez: ni por doble clic ni con una ya en curso o recién pedida.
    if (startingRef.current || starting || generating) return
    startingRef.current = true
    setPending({ id: null })
    setStartError(null)
    api.startConceptCards(concept.id).then(
      (id) => {
        startingRef.current = false
        setPending({ id })
      },
      (error: unknown) => {
        startingRef.current = false
        setPending(null)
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
        {!generating && fresh && <p className="hint">{t('review.session.noCards')}</p>}
        {/* "Saltar" siempre: también mientras se escriben o si no se han podido releer. */}
        <div className="actions">
          {!generating && fresh && (
            <button
              type="button"
              className="button--primary"
              disabled={!loaded || starting}
              onClick={generate}
            >
              {t('review.session.generateCards')}
            </button>
          )}
          <button type="button" onClick={onSkip}>
            {t('review.session.skip')}
          </button>
        </div>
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
  | { status: 'gone' }

/** Texto de un error, sin el punto final (va dentro de una frase). */
function reasonOf(t: ReturnType<typeof useTranslation>['t'], error: unknown): string {
  return errorTitle(t, AppError.from(error).kind).replace(/\.$/, '')
}

/**
 * Práctico: el ejercicio y "Rehacer ejercicio", que (tras confirmar) lo
 * restablece y abre su página en modo repaso. Si no se puede (sin preparar,
 * sin Docker o porque falla), lo dice y ofrece calificarse igualmente.
 */
function PracticeReview({ concept, onGraded, onSkip }: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const navigate = useNavigate()
  const docker = useDockerReady()
  const { exerciseId } = concept
  // Sin ejercicio (lo normal es que el core lo haya pasado a teórico) no hay nada que cargar.
  const [load, setLoad] = useState<ExerciseLoad>(
    exerciseId === null ? { status: 'gone' } : { status: 'loading' },
  )
  const [redoing, setRedoing] = useState(false)
  const [redoError, setRedoError] = useState<unknown>(null)

  useEffect(() => {
    if (exerciseId === null) return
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
  let dockerProblem = false
  if (load.status === 'gone') reason = t('review.session.exerciseGone')
  else if (load.status === 'error') reason = reasonOf(t, load.error)
  else if (!prepared && exercise) {
    const status = t(`practice.status.${exercise.status}`)
    reason = t('review.session.notPrepared', { status })
  } else if (needsDocker && !docker.ready && docker.state !== 'checking') {
    reason = t(`docker.${docker.state}.short`).replace(/\.$/, '')
    dockerProblem = true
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
          {/* Lo normal es que el concepto se llame como el ejercicio: no se repite el título. */}
          {exercise.title !== concept.name && <p className="review-card__exercise-title">{exercise.title}</p>}
          <p className="hint">{exercise.goal}</p>
        </div>
      )}
      {reason !== null ? (
        <>
          <div role="note" className="warning-message">
            <p>{t('review.session.cantRedo', { reason })}</p>
            {dockerProblem && (
              <button type="button" disabled={docker.checking} onClick={docker.recheck}>
                {t('docker.recheck')}
              </button>
            )}
          </div>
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
          <button type="button" onClick={onSkip}>
            {t('review.session.skip')}
          </button>
        </div>
      )}
    </>
  )
}

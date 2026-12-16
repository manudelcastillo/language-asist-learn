import { useCallback, useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'
import { useApi } from '../api/ApiContext'
import type { Concept } from '../api/types'
import { useBreadcrumbs } from '../components/breadcrumbsContext'
import ConceptEditor from '../components/ConceptEditor'
import ConfirmButton from '../components/ConfirmButton'
import ErrorMessage from '../components/ErrorMessage'
import OperationProgress from '../components/OperationProgress'
import ProgressBar from '../components/ProgressBar'
import { daysUntil } from '../components/reviewDates'
import { notifyReviewChanged } from '../components/reviewEvents'
import RowMenu from '../components/RowMenu'
import { useOperation, useOperationDone, useOperationsLoaded } from '../operations'
import InlineCode from '../components/InlineCode'

/** Última caja (`review::MAX_LEVEL`). */
const MAX_LEVEL = 5

type Load =
  | { status: 'loading' }
  | { status: 'error'; error: unknown }
  | { status: 'ready'; concepts: Concept[] }

/**
 * "Mis conceptos" (`/repaso/conceptos`): sugerencias para aceptar o
 * descartar, los activos agrupados por plan con su caja y su próxima fecha,
 * y los descartados (que se pueden recuperar). Tras cada cambio se vuelve
 * a leer la lista y se avisa al resto de la app.
 */
export default function ConceptsPage() {
  const { t } = useTranslation()
  useBreadcrumbs([{ label: t('nav.review'), to: '/repaso' }, { label: t('review.concepts.title') }])
  const api = useApi()
  const [load, setLoad] = useState<Load>({ status: 'loading' })
  const [actionError, setActionError] = useState<unknown>(null)
  const [editing, setEditing] = useState<string | null>(null)
  const [showDismissed, setShowDismissed] = useState(false)

  // Con la lista ya a la vista, un fallo al releerla no la sustituye: se muestra arriba.
  const hasData = useRef(false)

  const reload = useCallback(
    () =>
      api.listConcepts().then(
        (concepts) => {
          hasData.current = true
          setLoad({ status: 'ready', concepts })
        },
        (error: unknown) => {
          if (hasData.current) setActionError(error)
          else setLoad({ status: 'error', error })
        },
      ),
    [api],
  )

  useEffect(() => {
    // Primera lectura al entrar.
    void reload()
  }, [reload])

  /** Ejecuta un cambio, relee la lista y avisa; un fallo se muestra arriba. */
  async function change(action: () => Promise<unknown>) {
    setActionError(null)
    try {
      await action()
    } catch (error) {
      setActionError(error)
    }
    await reload()
    notifyReviewChanged()
  }

  /** Relee la lista y avisa a la app (tras algo que ya se ha guardado). */
  const refresh = () => change(async () => {})

  const title = <h1>{t('review.concepts.title')}</h1>
  if (load.status === 'loading') {
    return (
      <section className="concepts-page">
        {title}
        <p className="hint">{t('app.loading')}</p>
      </section>
    )
  }
  if (load.status === 'error') {
    return (
      <section className="concepts-page">
        {title}
        <ErrorMessage error={load.error} />
      </section>
    )
  }

  const { concepts } = load
  const suggested = concepts.filter((c) => c.status === 'suggested')
  const active = concepts.filter((c) => c.status === 'active')
  const dismissed = concepts.filter((c) => c.status === 'dismissed')
  // Un grupo por plan, en el orden en que aparece; dentro, por fecha y nombre.
  const groups: { id: string; technology: string; items: Concept[] }[] = []
  for (const concept of active) {
    let group = groups.find((g) => g.id === concept.learningId)
    if (!group) {
      group = { id: concept.learningId, technology: concept.technology, items: [] }
      groups.push(group)
    }
    group.items.push(concept)
  }
  for (const group of groups) {
    group.items.sort((a, b) => a.dueOn.localeCompare(b.dueOn) || a.name.localeCompare(b.name))
  }

  return (
    <section className="concepts-page">
      {title}
      <p>
        <Link to="/repaso">{t('review.concepts.back')}</Link>
      </p>
      {actionError !== null && <ErrorMessage error={actionError} />}
      {concepts.length === 0 && <p className="lead">{t('review.concepts.empty')}</p>}

      {suggested.length > 0 && (
        <section className="concepts-page__block" aria-labelledby="concepts-suggestions">
          <h2 id="concepts-suggestions">{t('review.concepts.suggestions')}</h2>
          <ul className="concepts-list">
            {suggested.map((concept) => (
              <li key={concept.id} className="card concept-row">
                <div className="concept-row__main">
                  <p className="concept-row__name">
                    <InlineCode text={concept.name} />
                  </p>
                  <p className="hint">
                    {[placeOf(concept), concept.reason && t(`review.concepts.reason.${concept.reason}`)]
                      .filter(Boolean)
                      .join(' · ')}
                  </p>
                </div>
                <div className="actions">
                  <button
                    type="button"
                    className="button--primary"
                    aria-label={t('review.concepts.addNamed', { name: concept.name })}
                    onClick={() => void change(() => api.acceptConcept(concept.id))}
                  >
                    {t('review.concepts.add')}
                  </button>
                  <button
                    type="button"
                    aria-label={t('review.concepts.dismissNamed', { name: concept.name })}
                    onClick={() => void change(() => api.dismissConcept(concept.id))}
                  >
                    {t('review.concepts.dismiss')}
                  </button>
                </div>
              </li>
            ))}
          </ul>
        </section>
      )}

      {groups.map((group) => (
        <section key={group.id} className="concepts-page__block" aria-labelledby={`concepts-${group.id}`}>
          <h2 id={`concepts-${group.id}`}>{group.technology}</h2>
          <ul className="concepts-list">
            {group.items.map((concept) => (
              <li key={concept.id} className="card concept-row concept-row--active">
                {editing === concept.id ? (
                  <ConceptEditor
                    concept={concept}
                    onCancel={() => {
                      setEditing(null)
                      void reload()
                    }}
                    onSaved={() => {
                      setEditing(null)
                      void refresh()
                    }}
                  />
                ) : (
                  <ActiveRow concept={concept} onEdit={() => setEditing(concept.id)} change={change} reload={reload} />
                )}
              </li>
            ))}
          </ul>
        </section>
      ))}

      {dismissed.length > 0 && (
        <section className="concepts-page__block" aria-label={t('review.concepts.dismissed', { count: dismissed.length })}>
          <div className="concepts-page__dismissed">
            <p>{t('review.concepts.dismissed', { count: dismissed.length })}</p>
            <button
              type="button"
              className="button--quiet"
              aria-expanded={showDismissed}
              onClick={() => setShowDismissed((v) => !v)}
            >
              {showDismissed ? t('review.concepts.hide') : t('review.concepts.show')}
            </button>
          </div>
          {showDismissed && (
            <ul className="concepts-list">
              {dismissed.map((concept) => (
                <li key={concept.id} className="card concept-row">
                  <div className="concept-row__main">
                    <p className="concept-row__name">
                    <InlineCode text={concept.name} />
                  </p>
                    <p className="hint">{placeOf(concept)}</p>
                  </div>
                  <div className="actions">
                    <button
                      type="button"
                      aria-label={t('review.concepts.addNamed', { name: concept.name })}
                      onClick={() => void change(() => api.acceptConcept(concept.id))}
                    >
                      {t('review.concepts.add')}
                    </button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
    </section>
  )
}

/**
 * Dónde está el concepto: su ejercicio o su sección. Un práctico se llama
 * como su ejercicio al crearse: entonces se muestra la sección, sin repetir el nombre.
 */
function placeOf(concept: Concept): string | null {
  if (concept.exerciseTitle !== null && concept.exerciseTitle !== concept.name) return concept.exerciseTitle
  return concept.sectionTitle
}

function dueText(t: ReturnType<typeof useTranslation>['t'], dueOn: string): string {
  const days = daysUntil(dueOn)
  if (days === 0) return t('review.concepts.dueToday')
  if (days === 1) return t('review.concepts.dueTomorrow')
  return t('review.concepts.dueInDays', { n: days })
}

/** Una fila de concepto activo: datos, caja, menú y, sin tarjetas, su generación. */
function ActiveRow({
  concept,
  onEdit,
  change,
  reload,
}: {
  concept: Concept
  onEdit(): void
  change(action: () => Promise<unknown>): Promise<void>
  reload(): Promise<void>
}) {
  const { t } = useTranslation()
  const api = useApi()
  const loaded = useOperationsLoaded()
  const operation = useOperation({ kind: 'cards', conceptId: concept.id })
  const generating = operation?.status === 'running'
  // Lanzada desde aquí: `true` hasta que el id se ve en las operaciones conocidas.
  const [pending, setPending] = useState<{ id: string | null } | null>(null)
  const [startError, setStartError] = useState<unknown>(null)
  const startingRef = useRef(false)
  const starting = pending !== null && (pending.id === null || operation?.id !== pending.id)

  useOperationDone(operation, () => void reload())

  const noCards = concept.kind === 'theory' && concept.cards.length === 0
  // Sin tarjetas en la lista, hay que releerla antes de ofrecer "Generar tarjetas":
  // la generación pudo terminar mientras esta fila estaba desmontada (editando).
  const [fresh, setFresh] = useState(!noCards)
  useEffect(() => {
    if (noCards && !fresh) void reload().then(() => setFresh(true))
  }, [noCards, fresh, reload])

  const generate = () => {
    // Nunca dos a la vez: ni por doble clic ni con una en curso o recién pedida.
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

  const where = placeOf(concept)
  return (
    <>
      <div className="concept-row__top">
        <div className="concept-row__main">
          <p className="concept-row__name">
                    <InlineCode text={concept.name} />
                  </p>
          <p className="hint">{[where, dueText(t, concept.dueOn)].filter(Boolean).join(' · ')}</p>
        </div>
        <span className={`chip chip--neutral`}>
          {t(`review.concepts.${concept.kind}`)}
        </span>
        <RowMenu label={t('review.concepts.menu', { name: concept.name })}>
          {(close) => (
            <>
              <button
                type="button"
                onClick={() => {
                  close()
                  onEdit()
                }}
              >
                {t('review.concepts.edit')}
              </button>
              <ConfirmButton
                label={t('review.concepts.restart')}
                message={t('review.concepts.restartConfirm')}
                onConfirm={() => {
                  close()
                  void change(() => api.restartConcept(concept.id))
                }}
              />
              <ConfirmButton
                label={t('review.concepts.delete')}
                message={t('review.concepts.deleteConfirm')}
                onConfirm={() => {
                  close()
                  void change(() => api.deleteConcept(concept.id))
                }}
              />
            </>
          )}
        </RowMenu>
      </div>
      <ProgressBar
        done={concept.level}
        total={MAX_LEVEL}
        label={t('review.concepts.box', { level: concept.level, max: MAX_LEVEL })}
      />
      {noCards && operation && operation.status !== 'done' && (
        <OperationProgress operation={operation} onCancel={() => void api.cancelOperation(operation.id)} />
      )}
      {startError !== null && <ErrorMessage error={startError} />}
      {noCards && fresh && !generating && (
        <div className="actions">
          <span className="hint">{t('review.concepts.noCards')}</span>
          <button
            type="button"
            aria-label={t('review.concepts.generateCardsNamed', { name: concept.name })}
            disabled={!loaded || starting}
            onClick={generate}
          >
            {t('review.concepts.generateCards')}
          </button>
        </div>
      )}
    </>
  )
}

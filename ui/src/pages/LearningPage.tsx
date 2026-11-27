import { useCallback, useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, useParams, useSearchParams } from 'react-router'
import { AppError } from '../api/client'
import { useApi } from '../api/ApiContext'
import type { LearningDetail, Usage } from '../api/types'
import ErrorMessage from '../components/ErrorMessage'
import OperationProgress from '../components/OperationProgress'
import OrphanExercises from '../components/OrphanExercises'
import PracticeBlock from '../components/PracticeBlock'
import PlanActions from '../components/PlanActions'
import SectionContent from '../components/SectionContent'
import SectionList from '../components/SectionList'
import { useOperation } from '../operations'
import { useIsFromThisVisit, useSectionGeneration } from './useSectionGeneration'

/** Cada cuánto se vuelve a leer el plan mientras espera una propuesta que no empezó esta visita. */
export const PROPOSING_POLL_MS = 2000

type Load =
  | { status: 'loading' }
  | { status: 'notFound' }
  | { status: 'error'; error: unknown }
  | { status: 'ready'; detail: LearningDetail }

/**
 * Página de un plan (`/learnings/:learningId?s=<sectionId>`): el índice de
 * secciones a la izquierda y la sección elegida a la derecha, con las
 * acciones del plan y el uso de IA debajo.
 */
export default function LearningPage() {
  const { t } = useTranslation()
  const api = useApi()
  const { learningId = '' } = useParams()
  // Con el plan al que corresponde: al cambiar de plan vuelve a "cargando".
  const [loaded, setLoaded] = useState<{ learningId: string; load: Load } | null>(null)
  const load: Load = loaded?.learningId === learningId ? loaded.load : { status: 'loading' }

  useEffect(() => {
    let cancelled = false
    api.getLearning(learningId).then(
      (detail) => {
        if (!cancelled) setLoaded({ learningId, load: { status: 'ready', detail } })
      },
      (error: unknown) => {
        if (cancelled) return
        const notFound = AppError.from(error).kind === 'notFound'
        setLoaded({ learningId, load: notFound ? { status: 'notFound' } : { status: 'error', error } })
      },
    )
    return () => {
      cancelled = true
    }
  }, [api, learningId])

  // Una respuesta tardía de otro plan se descarta.
  const setDetail = useCallback((detail: LearningDetail) => {
    setLoaded((current) =>
      current?.learningId === detail.id ? { ...current, load: { status: 'ready', detail } } : current,
    )
  }, [])

  switch (load.status) {
    case 'loading':
      return <p className="hint">{t('app.loading')}</p>
    case 'error':
      return <ErrorMessage error={load.error} />
    case 'notFound':
      return (
        <section>
          <h1>{t('learning.notFound')}</h1>
          <Link to="/">{t('learning.backHome')}</Link>
        </section>
      )
    case 'ready':
      // Otro plan empieza de cero (también su sección por defecto).
      return <LoadedLearning key={load.detail.id} detail={load.detail} setDetail={setDetail} />
  }
}

function LoadedLearning({
  detail,
  setDetail,
}: {
  detail: LearningDetail
  setDetail(detail: LearningDetail): void
}) {
  const { t } = useTranslation()
  const api = useApi()
  const [searchParams, setSearchParams] = useSearchParams()
  const [regenerating, setRegenerating] = useState(false)
  const [error, setError] = useState<unknown>(null)
  // Secciones con una propuesta de ejercicios en curso: sigue contando al cambiar de sección.
  const [proposing, setProposing] = useState<ReadonlySet<string>>(new Set())
  const { id, sections } = detail
  // Las que el core tiene esperando sin que las pidiera esta visita (se salió
  // y se volvió a entrar): ocupadas hasta que terminen.
  const proposingElsewhere = detail.proposingSectionIds.filter((s) => !proposing.has(s))
  const isProposing = (sectionId: string) =>
    proposing.has(sectionId) || detail.proposingSectionIds.includes(sectionId)

  const requested = searchParams.get('s')
  // La elección por defecto se fija al entrar y no se escribe en la URL: un
  // efecto que la escribiera podría pisar un clic hecho justo después de
  // cargar. Así, marcar la sección como hecha no salta a la siguiente.
  const [initialDefault] = useState(() => (sections.find((s) => !s.done) ?? sections.at(0))?.id)
  const selected =
    sections.find((s) => s.id === requested) ??
    sections.find((s) => s.id === initialDefault) ??
    sections.find((s) => !s.done) ??
    sections.at(0)
  const next = selected ? sections[sections.indexOf(selected) + 1] : undefined

  // Al cambiar de sección, la lectura empieza arriba.
  const paneRef = useRef<HTMLDivElement>(null)
  const selectedSectionId = selected?.id
  useEffect(() => {
    if (paneRef.current) paneRef.current.scrollTop = 0
  }, [selectedSectionId])
  // Sustituye la entrada del historial: no una por cada clic en el índice.
  const select = useCallback(
    (sectionId: string) => setSearchParams({ s: sectionId }, { replace: true }),
    [setSearchParams],
  )

  const reload = useCallback(
    (onSettled?: () => void) => {
      api
        .getLearning(id)
        .then(
          (fresh) => {
            setError(null)
            setDetail(fresh)
          },
          (e: unknown) => setError(e),
        )
        .finally(onSettled)
    },
    [api, id, setDetail],
  )

  // Una propuesta de otra visita no avisa al terminar: se relee el plan cada
  // pocos segundos hasta que el core la suelte (con sus esquemas guardados).
  const waitingElsewhere = proposingElsewhere.length > 0
  useEffect(() => {
    if (!waitingElsewhere) return
    const timer = window.setInterval(() => reload(), PROPOSING_POLL_MS)
    return () => window.clearInterval(timer)
  }, [waitingElsewhere, reload])

  const isFromThisVisit = useIsFromThisVisit()
  const latestExploration = useOperation({ kind: 'explore', learningId: id })
  const exploration = isFromThisVisit(latestExploration) ? latestExploration : undefined
  const exploring = exploration?.status === 'running'
  // Tras una exploración terminada se sigue bloqueado hasta tener el plan
  // nuevo: con el viejo en pantalla se generaría una sección que va a desaparecer.
  const [reloadedAfter, setReloadedAfter] = useState<string | null>(null)
  const reloadingAfterExploration =
    exploration?.status === 'done' && reloadedAfter !== exploration.id
  const reloadRequestedFor = useRef<string | null>(null)
  useEffect(() => {
    if (exploration?.status !== 'done' || reloadRequestedFor.current === exploration.id) return
    const operationId = exploration.id
    reloadRequestedFor.current = operationId
    reload(() => setReloadedAfter(operationId))
  }, [exploration, reload])
  const planLocked = exploring || regenerating || reloadingAfterExploration

  const generation = useSectionGeneration({
    learningId: id,
    section: selected,
    blocked: planLocked,
    onDone: reload,
  })

  function onListChange(changed: LearningDetail, removedId?: string) {
    if (removedId !== undefined && removedId === selected?.id) {
      // La vecina: la que ocupa ahora su sitio, o la anterior si era la última.
      const index = Math.min(sections.indexOf(selected), changed.sections.length - 1)
      select(changed.sections[index].id)
    }
    setDetail(changed)
  }

  return (
    <div className="learning-page">
      <SectionList
        sections={sections}
        exercises={detail.exercises}
        selectedId={selected?.id ?? null}
        onSelect={select}
        onChange={onListChange}
        disabled={planLocked}
      />
      {/* En ventanas anchas este panel se desplaza por su cuenta, junto al índice. */}
      <div className="learning-page__pane" data-scroll-root ref={paneRef}>
        <header className="learning-page__header">
          <h1>{detail.technology}</h1>
          {detail.repoName !== null && (
            <p className="hint">{t('learning.repo', { name: detail.repoName })}</p>
          )}
          {exploration && (
            <OperationProgress
              operation={exploration}
              onCancel={() => {
                api.cancelOperation(exploration.id).catch((e: unknown) => setError(e))
              }}
            />
          )}
          {regenerating && (
            <p role="status" className="hint">
              {t('learning.plan.regenerating')}
            </p>
          )}
          {error !== null && <ErrorMessage error={error} />}
        </header>
        <div className="learning-page__main">
          {selected ? (
            <SectionContent
              section={selected}
              total={sections.length}
              language={detail.language}
              generation={generation}
              generationLocked={planLocked}
              locked={regenerating}
              onChange={setDetail}
              onNext={next ? () => select(next.id) : undefined}
            />
          ) : (
            <p className="hint">{t('learning.section.empty')}</p>
          )}
          {selected && (
            <PracticeBlock
              key={selected.id}
              section={selected}
              exercises={detail.exercises.filter((e) => e.sectionId === selected.id)}
              locked={planLocked}
              generating={generation.operation?.status === 'running' || generation.starting}
              proposing={isProposing(selected.id)}
              onProposingChange={(active) =>
                setProposing((current) => {
                  const next = new Set(current)
                  if (active) next.add(selected.id)
                  else next.delete(selected.id)
                  return next
                })
              }
              onChange={() => reload()}
            />
          )}
          <PlanActions
            learning={detail}
            exploring={exploring || reloadingAfterExploration}
            regenerating={regenerating}
            onRegeneratingChange={setRegenerating}
            onReplaced={setDetail}
          />
          <OrphanExercises
            exercises={detail.exercises.filter((e) => e.sectionId === null)}
            onChange={() => reload()}
          />
          <UsageFooter plan={detail.usage} section={generation.usage} />
        </div>
      </div>
    </div>
  )
}

function totalTokens(usage: Usage): number {
  return usage.inputTokens + usage.cachedInputTokens + usage.outputTokens
}

/** Tokens gastados por el plan y, si acaba de generarse, por la sección elegida. */
function UsageFooter({ plan, section }: { plan: Usage; section: Usage | undefined }) {
  const { t, i18n } = useTranslation()
  const format = (usage: Usage) => new Intl.NumberFormat(i18n.language).format(totalTokens(usage))
  return (
    <footer className="learning-page__usage" aria-label={t('learning.usage.label')}>
      <span>{t('learning.usage.label')}</span>
      <span>{t('learning.usage.plan', { tokens: format(plan) })}</span>
      {section && <span>{t('learning.usage.section', { tokens: format(section) })}</span>}
    </footer>
  )
}

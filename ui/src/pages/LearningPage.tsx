import { useCallback, useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, Outlet, useLocation, useMatch, useParams, useSearchParams } from 'react-router'
import type { ApiClient } from '../api/client'
import { useApi } from '../api/ApiContext'
import type { LearningDetail, Usage } from '../api/types'
import { useBreadcrumbs } from '../components/breadcrumbsContext'
import ErrorMessage from '../components/ErrorMessage'
import OperationProgress from '../components/OperationProgress'
import PlanActions from '../components/PlanActions'
import SectionList from '../components/SectionList'
import { useOperation } from '../operations'
import { PlanContext, type PlanContextValue } from './learning/PlanContext'
import { useKeyedLoad } from './useKeyedLoad'
import { useIsFromThisVisit, useSectionGeneration } from './useSectionGeneration'

/** Cada cuánto se vuelve a leer el plan mientras espera una propuesta que no empezó esta visita. */
export const PROPOSING_POLL_MS = 2000

const fetchLearning = (api: ApiClient, id: string) => api.getLearning(id)

/**
 * Página de un plan (`/learnings/:learningId?s=<sectionId>`): el índice de
 * secciones (tarjeta con la tecnología y el progreso) a la izquierda y, a la
 * derecha, la vista hija (la lección, o la práctica en `practice`, que ocupa
 * todo el ancho sin índice), con el uso de IA y las acciones del plan en el pie. Guarda el estado del plan y el
 * trabajo de IA en curso y lo comparte con la vista por `PlanContext`.
 */
export default function LearningPage() {
  const { t } = useTranslation()
  const { learningId = '' } = useParams()
  const [load, update] = useKeyedLoad(learningId, fetchLearning)
  const setDetail = useCallback((detail: LearningDetail) => update(detail.id, () => detail), [update])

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
      return <LoadedLearning key={load.data.id} detail={load.data} setDetail={setDetail} />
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
  // Secciones con una propuesta de ejercicios (o de preguntas) en curso.
  const exercises = useSectionFlags(detail.proposingSectionIds)
  const quiz = useSectionFlags(detail.quizProposingSectionIds)
  const { id, sections } = detail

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
  const selectedIsExplicit = sections.some((s) => s.id === requested)
  const next = selected ? sections[sections.indexOf(selected) + 1] : undefined

  // Al cambiar de sección o de vista (lección, práctica), la lectura empieza arriba.
  const paneRef = useRef<HTMLDivElement>(null)
  const selectedSectionId = selected?.id
  const { pathname } = useLocation()
  // La práctica va sin índice y a todo el ancho; el estado sigue aquí igual.
  const practicing = useMatch('/learnings/:learningId/practice') !== null
  // En la práctica, la barra lateral lleva "Tu progreso" (lo pinta la vista con un portal).
  const [sideSlot, setSideSlot] = useState<HTMLElement | null>(null)
  useEffect(() => {
    if (paneRef.current) paneRef.current.scrollTop = 0
  }, [selectedSectionId, pathname])

  useBreadcrumbs([
    { label: detail.technology, to: `/learnings/${id}` },
    ...(selected ? [{ label: selected.title, to: `/learnings/${id}?s=${selected.id}` }] : []),
    ...(practicing ? [{ label: t('nav.practice') }] : []),
  ])
  // Sustituye la entrada del historial (no una por cada clic en el índice) y
  // solo cambia `?s=`: se queda en la vista actual.
  const select = useCallback(
    (sectionId: string) =>
      setSearchParams(
        (current) => {
          const params = new URLSearchParams(current)
          params.set('s', sectionId)
          return params
        },
        { replace: true },
      ),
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
  const waitingElsewhere = exercises.elsewhere.length > 0 || quiz.elsewhere.length > 0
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

  // Sin memoizar: `generation` es un objeto nuevo en cada render, así que el
  // valor del contexto también lo es. Ni él ni sus campos compuestos deben
  // usarse como dependencia de efectos en las vistas hijas.
  const plan: PlanContextValue = {
    detail,
    setDetail,
    reload,
    selected,
    selectedIsExplicit,
    next,
    select,
    planLocked,
    regenerating,
    generation,
    isProposing: exercises.has,
    setProposing: exercises.set,
    isProposingQuiz: quiz.has,
    setProposingQuiz: quiz.set,
    sideSlot: practicing ? sideSlot : null,
  }

  function onListChange(changed: LearningDetail, removedId?: string) {
    if (removedId !== undefined && removedId === selected?.id) {
      // La vecina: la que ocupa ahora su sitio, o la anterior si era la última.
      const index = Math.min(sections.indexOf(selected), changed.sections.length - 1)
      select(changed.sections[index].id)
    }
    setDetail(changed)
  }

  return (
    <div className={practicing ? 'learning-page learning-page--practice' : 'learning-page'}>
      {practicing && <div className="learning-page__side" ref={setSideSlot} />}
      {!practicing && (
        <SectionList
          sections={sections}
          exercises={detail.exercises}
          selectedId={selected?.id ?? null}
          title={detail.technology}
          repoName={detail.repoName}
          onSelect={select}
          onChange={onListChange}
          disabled={planLocked}
        />
      )}
      {/* En ventanas anchas este panel se desplaza por su cuenta, junto al índice. */}
      <div className="learning-page__pane" data-scroll-root ref={paneRef}>
        <header className="learning-page__header">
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
          <PlanContext.Provider value={plan}>
            <Outlet />
          </PlanContext.Provider>
          <div className="learning-page__footer">
            <UsageFooter plan={detail.usage} section={generation.usage} />
            <PlanActions
              learning={detail}
              exploring={exploring || reloadingAfterExploration}
              regenerating={regenerating}
              onRegeneratingChange={setRegenerating}
              onReplaced={setDetail}
            />
          </div>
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

/**
 * Secciones con una propuesta en curso: las pedidas en esta visita (siguen
 * contando al cambiar de sección) más las que el core tiene esperando sin que
 * las pidiera esta visita (se salió y se volvió a entrar), ocupadas hasta que
 * terminen.
 */
function useSectionFlags(coreIds: string[]) {
  const [mine, setMine] = useState<ReadonlySet<string>>(new Set())
  const elsewhere = coreIds.filter((s) => !mine.has(s))
  const has = useCallback(
    (sectionId: string) => mine.has(sectionId) || coreIds.includes(sectionId),
    [mine, coreIds],
  )
  const set = useCallback((sectionId: string, active: boolean) => {
    setMine((current) => {
      const next = new Set(current)
      if (active) next.add(sectionId)
      else next.delete(sectionId)
      return next
    })
  }, [])
  return { elsewhere, has, set }
}

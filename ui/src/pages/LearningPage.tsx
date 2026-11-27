import { useCallback, useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, useParams, useSearchParams } from 'react-router'
import { AppError } from '../api/client'
import { useApi } from '../api/ApiContext'
import type { LearningDetail, Usage } from '../api/types'
import ErrorMessage from '../components/ErrorMessage'
import OperationProgress from '../components/OperationProgress'
import PlanActions from '../components/PlanActions'
import SectionContent from '../components/SectionContent'
import SectionList from '../components/SectionList'
import { useOperation } from '../operations'
import { useIsFromThisVisit, useSectionGeneration } from './useSectionGeneration'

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
      return <LoadedLearning detail={load.detail} setDetail={setDetail} />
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
  const { id, sections } = detail

  const requested = searchParams.get('s')
  const selected =
    sections.find((s) => s.id === requested) ?? sections.find((s) => !s.done) ?? sections.at(0)
  const next = selected ? sections[sections.indexOf(selected) + 1] : undefined
  // Sustituye la entrada del historial: no una por cada clic en el índice.
  const select = useCallback(
    (sectionId: string) => setSearchParams({ s: sectionId }, { replace: true }),
    [setSearchParams],
  )
  // La elección por defecto se fija en la URL: marcar la sección como hecha
  // no debe saltar a la siguiente no hecha. Una sección recién quitada no
  // cuenta: la vecina ya va de camino a la URL (la navegación es una transición).
  const removedIds = useRef(new Set<string>())
  const selectedId = selected?.id
  useEffect(() => {
    if (selectedId === undefined || requested === selectedId) return
    if (requested !== null && removedIds.current.has(requested)) return
    select(selectedId)
  }, [requested, selectedId, select])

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
    if (removedId !== undefined) removedIds.current.add(removedId)
    if (removedId !== undefined && removedId === selected?.id) {
      // La vecina: la que ocupa ahora su sitio, o la anterior si era la última.
      const index = Math.min(sections.indexOf(selected), changed.sections.length - 1)
      select(changed.sections[index].id)
    }
    setDetail(changed)
  }

  return (
    <div className="learning-page">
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

      <div className="learning-page__columns">
        <SectionList
          sections={sections}
          selectedId={selected?.id ?? null}
          onSelect={select}
          onChange={onListChange}
          disabled={planLocked}
        />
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
          <PlanActions
            learning={detail}
            exploring={exploring || reloadingAfterExploration}
            regenerating={regenerating}
            onRegeneratingChange={setRegenerating}
            onReplaced={setDetail}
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

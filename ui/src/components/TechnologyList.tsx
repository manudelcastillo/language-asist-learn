import { useId, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, useNavigate } from 'react-router'
import { useApi } from '../api/ApiContext'
import type { TechKind, Technology, TechStatus } from '../api/types'
import { useOperation, useOperationDone } from '../operations'
import ErrorMessage from './ErrorMessage'
import OperationProgress from './OperationProgress'

interface Props {
  technologies: Technology[]
  /** Plan ya creado de cada tecnología: `technologyId` → `learningId`. */
  plans: Readonly<Record<string, string>>
  /** Se llama con la tecnología ya guardada tras cambiar su estado. */
  onChange(technology: Technology): void
}

/** Cambia el estado de una tecnología; `busy` mientras se guarda. */
type SetStatus = (technology: Technology, status: TechStatus) => void

/** Tecnologías que se pueden aprender por página. */
export const PAGE_SIZE = 10

/** Letras mínimas para que el buscador filtre. */
export const MIN_QUERY_LENGTH = 3

/** Tipos de tecnología, en el orden en que se ofrecen como filtro. */
const KINDS: TechKind[] = ['language', 'framework', 'tool', 'concept', 'internal']

/** Minúsculas y sin acentos, para comparar nombres. */
const normalize = (text: string) =>
  text
    .normalize('NFD')
    .replace(/\p{Diacritic}/gu, '')
    .toLowerCase()

/**
 * Tecnologías del repo en tres grupos: las que se pueden aprender (confianza
 * alta o confirmadas), las dudas sin decidir y, plegadas, las descartadas.
 * Un buscador filtra por nombre a partir de 3 letras, unos botones filtran
 * por tipo, y las que se pueden aprender van en páginas de 10.
 */
export default function TechnologyList({ technologies, plans, onChange }: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const [busyId, setBusyId] = useState<string | null>(null)
  const [error, setError] = useState<unknown>(null)
  const [query, setQuery] = useState('')
  const [page, setPage] = useState(1)
  const [kind, setKind] = useState<TechKind | null>(null)
  const searchId = useId()
  const hintId = useId()

  const setStatus: SetStatus = (technology, status) => {
    setBusyId(technology.id)
    setError(null)
    api.setTechnologyStatus(technology.id, status).then(
      (saved) => {
        setBusyId(null)
        onChange(saved)
      },
      (e: unknown) => {
        setBusyId(null)
        setError(e)
      },
    )
  }

  if (technologies.length === 0) return <p className="hint">{t('repo.tech.empty')}</p>

  const needle = normalize(query.trim())
  const filtering = needle.length >= MIN_QUERY_LENGTH
  const matching = filtering
    ? technologies.filter((tech) => normalize(tech.name).includes(needle))
    : technologies
  // Solo se ofrecen los tipos que hay; si el elegido desaparece, deja de filtrar.
  const kinds = KINDS.filter((k) => technologies.some((tech) => tech.kind === k))
  const activeKind = kind !== null && kinds.includes(kind) ? kind : null
  const visible = activeKind ? matching.filter((tech) => tech.kind === activeKind) : matching
  const choose = (next: TechKind | null) => {
    setKind(next)
    setPage(1)
  }

  const discarded = visible.filter((tech) => tech.status === 'discarded')
  const doubts = visible.filter(
    (tech) => tech.confidence === 'doubt' && tech.status === 'proposed',
  )
  const learnable = visible.filter(
    (tech) => tech.status !== 'discarded' && (tech.confidence === 'high' || tech.status === 'confirmed'),
  )
  const pages = Math.max(1, Math.ceil(learnable.length / PAGE_SIZE))
  // Si la lista encoge (filtro, descarte), la página elegida puede quedar fuera.
  const current = Math.min(page, pages)
  const shown = learnable.slice((current - 1) * PAGE_SIZE, current * PAGE_SIZE)

  return (
    <div className="tech-list">
      <div className="field tech-list__search">
        <label htmlFor={searchId}>{t('repo.tech.search')}</label>
        <input
          id={searchId}
          type="search"
          value={query}
          aria-describedby={hintId}
          onChange={(e) => {
            setQuery(e.target.value)
            setPage(1)
          }}
        />
        <span id={hintId} className="hint">
          {filtering
            ? t('repo.tech.searchResults', { count: visible.length })
            : t('repo.tech.searchHint', { min: MIN_QUERY_LENGTH })}
        </span>
      </div>
      {kinds.length > 1 && (
        <div className="filter-chips" role="group" aria-label={t('repo.tech.filterByKind')}>
          <button type="button" aria-pressed={activeKind === null} onClick={() => choose(null)}>
            {t('repo.tech.allKinds')} <span className="filter-chips__count">{matching.length}</span>
          </button>
          {kinds.map((k) => (
            <button
              key={k}
              type="button"
              aria-pressed={activeKind === k}
              onClick={() => choose(activeKind === k ? null : k)}
            >
              {t(`repo.tech.kinds.${k}`)}{' '}
              <span className="filter-chips__count">
                {matching.filter((tech) => tech.kind === k).length}
              </span>
            </button>
          ))}
        </div>
      )}
      {error !== null && <ErrorMessage error={error} />}
      {(filtering || activeKind !== null) && visible.length === 0 && (
        <p className="hint" role="status">
          {filtering
            ? t('repo.tech.noMatches', { query: query.trim() })
            : t('repo.tech.noneOfKind')}
        </p>
      )}
      {learnable.length > 0 && (
        <Group
          title={t('repo.tech.learnable')}
          footer={
            pages > 1 && (
              <nav className="pagination" aria-label={t('repo.tech.pagination')}>
                <button
                  type="button"
                  className="pagination__arrow"
                  aria-label={t('repo.tech.previous')}
                  title={t('repo.tech.previous')}
                  disabled={current === 1}
                  onClick={() => setPage(current - 1)}
                >
                  <Arrow direction="left" />
                </button>
                <span aria-live="polite">
                  {t('repo.tech.pageOf', { page: current, pages })}
                </span>
                <button
                  type="button"
                  className="pagination__arrow"
                  aria-label={t('repo.tech.next')}
                  title={t('repo.tech.next')}
                  disabled={current === pages}
                  onClick={() => setPage(current + 1)}
                >
                  <Arrow direction="right" />
                </button>
              </nav>
            )
          }
        >
          {shown.map((tech) => (
            <LearnableRow
              key={tech.id}
              technology={tech}
              planId={plans[tech.id]}
              busy={busyId === tech.id}
              setStatus={setStatus}
            />
          ))}
        </Group>
      )}
      {doubts.length > 0 && (
        <Group title={t('repo.tech.doubts')}>
          {doubts.map((tech) => (
            <Row key={tech.id} technology={tech}>
              {tech.question && <p className="tech-row__question">{tech.question}</p>}
              <div className="actions">
                <button
                  type="button"
                  disabled={busyId === tech.id}
                  onClick={() => setStatus(tech, 'confirmed')}
                >
                  {t('repo.tech.yes')}
                </button>
                <button
                  type="button"
                  disabled={busyId === tech.id}
                  onClick={() => setStatus(tech, 'discarded')}
                >
                  {t('repo.tech.no')}
                </button>
              </div>
            </Row>
          ))}
        </Group>
      )}
      {discarded.length > 0 && (
        <Group title={t('repo.tech.discarded', { count: discarded.length })} collapsed>
          {discarded.map((tech) => (
            <Row key={tech.id} technology={tech}>
              <div className="actions">
                <button
                  type="button"
                  disabled={busyId === tech.id}
                  onClick={() => setStatus(tech, 'confirmed')}
                >
                  {t('repo.tech.recover')}
                </button>
              </div>
            </Row>
          ))}
        </Group>
      )}
    </div>
  )
}

/** Flecha de la paginación. */
function Arrow({ direction }: { direction: 'left' | 'right' }) {
  return (
    <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
      <path
        d={direction === 'left' ? 'M10 3.5 5.5 8l4.5 4.5' : 'M6 3.5 10.5 8 6 12.5'}
        fill="none"
        stroke="currentColor"
        strokeWidth="1.75"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  )
}

/** Grupo con título; `collapsed`, plegable y cerrado al principio. */
function Group({
  title,
  collapsed = false,
  footer,
  children,
}: {
  title: string
  collapsed?: boolean
  /** Lo que va bajo la lista (p. ej. la paginación). */
  footer?: ReactNode
  children: ReactNode
}) {
  const titleId = useId()
  const list = <ul className="tech-list__items">{children}</ul>
  return (
    <section className="tech-list__group" aria-labelledby={titleId}>
      {collapsed ? (
        <details>
          <summary id={titleId}>{title}</summary>
          {list}
        </details>
      ) : (
        <>
          <h3 id={titleId}>{title}</h3>
          {list}
          {footer}
        </>
      )}
    </section>
  )
}

/** Una tecnología: nombre y tipo, y debajo lo que ponga cada grupo. */
function Row({ technology, children }: { technology: Technology; children: ReactNode }) {
  const { t } = useTranslation()
  const nameId = useId()
  return (
    <li className="tech-row" aria-labelledby={nameId}>
      <div className="tech-row__head">
        <span id={nameId} className="tech-row__name">
          {technology.name}
        </span>
        <span className="chip tech-row__kind">{t(`repo.tech.kinds.${technology.kind}`)}</span>
      </div>
      {children}
    </li>
  )
}

/**
 * Tecnología que se puede aprender: motivo y evidencia, "Aprender" (o "Ver
 * plan" si ya lo tiene) y "Descartar". Si "Aprender" lanza una exploración,
 * muestra su progreso y, al terminar bien, abre el plan creado.
 */
function LearnableRow({
  technology,
  planId,
  busy,
  setStatus,
}: {
  technology: Technology
  planId: string | undefined
  busy: boolean
  setStatus: SetStatus
}) {
  const { t } = useTranslation()
  const api = useApi()
  const navigate = useNavigate()
  const explore = useOperation({ kind: 'explore', technologyId: technology.id })
  const [starting, setStarting] = useState(false)
  const [error, setError] = useState<unknown>(null)
  const exploring = explore?.status === 'running'

  useOperationDone(explore, (op) => {
    if (op.learningId !== null) navigate(`/learnings/${op.learningId}`)
  })

  async function learn() {
    setStarting(true)
    setError(null)
    try {
      const started = await api.startLearning({ technologyId: technology.id })
      if (started.learningId !== null) {
        navigate(`/learnings/${started.learningId}`)
        return
      }
      // Si no, la exploración llega por eventos y el progreso sale en la fila.
      setStarting(false)
    } catch (e) {
      setError(e)
      setStarting(false)
    }
  }

  const locked = busy || starting || exploring
  return (
    <Row technology={technology}>
      {technology.reason && <p className="tech-row__reason">{technology.reason}</p>}
      {technology.evidence.length > 0 && (
        <ul className="chip-list" aria-label={t('repo.tech.evidence')}>
          {technology.evidence.map((path) => (
            <li key={path}>
              <code>{path}</code>
            </li>
          ))}
        </ul>
      )}
      {explore && (
        <OperationProgress
          operation={explore}
          onCancel={() => {
            api.cancelOperation(explore.id).catch((e: unknown) => setError(e))
          }}
        />
      )}
      {starting && <p role="status">{t('repo.tech.generating')}</p>}
      {error !== null && <ErrorMessage error={error} />}
      <div className="actions">
        {planId !== undefined ? (
          <Link to={`/learnings/${planId}`} className="button button--primary">
            {t('repo.tech.viewPlan')}
          </Link>
        ) : (
          <button
            type="button"
            className="button--primary"
            disabled={locked}
            onClick={() => void learn()}
          >
            {t('repo.tech.learn')}
          </button>
        )}
        <button type="button" disabled={locked} onClick={() => setStatus(technology, 'discarded')}>
          {t('repo.tech.discard')}
        </button>
      </div>
    </Row>
  )
}

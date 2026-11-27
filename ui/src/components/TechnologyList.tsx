import { useId, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, useNavigate } from 'react-router'
import { useApi } from '../api/ApiContext'
import type { Technology, TechStatus } from '../api/types'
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

/**
 * Tecnologías del repo en tres grupos: las que se pueden aprender (confianza
 * alta o confirmadas), las dudas sin decidir y, plegadas, las descartadas.
 */
export default function TechnologyList({ technologies, plans, onChange }: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const [busyId, setBusyId] = useState<string | null>(null)
  const [error, setError] = useState<unknown>(null)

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

  const discarded = technologies.filter((tech) => tech.status === 'discarded')
  const doubts = technologies.filter(
    (tech) => tech.confidence === 'doubt' && tech.status === 'proposed',
  )
  const learnable = technologies.filter(
    (tech) => tech.status !== 'discarded' && (tech.confidence === 'high' || tech.status === 'confirmed'),
  )

  return (
    <div className="tech-list">
      {error !== null && <ErrorMessage error={error} />}
      {learnable.length > 0 && (
        <Group title={t('repo.tech.learnable')}>
          {learnable.map((tech) => (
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

/** Grupo con título; `collapsed`, plegable y cerrado al principio. */
function Group({
  title,
  collapsed = false,
  children,
}: {
  title: string
  collapsed?: boolean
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
        <span className="tech-row__kind">{t(`repo.tech.kinds.${technology.kind}`)}</span>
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

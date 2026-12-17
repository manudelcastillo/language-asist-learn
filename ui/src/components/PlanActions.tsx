import { ICON } from './icon'
import { RefreshCw, ScanSearch, Trash2 } from 'lucide-react'
import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, useNavigate } from 'react-router'
import { toast } from 'sonner'
import { useApi } from '../api/ApiContext'
import type { LearningDetail, OperationKind, Repo } from '../api/types'
import ConfirmButton from './ConfirmButton'
import ErrorMessage from './ErrorMessage'
import { withLosingSection } from './losingSection'
import { useOperations } from '../operations'

interface Props {
  learning: LearningDetail
  /** Se está explorando el repo del plan. */
  exploring: boolean
  /** Se está regenerando el plan (lo lleva la página, que bloquea el resto). */
  regenerating: boolean
  onRegeneratingChange(regenerating: boolean): void
  /** El plan regenerado. */
  onReplaced(detail: LearningDetail): void
}

/** Operaciones de ejercicio que impiden regenerar el plan o volver a explorar. */
const EXERCISE_KINDS: OperationKind[] = ['prepare', 'run', 'check', 'hint', 'review']

/** Repo del plan, para saber si hay permiso para volver a explorar. */
type RepoState = { repoId: string; repo: Repo | null }

/**
 * Acciones sobre el plan entero: regenerarlo (espera a la IA), volver a
 * explorar su repo (solo si tiene; exige permiso) y borrarlo. Si el plan es
 * de un repo pero no tiene notas, avisa de que se creó sin explorarlo.
 */
export default function PlanActions({
  learning,
  exploring,
  regenerating,
  onRegeneratingChange,
  onReplaced,
}: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const navigate = useNavigate()
  const { id, repoId } = learning
  const [loadedRepo, setLoadedRepo] = useState<RepoState | null>(null)
  const [starting, setStarting] = useState(false)
  const [deleting, setDeleting] = useState(false)
  const [error, setError] = useState<unknown>(null)

  useEffect(() => {
    if (repoId === null) return
    let cancelled = false
    api.getRepo(repoId).then(
      (repo) => {
        if (!cancelled) setLoadedRepo({ repoId, repo })
      },
      () => {
        if (!cancelled) setLoadedRepo({ repoId, repo: null })
      },
    )
    return () => {
      cancelled = true
    }
  }, [api, repoId])

  const repoState = repoId !== null && loadedRepo?.repoId === repoId ? loadedRepo : null
  const granted = repoState?.repo?.permissionGrantedAt != null
  const busy = regenerating || deleting
  // El core rechaza regenerar o volver a explorar mientras un ejercicio del plan trabaja.
  const exerciseRunning = useOperations().some(
    (op) =>
      op.status === 'running' &&
      op.learningId === id &&
      op.exerciseId !== null &&
      EXERCISE_KINDS.includes(op.kind),
  )
  const exercisesLosingSection = learning.exercises.filter((e) => e.sectionId !== null).length

  async function regenerate() {
    onRegeneratingChange(true)
    setError(null)
    try {
      onReplaced(await api.regeneratePlan(id))
      toast.success(t('learning.plan.regenerated'))
    } catch (e) {
      setError(e)
    } finally {
      onRegeneratingChange(false)
    }
  }

  async function reexplore() {
    setStarting(true)
    setError(null)
    try {
      await api.reexploreLearning(id)
    } catch (e) {
      setError(e)
    } finally {
      setStarting(false)
    }
  }

  async function remove() {
    setDeleting(true)
    setError(null)
    try {
      await api.deleteLearning(id)
      toast.success(t('learning.plan.deleted'))
      navigate('/')
    } catch (e) {
      setError(e)
      setDeleting(false)
    }
  }

  return (
    <section className="plan-actions" aria-label={t('learning.plan.actions')}>
      {error !== null && <ErrorMessage error={error} />}
      {repoId !== null && !learning.hasRepoNotes && (
        <p role="note" className="hint">
          {t('learning.plan.notExplored')}
        </p>
      )}
      <div className="actions">
        <ConfirmButton
          icon={<RefreshCw {...ICON} />}
          label={t('learning.plan.regenerate')}
          message={withLosingSection(t('learning.plan.regenerateConfirm'), exercisesLosingSection, t)}
          disabled={busy || exploring || exerciseRunning}
          onConfirm={() => void regenerate()}
        />
        {repoId !== null && (
          <ConfirmButton
            icon={<ScanSearch {...ICON} />}
            label={t('learning.plan.reexplore')}
            message={withLosingSection(t('learning.plan.reexploreConfirm'), exercisesLosingSection, t)}
            disabled={busy || exploring || exerciseRunning || starting || !granted}
            onConfirm={() => void reexplore()}
          />
        )}
        <ConfirmButton
          icon={<Trash2 {...ICON} />}
          label={t('learning.plan.delete')}
          message={t('learning.plan.deleteConfirm')}
          disabled={busy}
          onConfirm={() => void remove()}
        />
      </div>
      {exerciseRunning && (
        <p role="note" className="hint">
          {t('learning.plan.exerciseBusy')}
        </p>
      )}
      {repoState && !granted && (
        <p role="note" className="hint">
          {repoState.repo
            ? t('learning.plan.reexploreNoPermission')
            : t('learning.plan.repoUnavailable')}{' '}
          {repoState.repo && <Link to={`/repos/${repoId}`}>{t('learning.plan.repoLink')}</Link>}
        </p>
      )}
    </section>
  )
}

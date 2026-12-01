import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'
import { useApi } from '../api/ApiContext'
import type { Direction, Exercise, LearningDetail, Section } from '../api/types'
import ConfirmButton from './ConfirmButton'
import ErrorMessage from './ErrorMessage'
import { withLosingSection } from './losingSection'
import RowMenu from './RowMenu'

interface Props {
  /** Ordenadas por `position`. */
  sections: Section[]
  selectedId: string | null
  /** Tecnología del plan: el título de la tarjeta. */
  title: string
  /** Repo del plan, bajo el título. */
  repoName: string | null
  /** Ejercicios del plan: dan el "superados/total" de cada sección y avisan al quitarla. */
  exercises?: Exercise[]
  onSelect(sectionId: string): void
  /** El detalle guardado tras mover o quitar; `removedId`, la sección quitada. */
  onChange(detail: LearningDetail, removedId?: string): void
  /** Sin reordenar ni quitar (p. ej. mientras se explora el repo); elegir sigue activo. */
  disabled?: boolean
}

/**
 * Tarjeta del plan: tecnología, repo, barra de progreso y las secciones como
 * filas ("N · Título"): la hecha en verde, la elegida resaltada
 * (`aria-current`). Por sección, "superados/total" de sus ejercicios y un
 * menú flotante (visible con hover, foco o en la elegida) para subirla,
 * bajarla o quitarla (con confirmación).
 */
export default function SectionList({
  sections,
  selectedId,
  title,
  repoName,
  exercises = [],
  onSelect,
  onChange,
  disabled = false,
}: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>(null)
  const done = sections.filter((s) => s.done).length
  const locked = disabled || busy

  function run(action: Promise<LearningDetail>, removedId?: string) {
    setBusy(true)
    setError(null)
    action.then(
      (detail) => {
        setBusy(false)
        onChange(detail, removedId)
        if (removedId) toast.success(t('learning.sections.removed'))
      },
      (e: unknown) => {
        setBusy(false)
        setError(e)
      },
    )
  }

  const move = (section: Section, direction: Direction) =>
    run(api.moveSection(section.id, direction))
  const exercisesOf = (section: Section) => exercises.filter((e) => e.sectionId === section.id)
  const remove = (section: Section) => run(api.removeSection(section.id), section.id)

  return (
    <nav className="section-list card" aria-label={t('learning.sections.title')}>
      <h2 className="section-list__title">{title}</h2>
      {repoName !== null && <p className="section-list__repo">{t('learning.repo', { name: repoName })}</p>}
      <div
        className="progress"
        role="progressbar"
        aria-label={t('home.learnings.progress', { technology: title })}
        aria-valuemin={0}
        aria-valuemax={sections.length}
        aria-valuenow={done}
      >
        <div
          className="progress__fill"
          style={{ width: `${sections.length === 0 ? 0 : (done / sections.length) * 100}%` }}
        />
      </div>
      <p className="section-list__progress">
        {t('learning.sections.progress', { done, total: sections.length })}
      </p>
      {error !== null && <ErrorMessage error={error} />}
      <ol className="section-list__items">
        {sections.map((section, index) => {
          const selected = section.id === selectedId
          const sectionExercises = exercisesOf(section)
          const passed = sectionExercises.filter((e) => e.status === 'passed').length
          return (
            <li
              key={section.id}
              className={`section-list__item${selected ? ' section-list__item--selected' : ''}${section.done ? ' section-list__item--done' : ''}`}
            >
              <button
                type="button"
                className="section-list__select"
                aria-current={selected ? 'true' : undefined}
                onClick={() => onSelect(section.id)}
              >
                <span className="section-list__number">{section.position} ·</span>{' '}
                <span className="section-list__name">{section.title}</span>
                {sectionExercises.length > 0 && (
                  <span
                    className="section-list__exercises"
                    role="img"
                    aria-label={t('learning.sections.exercisesDone', {
                      done: passed,
                      count: sectionExercises.length,
                    })}
                  >
                    {passed}/{sectionExercises.length}
                  </span>
                )}
                {section.done && (
                  <span
                    className="section-list__done visually-hidden"
                    role="img"
                    aria-label={t('learning.sections.done')}
                  />
                )}
              </button>
              <RowMenu label={t('learning.sections.options', { position: section.position })}>
                {(close) => (
                  <>
                    <button
                      type="button"
                      disabled={locked || index === 0}
                      onClick={() => {
                        close()
                        move(section, 'up')
                      }}
                    >
                      {t('learning.sections.up')}
                    </button>
                    <button
                      type="button"
                      disabled={locked || index === sections.length - 1}
                      onClick={() => {
                        close()
                        move(section, 'down')
                      }}
                    >
                      {t('learning.sections.down')}
                    </button>
                    <ConfirmButton
                      label={t('learning.sections.remove')}
                      message={withLosingSection(
                        t('learning.sections.removeConfirm', { title: section.title }),
                        sectionExercises.length,
                        t,
                      )}
                      disabled={locked || sections.length === 1}
                      onConfirm={() => remove(section)}
                    />
                  </>
                )}
              </RowMenu>
            </li>
          )
        })}
      </ol>
    </nav>
  )
}

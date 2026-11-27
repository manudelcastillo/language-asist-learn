import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'
import { useApi } from '../api/ApiContext'
import type { Direction, Exercise, LearningDetail, Section } from '../api/types'
import ConfirmButton from './ConfirmButton'
import ErrorMessage from './ErrorMessage'
import { withLosingSection } from './losingSection'
import SectionMenu from './SectionMenu'

interface Props {
  /** Ordenadas por `position`. */
  sections: Section[]
  selectedId: string | null
  /** Ejercicios del plan: dan el "superados/total" de cada sección y avisan al quitarla. */
  exercises?: Exercise[]
  onSelect(sectionId: string): void
  /** El detalle guardado tras mover o quitar; `removedId`, la sección quitada. */
  onChange(detail: LearningDetail, removedId?: string): void
  /** Sin reordenar ni quitar (p. ej. mientras se explora el repo); elegir sigue activo. */
  disabled?: boolean
}

/**
 * Índice del plan: secciones numeradas con su marca de hecha, la elegida
 * resaltada (`aria-current`), "hechas/total" al pie y, por sección, un menú
 * flotante para subirla, bajarla o quitarla (con confirmación).
 */
export default function SectionList({
  sections,
  selectedId,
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
    <nav className="section-list" aria-label={t('learning.sections.title')}>
      <h2 className="section-list__title">{t('learning.sections.title')}</h2>
      {error !== null && <ErrorMessage error={error} />}
      <ol className="section-list__items">
        {sections.map((section, index) => {
          const selected = section.id === selectedId
          const sectionExercises = exercisesOf(section)
          const passed = sectionExercises.filter((e) => e.status === 'passed').length
          return (
            <li
              key={section.id}
              className={`section-list__item${selected ? ' section-list__item--selected' : ''}`}
            >
              <button
                type="button"
                className="section-list__select"
                aria-current={selected ? 'true' : undefined}
                onClick={() => onSelect(section.id)}
              >
                <span className="section-list__number">{section.position}</span>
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
                  <span className="section-list__done" role="img" aria-label={t('learning.sections.done')}>
                    ✓
                  </span>
                )}
              </button>
              <SectionMenu label={t('learning.sections.options', { position: section.position })}>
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
              </SectionMenu>
            </li>
          )
        })}
      </ol>
      <p className="section-list__progress">
        {t('learning.sections.progress', { done, total: sections.length })}
      </p>
    </nav>
  )
}

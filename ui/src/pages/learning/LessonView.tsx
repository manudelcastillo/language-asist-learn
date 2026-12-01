import { useTranslation } from 'react-i18next'
import OrphanExercises from '../../components/OrphanExercises'
import SectionContent from '../../components/SectionContent'
import { usePlan } from './PlanContext'

/** Vista de lección del plan: la sección elegida y los ejercicios sin sección. La práctica tiene su vista. */
export default function LessonView() {
  const { t } = useTranslation()
  const {
    detail,
    setDetail,
    reload,
    selected,
    next,
    select,
    planLocked,
    regenerating,
    generation,
  } = usePlan()

  return (
    <>
      {selected ? (
        <SectionContent
          section={selected}
          total={detail.sections.length}
          language={detail.language}
          generation={generation}
          generationLocked={planLocked}
          locked={regenerating}
          onChange={setDetail}
          onNext={next ? () => select(next.id) : undefined}
          practicePath={`/learnings/${detail.id}/practice?s=${selected.id}`}
        />
      ) : (
        <>
          <h1>{detail.technology}</h1>
          <p className="hint">{t('learning.section.empty')}</p>
        </>
      )}
      <OrphanExercises
        exercises={detail.exercises.filter((e) => e.sectionId === null)}
        onChange={() => reload()}
      />
    </>
  )
}

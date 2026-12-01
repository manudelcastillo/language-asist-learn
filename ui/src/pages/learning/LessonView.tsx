import { useTranslation } from 'react-i18next'
import OrphanExercises from '../../components/OrphanExercises'
import PracticeBlock from '../../components/PracticeBlock'
import SectionContent from '../../components/SectionContent'
import { usePlan } from './PlanContext'

/** Vista de lección del plan: la sección elegida y sus ejercicios. */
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
    isProposing,
    setProposing,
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
          onProposingChange={(active) => setProposing(selected.id, active)}
          onChange={() => reload()}
        />
      )}
      <OrphanExercises
        exercises={detail.exercises.filter((e) => e.sectionId === null)}
        onChange={() => reload()}
      />
    </>
  )
}

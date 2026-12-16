import { createContext, useContext } from 'react'
import type { LearningDetail, Section } from '../../api/types'
import type { SectionGeneration } from '../useSectionGeneration'

/**
 * Lo que la página del plan comparte con sus vistas (lección, práctica). El
 * estado vive en la página, que sigue montada al cambiar de vista: el trabajo
 * de IA en curso no se pierde ni se lanza dos veces.
 */
export interface PlanContextValue {
  detail: LearningDetail
  setDetail(detail: LearningDetail): void
  /** Vuelve a leer el plan. */
  reload(onSettled?: () => void): void
  /** Sección elegida por `?s=`, o la de por defecto; `undefined` si el plan no tiene secciones. */
  selected: Section | undefined
  /** `?s=` nombra una sección que existe (la práctica lo exige; la lección no). */
  selectedIsExplicit: boolean
  next: Section | undefined
  /** Cambia `?s=` sustituyendo la entrada del historial, en la vista actual. */
  select(sectionId: string): void
  /** Se explora, se regenera el plan o se relee tras explorar. */
  planLocked: boolean
  regenerating: boolean
  generation: SectionGeneration
  isProposing(sectionId: string): boolean
  setProposing(sectionId: string, active: boolean): void
  /** Lo mismo para las rondas de preguntas. */
  isProposingQuiz(sectionId: string): boolean
  setProposingQuiz(sectionId: string, active: boolean): void
  /** Hueco de la barra lateral en la práctica (donde va "Tu progreso"); `null` en la lección. */
  sideSlot: HTMLElement | null
}

export const PlanContext = createContext<PlanContextValue | null>(null)

/** El estado del plan, para las vistas hijas de su página. */
export function usePlan(): PlanContextValue {
  const plan = useContext(PlanContext)
  if (!plan) throw new Error('usePlan debe usarse dentro de <PlanContext.Provider>')
  return plan
}

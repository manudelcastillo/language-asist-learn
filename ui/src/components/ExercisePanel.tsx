import { useId, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'

/** Una pestaña del panel: su clave de traducción (`exercise.panel.<id>`) y su contenido. */
export interface PanelTab {
  id: string
  content: ReactNode
  /** Clase extra de su zona (p. ej. la conversación, que se desplaza por su cuenta). */
  className?: string
}

interface Props {
  tabs: PanelTab[]
  selectedId: string
  onSelect(id: string): void
}

/**
 * Panel derecho del ejercicio, con pestañas (enunciado, pistas, revisión).
 * Todas siguen montadas aunque no se vean: cambiar de pestaña no pierde lo
 * escrito ni lo que se está recibiendo.
 */
export default function ExercisePanel({ tabs, selectedId, onSelect }: Props) {
  const { t } = useTranslation()
  const baseId = useId()
  const selected = tabs.find((tab) => tab.id === selectedId) ?? tabs[0]
  const tabId = (id: string) => `${baseId}-tab-${id}`
  const panelId = (id: string) => `${baseId}-panel-${id}`

  return (
    <aside className="exercise-panel" aria-label={t('exercise.panel.label')}>
      <div role="tablist" className="panel-tabs">
        {tabs.map((tab) => (
          <button
            key={tab.id}
            type="button"
            role="tab"
            id={tabId(tab.id)}
            className="panel-tabs__tab"
            aria-selected={tab.id === selected.id}
            aria-controls={panelId(tab.id)}
            tabIndex={tab.id === selected.id ? 0 : -1}
            onClick={() => onSelect(tab.id)}
          >
            {t(`exercise.panel.${tab.id}`)}
          </button>
        ))}
      </div>
      {tabs.map((tab) => (
        <div
          key={tab.id}
          role="tabpanel"
          id={panelId(tab.id)}
          aria-labelledby={tabId(tab.id)}
          className={tab.className ? `exercise-panel__body ${tab.className}` : 'exercise-panel__body'}
          hidden={tab.id !== selected.id}
          data-scroll-root
        >
          {tab.content}
        </div>
      ))}
    </aside>
  )
}

import { useId, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import Markdown from './Markdown'

/** Una pestaña del panel: su clave de traducción (`exercise.panel.<id>`) y su contenido. */
interface PanelTab {
  id: string
  content: ReactNode
}

/**
 * Panel derecho del ejercicio, con pestañas. Por ahora solo el enunciado;
 * las demás (pistas, revisión) se añaden a la lista de `tabs`.
 */
export default function ExercisePanel({ statement }: { statement: string }) {
  const { t } = useTranslation()
  const baseId = useId()
  const tabs: PanelTab[] = [{ id: 'statement', content: <Markdown source={statement} headingOffset={1} /> }]
  const [selectedId, setSelectedId] = useState(tabs[0].id)
  const selected = tabs.find((tab) => tab.id === selectedId) ?? tabs[0]
  const tabId = (id: string) => `${baseId}-tab-${id}`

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
            aria-controls={`${baseId}-panel`}
            tabIndex={tab.id === selected.id ? 0 : -1}
            onClick={() => setSelectedId(tab.id)}
          >
            {t(`exercise.panel.${tab.id}`)}
          </button>
        ))}
      </div>
      <div
        role="tabpanel"
        id={`${baseId}-panel`}
        aria-labelledby={tabId(selected.id)}
        className="exercise-panel__body"
        data-scroll-root
      >
        {selected.content}
      </div>
    </aside>
  )
}

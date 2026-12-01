import {
  autoUpdate,
  flip,
  FloatingFocusManager,
  offset,
  shift,
  useClick,
  useDismiss,
  useFloating,
  useInteractions,
  useRole,
} from '@floating-ui/react'
import { useId, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'
import { useApi } from '../api/ApiContext'
import type { Section } from '../api/types'
import ErrorMessage from './ErrorMessage'
import { notifyReviewChanged } from './reviewEvents'
import InlineCode from './InlineCode'

interface Props {
  section: Section
}

/**
 * "Me cuesta": botón tenue de la lección que abre un panel flotante para
 * apuntar a los repasos los conceptos clave que no quedan claros, con una
 * nota opcional. No lanza nada de IA por sí solo más allá de lo que hace
 * `addSectionConcepts` (escribir las tarjetas de los conceptos nuevos).
 */
export default function StruggleButton({ section }: Props) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const titleId = useId()
  const { refs, floatingStyles, context } = useFloating({
    open,
    onOpenChange: setOpen,
    placement: 'top-start',
    strategy: 'fixed',
    middleware: [offset(4), flip({ padding: 8 }), shift({ padding: 8 })],
    whileElementsMounted: autoUpdate,
  })
  const { getReferenceProps, getFloatingProps } = useInteractions([
    useClick(context),
    useDismiss(context),
    useRole(context, { role: 'dialog' }),
  ])

  return (
    <>
      <button
        ref={refs.setReference}
        type="button"
        className="button--quiet"
        aria-haspopup="dialog"
        aria-expanded={open}
        {...getReferenceProps()}
      >
        {t('review.struggle.button')}
      </button>
      {open && (
        <FloatingFocusManager context={context} initialFocus={0}>
          <div
            ref={refs.setFloating}
            className="struggle-panel"
            style={floatingStyles}
            aria-labelledby={titleId}
            {...getFloatingProps()}
          >
            <StrugglePanel section={section} titleId={titleId} close={() => setOpen(false)} />
          </div>
        </FloatingFocusManager>
      )}
    </>
  )
}

/** El contenido del panel; vive solo mientras está abierto, así empieza siempre en blanco. */
function StrugglePanel({
  section,
  titleId,
  close,
}: {
  section: Section
  titleId: string
  close: () => void
}) {
  const { t } = useTranslation()
  const api = useApi()
  const noteId = useId()
  const [picked, setPicked] = useState<string[]>([])
  const [note, setNote] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>(null)
  const text = note.trim()

  function toggle(concept: string) {
    setPicked((current) =>
      current.includes(concept) ? current.filter((c) => c !== concept) : [...current, concept],
    )
  }

  async function submit() {
    if (busy) return
    setBusy(true)
    setError(null)
    try {
      await api.addSectionConcepts(section.id, picked, text === '' ? null : text)
      close()
      toast.success(t('review.struggle.added'))
      notifyReviewChanged()
    } catch (failure) {
      setError(failure)
      setBusy(false)
    }
  }

  return (
    <>
      <h3 id={titleId} className="struggle-panel__title">
        {t('review.struggle.title')}
      </h3>
      {section.concepts.length > 0 && (
        <div className="filter-chips" role="group" aria-label={t('review.struggle.concepts')}>
          {section.concepts.map((concept) => (
            <button
              key={concept}
              type="button"
              aria-pressed={picked.includes(concept)}
              onClick={() => toggle(concept)}
            >
              {/* Un solo hijo: el botón es flex y partiría el texto y el código en columnas. */}
              <span>
                <InlineCode text={concept} />
              </span>
            </button>
          ))}
        </div>
      )}
      <label htmlFor={noteId} className="struggle-panel__label">
        {t('review.struggle.note')}
      </label>
      <textarea
        id={noteId}
        rows={3}
        value={note}
        onChange={(event) => setNote(event.target.value)}
      />
      {error !== null && <ErrorMessage error={error} />}
      <button
        type="button"
        className="button--primary"
        disabled={busy || (picked.length === 0 && text === '')}
        aria-busy={busy}
        onClick={() => void submit()}
      >
        {t('review.struggle.add')}
      </button>
    </>
  )
}

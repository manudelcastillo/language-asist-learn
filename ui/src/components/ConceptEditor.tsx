import { useId, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useApi } from '../api/ApiContext'
import type { CardInput, Concept } from '../api/types'
import { useOperation } from '../operations'
import ErrorMessage from './ErrorMessage'

/** `review::MAX_CARDS` */
const MAX_CARDS = 3

interface Props {
  concept: Concept
  /** Tras guardar, con el concepto ya actualizado. */
  onSaved(concept: Concept): void
  onCancel(): void
}

/**
 * Edición de un concepto: nombre, nota y (solo los teóricos) de 1 a 3
 * tarjetas. Las tarjetas solo se envían si han cambiado: guardarlas a mano
 * cancela la generación en curso, y quien edita solo el nombre no debe
 * cancelarla. Si hay una en curso, se avisa.
 */
export default function ConceptEditor({ concept, onSaved, onCancel }: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const id = useId()
  const generating = useOperation({ kind: 'cards', conceptId: concept.id })?.status === 'running'
  // Las tarjetas al abrir: si el concepto cambia por debajo, no se cree que se han editado.
  const [original] = useState<CardInput[]>(() =>
    [...concept.cards]
      .sort((a, b) => a.position - b.position)
      .map((c) => ({ question: c.question, answer: c.answer })),
  )
  const [name, setName] = useState(concept.name)
  const [note, setNote] = useState(concept.note ?? '')
  const [cards, setCards] = useState<CardInput[]>(original)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>(null)

  const theory = concept.kind === 'theory'
  const cardsChanged = JSON.stringify(cards) !== JSON.stringify(original)
  // Una tarjeta a medias no se puede guardar; una del todo vacía se descarta.
  const half = cards.some((c) => (c.question.trim() === '') !== (c.answer.trim() === ''))
  const valid = name.trim() !== '' && !half

  const setCard = (index: number, patch: Partial<CardInput>) =>
    setCards((all) => all.map((c, i) => (i === index ? { ...c, ...patch } : c)))

  async function save() {
    if (busy || !valid) return
    setBusy(true)
    setError(null)
    try {
      const trimmedNote = note.trim()
      let saved = await api.updateConcept(concept.id, name.trim(), trimmedNote === '' ? null : trimmedNote)
      if (theory && cardsChanged) {
        const filled = cards.filter((c) => c.question.trim() !== '' || c.answer.trim() !== '')
        saved = await api.setConceptCards(concept.id, filled)
      }
      onSaved(saved)
    } catch (failure) {
      setError(failure)
      setBusy(false)
    }
  }

  return (
    <form
      className="concept-editor"
      aria-label={t('review.concepts.edit')}
      onSubmit={(event) => {
        event.preventDefault()
        void save()
      }}
    >
      <label className="field" htmlFor={`${id}-name`}>
        {t('review.concepts.editor.name')}
        <input id={`${id}-name`} value={name} onChange={(e) => setName(e.target.value)} />
      </label>
      <label className="field" htmlFor={`${id}-note`}>
        {t('review.concepts.editor.note')}
        <textarea id={`${id}-note`} value={note} onChange={(e) => setNote(e.target.value)} />
      </label>
      {theory && (
        <fieldset className="concept-editor__cards">
          <legend>{t('review.concepts.editor.cards')}</legend>
          {generating && (
            <p className="warning-message" role="note">
              {t('review.concepts.editor.generating')}
            </p>
          )}
          {cards.map((card, index) => (
            <div key={index} className="concept-editor__card">
              <label className="field" htmlFor={`${id}-q${index}`}>
                {t('review.concepts.editor.question', { n: index + 1 })}
                <textarea
                  id={`${id}-q${index}`}
                  value={card.question}
                  onChange={(e) => setCard(index, { question: e.target.value })}
                />
              </label>
              <label className="field" htmlFor={`${id}-a${index}`}>
                {t('review.concepts.editor.answer', { n: index + 1 })}
                <textarea
                  id={`${id}-a${index}`}
                  value={card.answer}
                  onChange={(e) => setCard(index, { answer: e.target.value })}
                />
              </label>
              <button
                type="button"
                className="button--quiet"
                onClick={() => setCards((all) => all.filter((_, i) => i !== index))}
              >
                {t('review.concepts.editor.removeCard', { n: index + 1 })}
              </button>
            </div>
          ))}
          {cards.length < MAX_CARDS && (
            <div className="actions">
              <button
                type="button"
                onClick={() => setCards((all) => [...all, { question: '', answer: '' }])}
              >
                {t('review.concepts.editor.addCard')}
              </button>
            </div>
          )}
        </fieldset>
      )}
      {error !== null && <ErrorMessage error={error} />}
      <div className="actions">
        <button type="submit" className="button--primary" disabled={busy || !valid}>
          {t('review.concepts.editor.save')}
        </button>
        <button type="button" disabled={busy} onClick={onCancel}>
          {t('review.concepts.editor.cancel')}
        </button>
      </div>
    </form>
  )
}

import { useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { useApi } from '../api/ApiContext'
import type { ExerciseDetail } from '../api/types'
import { useTextStream } from '../operations'
import { useExerciseAction } from '../pages/useExerciseAction'
import AiNoticeDialog from './AiNoticeDialog'
import ErrorMessage from './ErrorMessage'
import Markdown from './Markdown'
import StreamingMarkdown from './StreamingMarkdown'
import { useAiNotice } from './aiNotice'
import { SendHorizontal } from 'lucide-react'
import { ICON } from './icon'

/** Como mucho, caracteres de un mensaje (lo mismo que exige el core). */
const MAX_MESSAGE_CHARS = 4000
/** A partir de aquí se ve el contador. */
const COUNTER_FROM = 3600
/** Distancia al final por debajo de la cual la conversación sigue a lo nuevo. */
const STICK_THRESHOLD_PX = 24

const QUICK_PROMPTS = ['hint', 'error'] as const

interface Props {
  exercise: ExerciseDetail
  /** Guarda lo pendiente; devuelve lo que no se ha podido guardar. */
  save(): Promise<string[]>
  onReload(): Promise<unknown>
}

/**
 * Pistas del tutor: la conversación guardada, la respuesta en curso en
 * streaming (con Cancelar) y el cuadro para preguntar (Intro envía,
 * Mayús+Intro salta de línea), con dos atajos. Cada envío es una llamada de
 * pago a la IA: solo al pedirlo, una vez, y con el aviso de la primera vez.
 */
export default function TutorChat({ exercise, save, onReload }: Props) {
  const { t } = useTranslation()
  const api = useApi()
  const notice = useAiNotice()
  const [draft, setDraft] = useState('')
  const hint = useExerciseAction({
    exerciseId: exercise.id,
    kind: 'hint',
    save,
    // Terminada, fallida o cancelada: la respuesta (o el mensaje del usuario) ya está guardada.
    onFinished: () => void onReload(),
  })
  const stream = useTextStream(hint.running ? hint.operation?.id : undefined)
  const blocked = hint.busy || !hint.loaded || notice.asking

  function send(text: string, fromDraft: boolean) {
    const message = text.trim()
    if (message === '' || blocked) return
    notice.confirm(() => {
      void hint.start(() => api.startHint(exercise.id, message)).then((started) => {
        if (!started) return
        if (fromDraft) setDraft('')
        // El core ya ha guardado el mensaje del usuario.
        void onReload()
      })
    })
  }

  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key !== 'Enter' || event.shiftKey || event.nativeEvent.isComposing) return
    event.preventDefault()
    send(draft, true)
  }

  return (
    <div className="tutor-chat">
      <Conversation exercise={exercise} running={hint.running} stream={stream} />
      {hint.running && (
        <div className="actions">
          <button type="button" disabled={hint.cancelling} onClick={hint.cancel}>
            {t('operation.cancel')}
          </button>
        </div>
      )}
      {hint.unsaved.length > 0 && (
        <p role="alert" className="error-message">
          {t('exercise.unsaved', { files: hint.unsaved.join(', ') })}
        </p>
      )}
      {hint.error !== null && <ErrorMessage error={hint.error} />}
      <AiNoticeDialog notice={notice} />
      <form
        className="tutor-chat__form"
        onSubmit={(event) => {
          event.preventDefault()
          send(draft, true)
        }}
      >
        <div className="tutor-chat__quick">
          {QUICK_PROMPTS.map((key) => (
            <button key={key} type="button" disabled={blocked} onClick={() => send(t(`exercise.chat.quick.${key}`), false)}>
              {t(`exercise.chat.quick.${key}`)}
            </button>
          ))}
        </div>
        <textarea
          aria-label={t('exercise.chat.input')}
          placeholder={t('exercise.chat.placeholder')}
          rows={3}
          maxLength={MAX_MESSAGE_CHARS}
          value={draft}
          disabled={blocked}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={onKeyDown}
        />
        <div className="tutor-chat__send">
          {draft.length >= COUNTER_FROM && (
            <span className="tutor-chat__counter">
              {t('exercise.chat.counter', { count: draft.length, max: MAX_MESSAGE_CHARS })}
            </span>
          )}
          <button type="submit" className="button--primary" disabled={blocked}>
            {hint.starting ? <span className="spinner" aria-hidden="true" /> : <SendHorizontal {...ICON} />}
            {t('exercise.chat.send')}
          </button>
        </div>
      </form>
    </div>
  )
}

/**
 * Los mensajes y la respuesta en curso. Baja sola al llegar algo nuevo,
 * salvo que el usuario haya subido a leer.
 */
function Conversation({ exercise, running, stream }: { exercise: ExerciseDetail; running: boolean; stream: string }) {
  const { t } = useTranslation()
  const logRef = useRef<HTMLDivElement>(null)
  const stick = useRef(true)

  useLayoutEffect(() => {
    const log = logRef.current
    if (log && stick.current) log.scrollTop = log.scrollHeight
  }, [exercise.messages.length, stream, running])

  function onScroll() {
    const log = logRef.current
    if (!log) return
    stick.current = log.scrollHeight - log.scrollTop - log.clientHeight < STICK_THRESHOLD_PX
  }

  return (
    <div
      ref={logRef}
      role="log"
      aria-live="polite"
      aria-label={t('exercise.chat.label')}
      className="tutor-chat__log"
      data-scroll-root
      onScroll={onScroll}
    >
      {exercise.messages.length === 0 && !running && <p className="hint">{t('exercise.chat.empty')}</p>}
      {exercise.messages.map((message) =>
        message.role === 'user' ? (
          <div key={message.id} className="chat-message chat-message--user">
            <p>{message.content}</p>
          </div>
        ) : (
          <div key={message.id} className="chat-message chat-message--assistant">
            <Markdown source={message.content} headingOffset={2} />
          </div>
        ),
      )}
      {running && (
        <div className="chat-message chat-message--assistant">
          {stream === '' ? (
            <p className="tutor-chat__thinking">
              <span className="spinner" aria-hidden="true" />
              {t('operation.running.hint')}
            </p>
          ) : (
            <StreamingMarkdown source={stream} headingOffset={2} />
          )}
        </div>
      )}
    </div>
  )
}

import { ApiProvider } from '../api/ApiContext'
import { AppError } from '../api/client'
import { FakeClient } from '../api/fakeClient'
import type { QuizRound } from '../api/types'
import BrandMark from '../components/BrandMark'
import ConfirmButton from '../components/ConfirmButton'
import ErrorMessage from '../components/ErrorMessage'
import { DifficultyChip } from '../components/ExerciseStatusChip'
import Markdown from '../components/Markdown'
import ProgressBar from '../components/ProgressBar'
import QuizRoundPlayer from '../components/QuizRoundPlayer'
import ReviewCard from '../components/ReviewCard'
import ReviewGradeButtons from '../components/ReviewGradeButtons'
import StableLabel from '../components/StableLabel'
import StruggleButton from '../components/StruggleButton'

/*
 * Muestra viva de la guía de estilo (docs/guia-de-estilo.md): las piezas
 * reales con los estilos reales, para comparar contra ellas al añadir algo.
 * Solo existe en desarrollo (`#/estilo`); el build de producción no la incluye.
 * Por eso sus textos no pasan por i18n.
 */

const COLOR_GROUPS: { title: string; names: string[] }[] = [
  { title: 'Superficies', names: ['--color-bg', '--color-surface', '--color-sunken', '--color-code-bg', '--color-border'] },
  { title: 'Texto', names: ['--color-text', '--color-text-muted', '--color-link'] },
  { title: 'Acento', names: ['--color-accent', '--color-accent-hover', '--color-accent-text', '--color-focus'] },
  { title: 'Estado (relleno)', names: ['--color-green', '--color-yellow', '--color-red', '--color-on-status'] },
  { title: 'Estado (texto)', names: ['--color-success', '--color-warning', '--color-error'] },
  {
    title: 'Sintaxis',
    names: [
      '--color-syntax-keyword',
      '--color-syntax-string',
      '--color-syntax-number',
      '--color-syntax-title',
      '--color-syntax-type',
      '--color-syntax-comment',
      '--color-syntax-tag',
    ],
  },
]

const SAMPLE_MARKDOWN = [
  'Texto de lectura con `código en línea` y **negrita**.',
  '',
  '```ts',
  'export function suma(a: number, b: number): number {',
  '  return a + b // comentario',
  '}',
  '```',
].join('\n')

// Ronda de ejemplo para la tarjeta de pregunta (no se guarda: es solo para ver los estados).
const quizRound: QuizRound = {
  id: 'muestra',
  sectionId: 'muestra',
  position: 1,
  createdAt: '2026-01-01T00:00:00Z',
  lastAttempt: null,
  questions: [
    {
      id: 'q1',
      position: 1,
      prompt: 'Necesitas leer un valor sin cambiarlo en dos funciones. ¿Cómo se lo pasas?',
      concept: 'Préstamos',
      best: 1,
      options: [
        { text: 'Moverlo con `fn f(v: Vec<u8>)`', why: 'Se pierde la propiedad y no podrías usarlo después.' },
        { text: 'Prestarlo con `&v`', why: 'Un préstamo inmutable permite leerlo sin perderlo.' },
        { text: 'Clonarlo con `v.clone()`', why: 'Funciona, pero copia datos que no hace falta copiar.' },
      ],
    },
  ],
}

// Cliente de la muestra: la ronda de ejemplo no existe en el falso, así que terminarla calcula el resultado aquí.
const quizClient = new FakeClient()
quizClient.finishQuiz = async (_roundId, answers) => ({
  attempt: {
    id: 'muestra',
    roundId: quizRound.id,
    answers,
    correct: quizRound.questions.filter((q, i) => answers[i] === q.best).length,
    total: quizRound.questions.length,
    createdAt: quizRound.createdAt,
  },
  suggested: [],
})

/*
 * Las piezas del repaso llaman a la API al pulsarlas: en la muestra usan un
 * cliente falso propio, para no tocar datos reales.
 */
const reviewClient = new FakeClient()
const reviewLearning = reviewClient.seedLearning({
  technology: 'Rust',
  sections: [{ title: 'Propiedad', content: 'Texto', concepts: ['Propiedad', 'Préstamos', 'Lifetimes'] }],
})
const reviewSection = reviewLearning.sections[0]
const reviewConcept = reviewClient.seedConcept({
  learningId: reviewLearning.id,
  sectionId: reviewSection.id,
  name: 'Préstamos',
  note: 'Cuándo se puede tener más de una referencia a la vez.',
  level: 1,
  cards: [
    {
      question: '¿Cuántas referencias `&mut` a un valor puede haber a la vez?',
      answer: 'Una sola, y mientras exista no puede haber referencias `&`.',
    },
  ],
})

function Swatch({ name }: { name: string }) {
  // Valor resuelto en el tema actual (no se actualiza si cambia el del sistema: basta recargar).
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim()
  return (
    <li className="style-guide__swatch">
      <span className="style-guide__chip" style={{ background: `var(${name})` }} />
      <code>{name}</code>
      <span className="hint">{value}</span>
    </li>
  )
}

export default function StyleGuide() {
  return (
    <section className="style-guide">
      <p className="eyebrow">Solo en desarrollo</p>
      <h1>Guía de estilo</h1>
      <p className="lead">
        Las reglas están en <code>docs/guia-de-estilo.md</code>. Cambia el tema del sistema para ver el otro.
      </p>

      <section className="card">
        <h2>Marca</h2>
        <div className="style-guide__row">
          <BrandMark size={48} />
          <span className="app-header__name">LIA</span>
        </div>
      </section>

      <section className="card">
        <h2>Color</h2>
        {COLOR_GROUPS.map((group) => (
          <div key={group.title}>
            <h3>{group.title}</h3>
            <ul className="style-guide__swatches">
              {group.names.map((name) => (
                <Swatch key={name} name={name} />
              ))}
            </ul>
          </div>
        ))}
      </section>

      <section className="card">
        <h2>Tipografía</h2>
        <h1>Título de página (h1)</h1>
        <h2>Título de bloque (h2)</h2>
        <h3>Título de tarjeta (h3)</h3>
        <p className="eyebrow">Antetítulo · 10 min</p>
        <p className="lead">Texto de entrada bajo un título de página.</p>
        <p>Texto normal de interfaz, en Noto Sans.</p>
        <p className="hint">Texto secundario o de ayuda.</p>
      </section>

      <section className="card">
        <h2>Botones</h2>
        <div className="actions">
          <button type="button" className="button--primary button--large">
            Principal grande
          </button>
          <button type="button" className="button--large">
            Secundario grande
          </button>
        </div>
        <div className="actions">
          <button type="button" className="button--primary">
            Principal
          </button>
          <button type="button">Secundario</button>
          <button type="button" className="button--quiet">
            Tenue
          </button>
          <button type="button" className="button--danger">
            Peligro
          </button>
          <button type="button" disabled>
            Deshabilitado
          </button>
          <button type="button" aria-busy="true" disabled>
            <span className="spinner" aria-hidden="true" />
            Pedir más
            <span className="visually-hidden">Preparando…</span>
          </button>
          <button type="button">
            <StableLabel shown="Marcar como hecha" labels={['Marcar como hecha', 'Marcar como pendiente']} />
          </button>
          <ConfirmButton label="Con confirmación" message="Se borra algo." onConfirm={() => {}} />
        </div>
        <div className="actions">
          <button type="button" role="switch" aria-checked="true" className="switch">
            <span className="switch__track" aria-hidden="true" />
            Interruptor encendido
          </button>
          <button type="button" role="switch" aria-checked="false" className="switch">
            <span className="switch__track" aria-hidden="true" />
            Interruptor apagado
          </button>
        </div>
      </section>

      <section className="card">
        <h2>Píldoras y progreso</h2>
        <div className="style-guide__row">
          <DifficultyChip difficulty="easy" />
          <DifficultyChip difficulty="medium" />
          <DifficultyChip difficulty="hard" />
          <span className="chip chip--recommended">Recomendado</span>
          <span className="chip chip--ready">Listo</span>
          <span className="chip chip--preparing">Preparando…</span>
          <span className="chip chip--failed">No se pudo preparar</span>
          <span className="chip chip--neutral">Neutra</span>
        </div>
        <ProgressBar done={3} total={9} label="Progreso de ejemplo" />
      </section>

      <section className="card">
        <h2>Avisos</h2>
        <div role="note" className="warning-message">
          <p>
            <strong>Aviso.</strong> Algo que conviene saber antes de seguir.
          </p>
        </div>
        <ErrorMessage error={new AppError('internal', 'Detalle del error.')} />
      </section>

      <ApiProvider client={reviewClient}>
        <section className="card">
          <h2>Repaso</h2>
          <h3>Panel flotante con campos</h3>
          <p className="hint">«Me cuesta»: botón tenue que abre un panel con píldoras, un campo y una acción.</p>
          <div className="actions">
            <StruggleButton section={reviewSection} />
          </div>
          <h3>Botones de calificación</h3>
          <ReviewGradeButtons concept={reviewConcept} onGraded={() => {}} />
        </section>
        <ReviewCard concept={reviewConcept} onGraded={() => {}} onSkip={() => {}} />
      </ApiProvider>

      <ApiProvider client={quizClient}>
        <section className="card">
          <h2>Tarjeta de pregunta</h2>
          <p className="hint">Elige una opción para ver los estados: mejor, elegida errónea y atenuada.</p>
        </section>
        <QuizRoundPlayer round={quizRound} onFinished={() => {}} />
      </ApiProvider>

      <section className="card">
        <h2>Contenido generado</h2>
        <Markdown source={SAMPLE_MARKDOWN} />
      </section>
    </section>
  )
}
